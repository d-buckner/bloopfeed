use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex, RwLock};

use async_trait::async_trait;
use chrono::{DateTime, TimeZone, Utc};
use bloopfeed_core::config::Config;
use bloopfeed_core::detection::{AdPrediction, DetectionResponse};
use bloopfeed_core::feed::{EpisodeInput, EpisodeStatus};
use bloopfeed_core::jobs::JobStatus;
use bloopfeed_core::pipeline::{
    ClassifyRequest, CutRequest, DownloadedAudio, PipelineError, PipelineIo, ProcessedAudio,
};
use bloopfeed_core::transcript::{Transcript, TranscriptSegment};
use bloopfeed_server::worker::PipelineIoFactory;
use bloopfeed_server::Worker;
use bloopfeed_store::{EpisodeRecord, FeedRecord, JobRecord, NewFeed, Store};
use tempfile::TempDir;

fn ts(secs: i64) -> DateTime<Utc> {
    Utc.timestamp_opt(1_700_000_000 + secs, 0).unwrap()
}

struct TestDb {
    _dir: TempDir,
    store: Store,
}

async fn db_with_episode(max_attempts: u32) -> (TestDb, EpisodeRecord) {
    let dir = tempfile::tempdir().unwrap();
    let store = Store::connect(&dir.path().join("test.db")).await.unwrap();
    let feed = store
        .insert_feed(
            &NewFeed {
                rss_url: "https://up/rss".to_string(),
                title: "Test Show".to_string(),
                description: None,
                author: None,
                image_url: None,
                language: None,
                title_exclude: None,
                auto_clean_new_episodes: None,
            },
            ts(0),
        )
        .await
        .unwrap();
    let episode = store
        .insert_episode(
            feed.id,
            "ep-uuid",
            &EpisodeInput {
                guid: "g1".to_string(),
                download_url: "https://cdn/1.mp3".to_string(),
                title: "Episode One".to_string(),
                description: None,
                release_date: Some(ts(0)),
                duration_secs: Some(60.0),
                image_url: None,
                season: None,
                episode_number: None,
            },
        )
        .await
        .unwrap();
    store.enqueue_job(episode.id, max_attempts, ts(0)).await.unwrap();
    let episode = store.get_episode(episode.id).await.unwrap().unwrap();
    (
        TestDb {
            _dir: dir,
            store,
        },
        episode,
    )
}

fn transcript() -> Transcript {
    Transcript::new(vec![
        TranscriptSegment {
            start: 0.0,
            end: 10.0,
            text: "intro".to_string(),
        },
        TranscriptSegment {
            start: 10.0,
            end: 20.0,
            text: "ad read".to_string(),
        },
    ])
}

struct FakeIo {
    transcript: Mutex<Option<Transcript>>,
    predictions: Mutex<Vec<AdPrediction>>,
    fail_classify: bool,
    fail_transcribe: bool,
    cancelled: bool,
    downloads: AtomicU32,
    transcribes: AtomicU32,
    cuts: AtomicU32,
}

impl Default for FakeIo {
    fn default() -> Self {
        Self {
            transcript: Mutex::new(Some(transcript())),
            predictions: Mutex::new(vec![]),
            fail_classify: false,
            fail_transcribe: false,
            cancelled: false,
            downloads: AtomicU32::new(0),
            transcribes: AtomicU32::new(0),
            cuts: AtomicU32::new(0),
        }
    }
}

#[async_trait]
impl PipelineIo for FakeIo {
    async fn download(&self, _url: &str) -> Result<DownloadedAudio, PipelineError> {
        self.downloads.fetch_add(1, Ordering::SeqCst);
        Ok(DownloadedAudio {
            path: PathBuf::from("/tmp/source.mp3"),
            duration_secs: 60.0,
        })
    }

