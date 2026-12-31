use std::sync::{Arc, RwLock};

use async_trait::async_trait;
use chrono::{DateTime, Utc};
use bloopfeed_core::config::Config;
use bloopfeed_core::jobs::RetryPolicy;
use bloopfeed_core::pipeline::{
    run_pipeline_with_progress, PipelineConfig, PipelineError, PipelineInput, PipelineIo,
};
use bloopfeed_core::progress::{PipelineStage, ProgressReporter, StageProgress};
use bloopfeed_core::prompt::SYSTEM_PROMPT;
use bloopfeed_store::{EpisodeRecord, FeedRecord, JobRecord, Store, StoreError};

pub trait PipelineIoFactory: Send + Sync {
    fn for_job(
        &self,
        job: &JobRecord,
        episode: &EpisodeRecord,
        feed: &FeedRecord,
    ) -> Arc<dyn PipelineIo>;
}

const STAGE_WEIGHTS: [(PipelineStage, f64); 4] = [
    (PipelineStage::Download, 10.0),
    (PipelineStage::Transcribe, 40.0),
    (PipelineStage::Detect, 35.0),
    (PipelineStage::Cut, 15.0),
];

fn stage_order(stage: PipelineStage) -> usize {
    match stage {
        PipelineStage::Download => 0,
        PipelineStage::Transcribe => 1,
        PipelineStage::Detect => 2,
        PipelineStage::Cut => 3,
    }
}

fn overall_progress(stage: PipelineStage, fraction: f64, skipped: &[PipelineStage]) -> f64 {
    let fraction = if fraction.is_finite() {
        fraction.clamp(0.0, 1.0)
    } else {
        0.0
    };
    let current_order = stage_order(stage);
    let mut total = 0.0;
    for (candidate, weight) in STAGE_WEIGHTS {
        if skipped.contains(&candidate) {
            total += weight;
            continue;
        }
        let order = stage_order(candidate);
        if order < current_order {
            total += weight;
        } else if candidate == stage {
            total += weight * fraction;
        }
    }
    total.clamp(0.0, 100.0)
}

struct JobProgressReporter {
    store: Store,
    job_id: String,
    skipped: Vec<PipelineStage>,
    skipped_names: Vec<String>,
    last: std::sync::Mutex<Option<(i64, String)>>,
}

impl JobProgressReporter {
    fn new(store: Store, job_id: String, skipped: Vec<PipelineStage>) -> Self {
        let skipped_names = skipped
            .iter()
            .map(|stage| stage.as_str().to_string())
            .collect();
        Self {
            store,
            job_id,
            skipped,
            skipped_names,
            last: std::sync::Mutex::new(None),
        }
    }

    async fn persist(&self, stage: PipelineStage, fraction: f64) {
        let overall = overall_progress(stage, fraction, &self.skipped);
        let step = stage.as_str();
        let rounded = overall.round() as i64;
        let should_write = {
            let mut last = self.last.lock().unwrap();
            let key = (rounded, step.to_string());
            if last.as_ref() == Some(&key) {
                false
            } else {
                *last = Some(key);
                true
            }
        };
        if !should_write {
            return;
        }
        if let Err(err) = self
            .store
            .update_job_stage(
                &self.job_id,
                overall,
                step,
                fraction.clamp(0.0, 1.0) * 100.0,
                &self.skipped_names,
                Utc::now(),
            )
            .await
        {
            tracing::warn!(job_id = %self.job_id, "could not store job progress: {err}");
        }
    }
}

#[async_trait]
impl ProgressReporter for JobProgressReporter {
    async fn report(&self, progress: StageProgress) {
        self.persist(progress.stage, progress.fraction).await;
    }
}

pub struct Worker {
    pub store: Store,
    pub config: Arc<RwLock<Config>>,
    pub io_factory: Arc<dyn PipelineIoFactory>,
    pub lease_secs: u64,
    pub retry_base_secs: u64,
    pub retry_max_secs: u64,
    pub system_prompt: String,
}

