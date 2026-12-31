use async_trait::async_trait;
use std::path::{Path, PathBuf};
use thiserror::Error;

use crate::config::{ProcessingConfig, TranscribeConfig};
use crate::detection::{
    predictions_to_ranges, DetectionResponse, MatchConfig,
};
use crate::progress::{NoProgress, PipelineStage, ProgressReporter, StageProgress};
use crate::prompt::build_user_prompt;
use crate::time::{plan_cuts, CutConfig, TimeRange};
use crate::transcript::{chunk_ranges, format_excerpt, Transcript};

#[derive(Debug, Error)]
pub enum PipelineError {
    #[error("pipeline cancelled")]
    Cancelled,
    #[error("download failed: {0}")]
    Download(String),
    #[error("transcription failed: {0}")]
    Transcribe(String),
    #[error("classification failed for chunk {chunk}: {message}")]
    Classify { chunk: usize, message: String },
    #[error("cut failed: {0}")]
    Cut(String),
    #[error("transcript has no segments")]
    NoSegments,
    #[error("ad ranges cover the full episode")]
    NoContent,
    #[error("invalid pipeline configuration: {0}")]
    InvalidConfig(String),
    #[error("pipeline I/O failed: {0}")]
    Io(String),
}

#[derive(Debug, Clone)]
pub struct DownloadedAudio {
    pub path: PathBuf,
    pub duration_secs: f64,
}

#[derive(Debug, Clone)]
pub struct ProcessedAudio {
    pub path: PathBuf,
    pub duration_secs: f64,
}

pub struct ClassifyRequest<'a> {
    pub chunk_index: usize,
    pub system_prompt: &'a str,
    pub user_prompt: &'a str,
}

pub struct CutRequest<'a> {
    pub source_path: &'a Path,
    pub keep_ranges: &'a [TimeRange],
    pub fade_ms: u32,
    pub total_duration_secs: f64,
}