    async fn transcribe(
        &self,
        _audio: &DownloadedAudio,
        _config: &bloopfeed_core::config::TranscribeConfig,
    ) -> Result<Transcript, PipelineError> {
        self.transcribes.fetch_add(1, Ordering::SeqCst);
        if self.fail_transcribe {
            return Err(PipelineError::Transcribe("boom".to_string()));
        }
        Ok(self.transcript.lock().unwrap().clone().unwrap_or_default())
    }

    async fn classify(
        &self,
        _req: ClassifyRequest<'_>,
    ) -> Result<DetectionResponse, PipelineError> {
        if self.fail_classify {
            return Err(PipelineError::Classify {
                chunk: 0,
                message: "boom".to_string(),
            });
        }
        Ok(DetectionResponse {
            ad_segments: self.predictions.lock().unwrap().clone(),
            content_type: None,
            confidence: None,
        })
    }

    async fn cut(&self, req: CutRequest<'_>) -> Result<ProcessedAudio, PipelineError> {
        self.cuts.fetch_add(1, Ordering::SeqCst);
        let total: f64 = req.keep_ranges.iter().map(|r| r.duration()).sum();
        Ok(ProcessedAudio {
            path: PathBuf::from("/tmp/out.mp3"),
            duration_secs: total,
        })
    }

    async fn is_cancelled(&self, _episode_id: i64) -> Result<bool, PipelineError> {
        Ok(self.cancelled)
    }
}

struct FakeFactory {
    io: Arc<FakeIo>,
}

impl PipelineIoFactory for FakeFactory {
    fn for_job(
        &self,
        _job: &JobRecord,
        _episode: &EpisodeRecord,
        _feed: &FeedRecord,
    ) -> Arc<dyn PipelineIo> {
        self.io.clone()
    }
}

fn worker(store: Store, io: Arc<FakeIo>) -> Worker {
    let mut config = Config::default();
    config.processing.min_ad_length_secs = 5.0;
    config.processing.merge_gap_secs = 5.0;
    let mut worker = Worker::new(
        store,
        Arc::new(RwLock::new(config)),
        Arc::new(FakeFactory { io }),
    );
    worker.retry_base_secs = 30;
    worker.retry_max_secs = 3600;
    worker.lease_secs = 600;
    worker
}

#[tokio::test]
async fn worker_completes_job_and_stores_result() {
    let (db, episode) = db_with_episode(3).await;
    let io = Arc::new(FakeIo::default());
    *io.predictions.lock().unwrap() = vec![AdPrediction {
        segment_offset: 10.0,
        confidence: 0.9,
    }];
    let w = worker(db.store.clone(), io.clone());

    assert!(w.run_once(ts(0)).await.unwrap());
    assert!(!w.run_once(ts(1)).await.unwrap());

    let job = db.store.list_jobs(10).await.unwrap().into_iter().next().unwrap();
    assert_eq!(job.status, JobStatus::Succeeded);
    assert_eq!(job.progress, 100.0);
    let updated = db.store.get_episode(episode.id).await.unwrap().unwrap();
    assert_eq!(updated.status, EpisodeStatus::Ready);
    assert_eq!(updated.processed_audio_path.as_deref(), Some("/tmp/out.mp3"));
    assert_eq!(updated.processed_duration_secs, Some(50.0));
    assert!(updated.transcript.is_some());
    let ads = updated.ad_ranges.unwrap();
    assert_eq!(ads.len(), 1);
    assert!((ads[0].start - 10.0).abs() < 1e-6);
    assert!((ads[0].end - 20.0).abs() < 1e-6);
    assert_eq!(io.transcribes.load(Ordering::SeqCst), 1);
    assert_eq!(io.cuts.load(Ordering::SeqCst), 1);
}