impl Worker {
    pub fn new(
        store: Store,
        config: Arc<RwLock<Config>>,
        io_factory: Arc<dyn PipelineIoFactory>,
    ) -> Self {
        Self {
            store,
            config,
            io_factory,
            lease_secs: 600,
            retry_base_secs: 30,
            retry_max_secs: 3600,
            system_prompt: SYSTEM_PROMPT.to_string(),
        }
    }

    fn retry_policy(&self, max_attempts: u32) -> RetryPolicy {
        RetryPolicy {
            max_attempts,
            base_delay_secs: self.retry_base_secs,
            max_delay_secs: self.retry_max_secs,
        }
    }

    pub async fn run_once(&self, now: DateTime<Utc>) -> Result<bool, StoreError> {
        let Some(job) = self.store.claim_next_job(now, self.lease_secs).await? else {
            return Ok(false);
        };

        let episode = match self.store.get_episode(job.episode_id).await? {
            Some(episode) => episode,
            None => {
                let policy = self.retry_policy(job.max_attempts);
                self.store
                    .fail_job(&job.id, "episode not found", now, &policy)
                    .await?;
                return Ok(true);
            }
        };
        let feed = match self.store.get_feed(episode.feed_id).await? {
            Some(feed) => feed,
            None => {
                let policy = self.retry_policy(job.max_attempts);
                self.store
                    .fail_job(&job.id, "feed not found", now, &policy)
                    .await?;
                return Ok(true);
            }
        };

        let config = self.config.read().unwrap().clone();
        let io = self.io_factory.for_job(&job, &episode, &feed);
        let skipped = if episode.transcript.is_some() {
            vec![PipelineStage::Transcribe]
        } else {
            Vec::new()
        };
        let skipped_names: Vec<String> = skipped
            .iter()
            .map(|stage| stage.as_str().to_string())
            .collect();
        self.store
            .update_job_stage(
                &job.id,
                0.0,
                PipelineStage::Download.as_str(),
                0.0,
                &skipped_names,
                Utc::now(),
            )
            .await?;
        let reporter = JobProgressReporter::new(self.store.clone(), job.id.clone(), skipped);

        let input = PipelineInput {
            episode_id: episode.id,
            podcast_title: feed.title.clone(),
            episode_title: episode.title.clone(),
            audio_url: episode.download_url.clone(),
            transcript: episode.transcript.clone(),
        };
        let pipeline_config = PipelineConfig {
            processing: config.processing.clone(),
            transcribe: config.transcribe.clone(),
            system_prompt: self.system_prompt.clone(),
        };

        match run_pipeline_with_progress(input, &pipeline_config, io.as_ref(), &reporter).await {
            Ok(output) => {
                let path = output.processed_audio.path.to_string_lossy().to_string();
                self.store
                    .save_episode_result(
                        episode.id,
                        &path,
                        output.processed_audio.duration_secs,
                        &output.transcript,
                        &output.ad_ranges,
                    )
                    .await?;
                self.store.complete_job(&job.id, now).await?;
            }
            Err(PipelineError::Cancelled) => {
                self.store.cancel_job(&job.id, now).await?;
            }
            Err(err) => {
                let policy = self.retry_policy(job.max_attempts);
                self.store
                    .fail_job(&job.id, &err.to_string(), now, &policy)
                    .await?;
            }
        }
        Ok(true)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn overall_progress_uses_stage_weights_and_skipped_transcription() {
        assert!((overall_progress(PipelineStage::Download, 0.5, &[]) - 5.0).abs() < 1e-6);
        assert!((overall_progress(PipelineStage::Transcribe, 0.4, &[]) - 26.0).abs() < 1e-6);
        assert!(
            (overall_progress(
                PipelineStage::Detect,
                0.5,
                &[PipelineStage::Transcribe]
            ) - 67.5)
                .abs()
                < 1e-6
        );
        assert!((overall_progress(PipelineStage::Cut, 0.75, &[]) - 96.25).abs() < 1e-6);
    }
}
