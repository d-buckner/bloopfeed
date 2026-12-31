use std::sync::{Arc, RwLock};

use chrono::{DateTime, Utc};
use bloopfeed_core::config::Config;
use bloopfeed_core::jobs::RetryPolicy;
use bloopfeed_core::pipeline::{
    run_pipeline, PipelineConfig, PipelineError, PipelineInput, PipelineIo,
};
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
        self.store
            .update_job_progress(&job.id, 10.0, "processing")
            .await?;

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

        match run_pipeline(input, &pipeline_config, io.as_ref()).await {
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
