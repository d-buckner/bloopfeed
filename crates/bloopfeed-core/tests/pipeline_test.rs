use std::path::PathBuf;
use std::sync::Mutex;

use async_trait::async_trait;
use bloopfeed_core::config::Config;
use bloopfeed_core::detection::{AdPrediction, DetectionResponse};
use bloopfeed_core::pipeline::{
    run_pipeline, ClassifyRequest, CutRequest, DownloadedAudio, PipelineConfig, PipelineError,
    PipelineInput, PipelineIo, ProcessedAudio,
};
use bloopfeed_core::prompt::SYSTEM_PROMPT;
use bloopfeed_core::time::TimeRange;
use bloopfeed_core::transcript::{Transcript, TranscriptSegment};

fn transcript() -> Transcript {
    let texts = ["zero", "one", "two", "three", "four", "five"];
    let segments = texts
        .iter()
        .enumerate()
        .map(|(i, text)| TranscriptSegment {
            start: (i * 10) as f64,
            end: ((i + 1) * 10) as f64,
            text: text.to_string(),
        })
        .collect();
    Transcript::new(segments)
}

fn input(with_transcript: bool) -> PipelineInput {
    PipelineInput {
        episode_id: 42,
        podcast_title: "Test Podcast".to_string(),
        episode_title: "Episode 1".to_string(),
        audio_url: "https://cdn.test/1.mp3".to_string(),
        transcript: if with_transcript {
            Some(transcript())
        } else {
            None
        },
    }
}

fn config() -> PipelineConfig {
    let base = Config::default();
    PipelineConfig {
        processing: bloopfeed_core::config::ProcessingConfig {
            chunk_segments: 4,
            overlap_segments: 1,
            min_confidence: 0.8,
            min_ad_length_secs: 5.0,
            merge_gap_secs: 0.5,
            fade_ms: 250,
            ..base.processing
        },
        transcribe: base.transcribe,
        system_prompt: SYSTEM_PROMPT.to_string(),
    }
}

struct FakeIo {
    downloads: Mutex<u32>,
    transcribes: Mutex<u32>,
    cuts: Mutex<u32>,
    classify_requests: Mutex<Vec<(String, String)>>,
    cut_ranges: Mutex<Vec<TimeRange>>,
    cut_fade_ms: Mutex<u32>,
    empty_transcript: bool,
    fail_download: bool,
    fail_transcribe: bool,
    fail_classify_chunk: Option<usize>,
    cancel_on_check: Option<u32>,
    checks: Mutex<u32>,
    predictions: Box<dyn Fn(usize) -> Vec<AdPrediction> + Send + Sync>,
}

impl Default for FakeIo {
    fn default() -> Self {
        Self {
            downloads: Mutex::new(0),
            transcribes: Mutex::new(0),
            cuts: Mutex::new(0),
            classify_requests: Mutex::new(Vec::new()),
            cut_ranges: Mutex::new(Vec::new()),
            cut_fade_ms: Mutex::new(0),
            empty_transcript: false,
            fail_download: false,
            fail_transcribe: false,
            fail_classify_chunk: None,
            cancel_on_check: None,
            checks: Mutex::new(0),
            predictions: Box::new(|_| Vec::new()),
        }
    }
}

impl FakeIo {
    fn with_predictions(
        predictions: impl Fn(usize) -> Vec<AdPrediction> + Send + Sync + 'static,
    ) -> Self {
        Self {
            predictions: Box::new(predictions),
            ..Self::default()
        }
    }
}

#[async_trait]
impl PipelineIo for FakeIo {
    async fn download(&self, _url: &str) -> Result<DownloadedAudio, PipelineError> {
        *self.downloads.lock().unwrap() += 1;
        if self.fail_download {
            return Err(PipelineError::Download("boom".to_string()));
        }
        Ok(DownloadedAudio {
            path: PathBuf::from("source.mp3"),
            duration_secs: 60.0,
        })
    }

    async fn transcribe(
        &self,
        _audio: &DownloadedAudio,
        _config: &bloopfeed_core::config::TranscribeConfig,
    ) -> Result<Transcript, PipelineError> {
        *self.transcribes.lock().unwrap() += 1;
        if self.fail_transcribe {
            return Err(PipelineError::Transcribe("boom".to_string()));
        }
        if self.empty_transcript {
            return Ok(Transcript::new(vec![]));
        }
        Ok(transcript())
    }

    async fn classify(
        &self,
        req: ClassifyRequest<'_>,
    ) -> Result<DetectionResponse, PipelineError> {
        self.classify_requests
            .lock()
            .unwrap()
            .push((req.system_prompt.to_string(), req.user_prompt.to_string()));
        if self.fail_classify_chunk == Some(req.chunk_index) {
            return Err(PipelineError::Classify {
                chunk: req.chunk_index,
                message: "provider error".to_string(),
            });
        }
        Ok(DetectionResponse {
            ad_segments: (self.predictions)(req.chunk_index),
            content_type: None,
            confidence: None,
        })
    }