#[async_trait]
pub trait PipelineIo: Send + Sync {
    async fn download(&self, url: &str) -> Result<DownloadedAudio, PipelineError>;
    async fn transcribe(
        &self,
        audio: &DownloadedAudio,
        config: &TranscribeConfig,
    ) -> Result<Transcript, PipelineError>;
    async fn classify(
        &self,
        request: ClassifyRequest<'_>,
    ) -> Result<DetectionResponse, PipelineError>;
    async fn cut(&self, request: CutRequest<'_>) -> Result<ProcessedAudio, PipelineError>;
    async fn is_cancelled(&self, episode_id: i64) -> Result<bool, PipelineError>;

    async fn download_with_progress(
        &self,
        url: &str,
        _progress: &dyn ProgressReporter,
    ) -> Result<DownloadedAudio, PipelineError> {
        self.download(url).await
    }

    async fn transcribe_with_progress(
        &self,
        audio: &DownloadedAudio,
        config: &TranscribeConfig,
        _progress: &dyn ProgressReporter,
    ) -> Result<Transcript, PipelineError> {
        self.transcribe(audio, config).await
    }

    async fn cut_with_progress(
        &self,
        request: CutRequest<'_>,
        _progress: &dyn ProgressReporter,
    ) -> Result<ProcessedAudio, PipelineError> {
        self.cut(request).await
    }
}

#[derive(Debug, Clone)]
pub struct PipelineConfig {
    pub processing: ProcessingConfig,
    pub transcribe: TranscribeConfig,
    pub system_prompt: String,
}

#[derive(Debug, Clone)]
pub struct PipelineInput {
    pub episode_id: i64,
    pub podcast_title: String,
    pub episode_title: String,
    pub audio_url: String,
    pub transcript: Option<Transcript>,
}

#[derive(Debug, Clone)]
pub struct PipelineOutput {
    pub transcript: Transcript,
    pub ad_ranges: Vec<TimeRange>,
    pub keep_ranges: Vec<TimeRange>,
    pub processed_audio: ProcessedAudio,
    pub transcript_reused: bool,
    pub ads_removed: bool,
}

async fn check_cancelled(io: &dyn PipelineIo, episode_id: i64) -> Result<(), PipelineError> {
    if io.is_cancelled(episode_id).await? {
        Err(PipelineError::Cancelled)
    } else {
        Ok(())
    }
}

pub async fn run_pipeline(
    input: PipelineInput,
    config: &PipelineConfig,
    io: &dyn PipelineIo,
) -> Result<PipelineOutput, PipelineError> {
    run_pipeline_with_progress(input, config, io, &NoProgress).await
}

async fn report(progress: &dyn ProgressReporter, stage: PipelineStage, fraction: f64) {
    progress
        .report(StageProgress::new(stage, fraction))
        .await;
}

pub async fn run_pipeline_with_progress(
    input: PipelineInput,
    config: &PipelineConfig,
    io: &dyn PipelineIo,
    progress: &dyn ProgressReporter,
) -> Result<PipelineOutput, PipelineError> {
    check_cancelled(io, input.episode_id).await?;
    report(progress, PipelineStage::Download, 0.0).await;
    let audio = io
        .download_with_progress(&input.audio_url, progress)
        .await?;
    report(progress, PipelineStage::Download, 1.0).await;

    check_cancelled(io, input.episode_id).await?;
    let (transcript, transcript_reused) = match input.transcript {
        Some(transcript) => (transcript, true),
        None => {
            report(progress, PipelineStage::Transcribe, 0.0).await;
            let transcript = io
                .transcribe_with_progress(&audio, &config.transcribe, progress)
                .await?;
            report(progress, PipelineStage::Transcribe, 1.0).await;
            (transcript, false)
        }
    };
    if transcript.segments.is_empty() {
        return Err(PipelineError::NoSegments);
    }

    let chunks = chunk_ranges(
        transcript.segments.len(),
        config.processing.chunk_segments,
        config.processing.overlap_segments,
    )
    .map_err(|e| PipelineError::InvalidConfig(e.to_string()))?;

    report(progress, PipelineStage::Detect, 0.0).await;
    let mut detected_ranges: Vec<TimeRange> = Vec::new();
    for (chunk_index, chunk) in chunks.iter().enumerate() {
        check_cancelled(io, input.episode_id).await?;
        let chunk_segments = &transcript.segments[chunk.start_seg..chunk.end_seg];
        let excerpt = format_excerpt(
            chunk_segments,
            chunk.start_seg == 0,
            chunk.end_seg == transcript.segments.len(),
        );
        let user_prompt = build_user_prompt(&input.podcast_title, &excerpt);
        let response = io
            .classify(ClassifyRequest {
                chunk_index,
                system_prompt: &config.system_prompt,
                user_prompt: &user_prompt,
            })
            .await?;
        let ranges = predictions_to_ranges(
            &response.ad_segments,
            chunk_segments,
            &MatchConfig {
                min_confidence: config.processing.min_confidence,
                tolerance_secs: 0.75,
            },
        );
        detected_ranges.extend(ranges);
        if !chunks.is_empty() {
            report(
                progress,
                PipelineStage::Detect,
                (chunk_index + 1) as f64 / chunks.len() as f64,
            )
            .await;
        }
    }
    if chunks.is_empty() {
        report(progress, PipelineStage::Detect, 1.0).await;
    }

    check_cancelled(io, input.episode_id).await?;

    let plan = plan_cuts(
        audio.duration_secs,
        &detected_ranges,
        &CutConfig {
            fade_ms: config.processing.fade_ms,
            min_ad_length_secs: config.processing.min_ad_length_secs,
            merge_gap_secs: config.processing.merge_gap_secs,
        },
    );

    if plan.keep_ranges.is_empty() && !plan.ad_ranges.is_empty() {
        return Err(PipelineError::NoContent);
    }

    let (processed_audio, ads_removed) = if plan.ad_ranges.is_empty() {
        (
            ProcessedAudio {
                path: audio.path.clone(),
                duration_secs: audio.duration_secs,
            },
            false,
        )
    } else {
        report(progress, PipelineStage::Cut, 0.0).await;
        let processed = io
            .cut_with_progress(
                CutRequest {
                    source_path: &audio.path,
                    keep_ranges: &plan.keep_ranges,
                    fade_ms: plan.fade_ms,
                    total_duration_secs: audio.duration_secs,
                },
                progress,
            )
            .await?;
        report(progress, PipelineStage::Cut, 1.0).await;
        (processed, true)
    };

    Ok(PipelineOutput {
        transcript,
        ad_ranges: plan.ad_ranges,
        keep_ranges: plan.keep_ranges,
        processed_audio,
        transcript_reused,
        ads_removed,
    })
}