#[tokio::test]
async fn worker_reuses_stored_transcript() {
    let (db, episode) = db_with_episode(3).await;
    db.store
        .save_episode_result(
            episode.id,
            "old.mp3",
            10.0,
            &transcript(),
            &[],
        )
        .await
        .unwrap();
    db.store
        .enqueue_job(episode.id, 3, ts(0))
        .await
        .unwrap();
    let io = Arc::new(FakeIo {
        fail_transcribe: true,
        ..FakeIo::default()
    });
    let w = worker(db.store.clone(), io.clone());
    assert!(w.run_once(ts(0)).await.unwrap());
    assert_eq!(io.transcribes.load(Ordering::SeqCst), 0);
    let job = db.store.list_jobs(10).await.unwrap().into_iter().next().unwrap();
    assert_eq!(job.status, JobStatus::Succeeded);
}

#[tokio::test]
async fn worker_requeues_failed_job_then_marks_failed() {
    let (db, episode) = db_with_episode(2).await;
    let io = Arc::new(FakeIo {
        fail_classify: true,
        ..FakeIo::default()
    });
    let w = worker(db.store.clone(), io.clone());

    assert!(w.run_once(ts(0)).await.unwrap());
    let job = db.store.list_jobs(10).await.unwrap().into_iter().next().unwrap();
    assert_eq!(job.status, JobStatus::Queued);
    assert_eq!(job.attempts, 1);
    assert_eq!(job.available_at, ts(30));
    assert!(job.error.as_deref().unwrap().contains("boom"));
    assert_eq!(
        db.store.get_episode(episode.id).await.unwrap().unwrap().status,
        EpisodeStatus::Queued
    );

    assert!(!w.run_once(ts(1)).await.unwrap());
    assert!(w.run_once(ts(30)).await.unwrap());
    let job = db.store.list_jobs(10).await.unwrap().into_iter().next().unwrap();
    assert_eq!(job.status, JobStatus::Failed);
    assert_eq!(job.attempts, 2);
    assert_eq!(
        db.store.get_episode(episode.id).await.unwrap().unwrap().status,
        EpisodeStatus::Failed
    );
    assert_eq!(io.downloads.load(Ordering::SeqCst), 2);
}

#[tokio::test]
async fn worker_cancels_job_when_pipeline_reports_cancelled() {
    let (db, episode) = db_with_episode(3).await;
    let io = Arc::new(FakeIo {
        cancelled: true,
        ..FakeIo::default()
    });
    let w = worker(db.store.clone(), io.clone());
    assert!(w.run_once(ts(0)).await.unwrap());
    let job = db.store.list_jobs(10).await.unwrap().into_iter().next().unwrap();
    assert_eq!(job.status, JobStatus::Cancelled);
    assert_eq!(
        db.store.get_episode(episode.id).await.unwrap().unwrap().status,
        EpisodeStatus::Idle
    );
    assert_eq!(io.downloads.load(Ordering::SeqCst), 0);
}

#[tokio::test]
async fn worker_processes_one_job_per_call() {
    let (db, episode1) = db_with_episode(3).await;
    let feed_id = episode1.feed_id;
    let episode2 = db
        .store
        .insert_episode(
            feed_id,
            "ep-uuid-2",
            &EpisodeInput {
                guid: "g2".to_string(),
                download_url: "https://cdn/2.mp3".to_string(),
                title: "Episode Two".to_string(),
                description: None,
                release_date: Some(ts(1)),
                duration_secs: Some(60.0),
                image_url: None,
                season: None,
                episode_number: None,
            },
        )
        .await
        .unwrap();
    db.store.enqueue_job(episode2.id, 3, ts(0)).await.unwrap();

    let io = Arc::new(FakeIo::default());
    let w = worker(db.store.clone(), io.clone());
    assert!(w.run_once(ts(0)).await.unwrap());
    assert!(w.run_once(ts(0)).await.unwrap());
    assert!(!w.run_once(ts(0)).await.unwrap());

    let jobs = db.store.list_jobs(10).await.unwrap();
    assert_eq!(jobs.len(), 2);
    assert!(jobs.iter().all(|j| j.status == JobStatus::Succeeded));
}