    async fn cut(&self, req: CutRequest<'_>) -> Result<ProcessedAudio, PipelineError> {
        *self.cuts.lock().unwrap() += 1;
        *self.cut_ranges.lock().unwrap() = req.keep_ranges.to_vec();
        *self.cut_fade_ms.lock().unwrap() = req.fade_ms;
        Ok(ProcessedAudio {
            path: PathBuf::from("processed.mp3"),
            duration_secs: 40.0,
        })
    }

    async fn is_cancelled(&self, _episode_id: i64) -> Result<bool, PipelineError> {
        let mut checks = self.checks.lock().unwrap();
        *checks += 1;
        Ok(self.cancel_on_check.is_some_and(|n| *checks >= n))
    }
}

fn pred(offset: f64) -> AdPrediction {
    AdPrediction {
        segment_offset: offset,
        confidence: 0.9,
    }
}

#[tokio::test]
async fn pipeline_cuts_predicted_ads_and_returns_ranges() {
    let io = FakeIo::with_predictions(|chunk| match chunk {
        0 => vec![pred(10.0)],
        _ => vec![pred(40.0)],
    });
    let out = run_pipeline(input(false), &config(), &io).await.unwrap();

    assert!(!out.transcript_reused);
    assert!(out.ads_removed);
    assert_eq!(*io.downloads.lock().unwrap(), 1);
    assert_eq!(*io.transcribes.lock().unwrap(), 1);
    assert_eq!(*io.cuts.lock().unwrap(), 1);
    assert_eq!(out.ad_ranges.len(), 2);
    assert!((out.ad_ranges[0].start - 10.0).abs() < 1e-6);
    assert!((out.ad_ranges[0].end - 20.0).abs() < 1e-6);
    assert!((out.ad_ranges[1].start - 40.0).abs() < 1e-6);
    assert!((out.ad_ranges[1].end - 50.0).abs() < 1e-6);
    let keeps = io.cut_ranges.lock().unwrap().clone();
    assert_eq!(keeps.len(), 3);
    assert_eq!(*io.cut_fade_ms.lock().unwrap(), 250);
    assert_eq!(out.processed_audio.path, PathBuf::from("processed.mp3"));
    assert!((out.processed_audio.duration_secs - 40.0).abs() < 1e-6);
}

#[tokio::test]
async fn pipeline_reuses_stored_transcript() {
    let io = FakeIo::with_predictions(|_| vec![]);
    let out = run_pipeline(input(true), &config(), &io).await.unwrap();
    assert!(out.transcript_reused);
    assert_eq!(*io.transcribes.lock().unwrap(), 0);
}

#[tokio::test]
async fn pipeline_fails_whole_job_when_any_chunk_fails() {
    let mut io = FakeIo::with_predictions(|_| vec![]);
    io.fail_classify_chunk = Some(1);
    let err = run_pipeline(input(false), &config(), &io).await.unwrap_err();
    assert!(matches!(err, PipelineError::Classify { chunk: 1, .. }));
    assert_eq!(*io.cuts.lock().unwrap(), 0);
    assert_eq!(io.classify_requests.lock().unwrap().len(), 2);
}

#[tokio::test]
async fn pipeline_stops_when_cancelled_between_chunks() {
    let mut io = FakeIo::with_predictions(|_| vec![pred(10.0)]);
    io.cancel_on_check = Some(4);
    let err = run_pipeline(input(false), &config(), &io).await.unwrap_err();
    assert!(matches!(err, PipelineError::Cancelled));
    assert_eq!(io.classify_requests.lock().unwrap().len(), 1);
    assert_eq!(*io.cuts.lock().unwrap(), 0);
}

#[tokio::test]
async fn pipeline_skips_cut_when_no_ads_found() {
    let io = FakeIo::with_predictions(|_| vec![]);
    let out = run_pipeline(input(false), &config(), &io).await.unwrap();
    assert!(!out.ads_removed);
    assert_eq!(*io.cuts.lock().unwrap(), 0);
    assert_eq!(out.ad_ranges.len(), 0);
    assert_eq!(out.keep_ranges.len(), 1);
    assert!((out.keep_ranges[0].start - 0.0).abs() < 1e-6);
    assert!((out.keep_ranges[0].end - 60.0).abs() < 1e-6);
    assert_eq!(out.processed_audio.path, PathBuf::from("source.mp3"));
}

#[tokio::test]
async fn pipeline_drops_ads_below_minimum_length() {
    let io = FakeIo::with_predictions(|_| vec![pred(0.0)]);
    let mut cfg = config();
    cfg.processing.min_ad_length_secs = 14.0;
    let out = run_pipeline(input(false), &cfg, &io).await.unwrap();
    assert!(!out.ads_removed);
    assert_eq!(*io.cuts.lock().unwrap(), 0);
}

#[tokio::test]
async fn pipeline_errors_on_empty_transcript() {
    let mut io = FakeIo::with_predictions(|_| vec![]);
    io.empty_transcript = true;
    let err = run_pipeline(input(false), &config(), &io).await.unwrap_err();
    assert!(matches!(err, PipelineError::NoSegments));
    assert!(io.classify_requests.lock().unwrap().is_empty());
    assert_eq!(*io.cuts.lock().unwrap(), 0);
}

#[tokio::test]
async fn pipeline_propagates_download_and_transcribe_errors() {
    let mut io = FakeIo::with_predictions(|_| vec![]);
    io.fail_download = true;
    let err = run_pipeline(input(false), &config(), &io).await.unwrap_err();
    assert!(matches!(err, PipelineError::Download(_)));

    let mut io = FakeIo::with_predictions(|_| vec![]);
    io.fail_transcribe = true;
    let err = run_pipeline(input(false), &config(), &io).await.unwrap_err();
    assert!(matches!(err, PipelineError::Transcribe(_)));
}

#[tokio::test]
async fn pipeline_prompts_include_markers_title_and_overlap() {
    let io = FakeIo::with_predictions(|_| vec![]);
    run_pipeline(input(false), &config(), &io).await.unwrap();
    let reqs = io.classify_requests.lock().unwrap();
    assert_eq!(reqs.len(), 2);
    assert_eq!(reqs[0].0, SYSTEM_PROMPT);
    assert!(reqs[0].1.contains("Test Podcast"));
    assert!(reqs[0].1.contains("[TRANSCRIPT START]"));
    assert!(!reqs[0].1.contains("[TRANSCRIPT END]"));
    assert!(reqs[0].1.contains("[0] zero"));
    assert!(reqs[0].1.contains("[30] three"));
    assert!(!reqs[0].1.contains("[40] four"));

    assert!(reqs[1].1.contains("[TRANSCRIPT END]"));
    assert!(!reqs[1].1.contains("[TRANSCRIPT START]"));
    assert!(reqs[1].1.contains("[30] three"));
    assert!(reqs[1].1.contains("[50] five"));
}

#[tokio::test]
async fn pipeline_passes_keep_ranges_to_cut_adapter() {
    let io = FakeIo::with_predictions(|_| vec![pred(20.0), pred(30.0)]);
    let out = run_pipeline(input(false), &config(), &io).await.unwrap();
    assert_eq!(out.ad_ranges.len(), 1);
    assert!((out.ad_ranges[0].start - 20.0).abs() < 1e-6);
    assert!((out.ad_ranges[0].end - 40.0).abs() < 1e-6);
    let keeps = io.cut_ranges.lock().unwrap().clone();
    assert_eq!(keeps.len(), 2);
    assert!((keeps[0].start - 0.0).abs() < 1e-6);
    assert!((keeps[0].end - 20.0).abs() < 1e-6);
    assert!((keeps[1].start - 40.0).abs() < 1e-6);
    assert!((keeps[1].end - 60.0).abs() < 1e-6);
}

struct CollectProgress {
    events: Mutex<Vec<(String, f64)>>,
}

#[async_trait]
impl bloopfeed_core::progress::ProgressReporter for CollectProgress {
    async fn report(&self, progress: bloopfeed_core::progress::StageProgress) {
        self.events
            .lock()
            .unwrap()
            .push((progress.stage.as_str().to_string(), progress.fraction));
    }
}

#[tokio::test]
async fn pipeline_reports_stage_and_chunk_progress() {
    let io = FakeIo::with_predictions(|_| vec![pred(10.0)]);
    let progress = CollectProgress {
        events: Mutex::new(Vec::new()),
    };
    bloopfeed_core::pipeline::run_pipeline_with_progress(
        input(false),
        &config(),
        &io,
        &progress,
    )
    .await
    .unwrap();
    let events = progress.events.lock().unwrap().clone();
    assert!(events.contains(&("download".to_string(), 0.0)));
    assert!(events.contains(&("download".to_string(), 1.0)));
    assert!(events.contains(&("transcribe".to_string(), 0.0)));
    assert!(events.contains(&("transcribe".to_string(), 1.0)));
    let detect: Vec<f64> = events
        .iter()
        .filter(|(stage, _)| stage == "detect")
        .map(|(_, fraction)| *fraction)
        .collect();
    assert_eq!(detect.first().copied(), Some(0.0));
    assert_eq!(detect.last().copied(), Some(1.0));
    assert!(detect.len() > 2);
    assert!(events.contains(&("cut".to_string(), 0.0)));
    assert!(events.contains(&("cut".to_string(), 1.0)));
}

#[tokio::test]
async fn pipeline_skips_transcribe_progress_when_transcript_is_cached() {
    let io = FakeIo::with_predictions(|_| vec![]);
    let progress = CollectProgress {
        events: Mutex::new(Vec::new()),
    };
    bloopfeed_core::pipeline::run_pipeline_with_progress(input(true), &config(), &io, &progress)
        .await
        .unwrap();
    let events = progress.events.lock().unwrap().clone();
    assert!(events.iter().all(|(stage, _)| stage != "transcribe"));
}
