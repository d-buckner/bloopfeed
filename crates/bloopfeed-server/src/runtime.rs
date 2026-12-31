use std::path::PathBuf;
use std::sync::{Arc, RwLock};

use async_trait::async_trait;
use bloopfeed_core::config::{Config, TranscribeConfig};
use bloopfeed_core::detection::DetectionResponse;
use bloopfeed_core::jobs::JobStatus;
use bloopfeed_core::pipeline::{
    ClassifyRequest, CutRequest, DownloadedAudio, PipelineError, PipelineIo, ProcessedAudio,
};
use bloopfeed_core::progress::ProgressReporter;
use bloopfeed_core::transcript::Transcript;
use bloopfeed_media::classifier::OpenAiClassifier;
use bloopfeed_media::feed_fetch::ReqwestFeedFetcher;
use bloopfeed_media::transcribe::OpenAiTranscriber;
use bloopfeed_store::{EpisodeRecord, FeedRecord, JobRecord, Store};

use crate::sync::{FeedFetcher, FetchedFeed};
use crate::worker::PipelineIoFactory;

pub struct RuntimeFeedFetcher {
    inner: ReqwestFeedFetcher,
}

impl RuntimeFeedFetcher {
    pub fn new(timeout_secs: u64) -> Result<Self, bloopfeed_media::MediaError> {
        Ok(Self {
            inner: ReqwestFeedFetcher::new(timeout_secs)?,
        })
    }
}

#[async_trait]
impl FeedFetcher for RuntimeFeedFetcher {
    async fn fetch(
        &self,
        url: &str,
        etag: Option<&str>,
        last_modified: Option<&str>,
    ) -> Result<FetchedFeed, String> {
        let fetched = self
            .inner
            .fetch(url, etag, last_modified)
            .await
            .map_err(|e| e.to_string())?;
        Ok(FetchedFeed {
            not_modified: fetched.not_modified,
            feed: fetched.feed,
            etag: fetched.etag,
            last_modified: fetched.last_modified,
        })
    }
}

pub struct RuntimeIoFactory {
    pub store: Store,
    pub config: Arc<RwLock<Config>>,
    pub data_dir: PathBuf,
}

impl PipelineIoFactory for RuntimeIoFactory {
    fn for_job(
        &self,
        job: &JobRecord,
        episode: &EpisodeRecord,
        _feed: &FeedRecord,
    ) -> Arc<dyn PipelineIo> {
        let config = self.config.read().unwrap().clone();
        let classifier = OpenAiClassifier::new(
            config.llm.base_url.clone(),
            config.llm.api_key.clone(),
            config.llm.model.clone(),
            config.llm.max_tokens,
            config.llm.timeout_secs,
        )
        .map_err(|e| e.to_string());
        let transcriber = OpenAiTranscriber::new(config.transcribe.timeout_secs)
            .map_err(|e| e.to_string());
        Arc::new(RuntimePipelineIo {
            store: self.store.clone(),
            job_id: job.id.clone(),
            episode_uuid: episode.uuid.clone(),
            data_dir: self.data_dir.clone(),
            transcribe_config: config.transcribe.clone(),
            classifier,
            transcriber,
        })
    }
}

struct RuntimePipelineIo {
    store: Store,
    job_id: String,
    episode_uuid: String,
    data_dir: PathBuf,
    transcribe_config: TranscribeConfig,
    classifier: Result<OpenAiClassifier, String>,
    transcriber: Result<OpenAiTranscriber, String>,
}

impl RuntimePipelineIo {
    fn episode_dir(&self) -> PathBuf {
        self.data_dir.join("audio").join(&self.episode_uuid)
    }

    async fn download_impl(
        &self,
        url: &str,
        progress: Option<&dyn ProgressReporter>,
    ) -> Result<DownloadedAudio, PipelineError> {
        let dir = self.episode_dir();
        tokio::fs::create_dir_all(&dir)
            .await
            .map_err(|e| PipelineError::Download(format!("could not create audio dir: {e}")))?;
        let path = dir.join("source.audio");
        bloopfeed_media::download::download_audio_with_progress(url, &path, progress)
            .await
            .map_err(|e| PipelineError::Download(e.to_string()))?;
        let duration_secs = bloopfeed_media::ffmpeg::probe_duration_secs(&path)
            .await
            .map_err(|e| PipelineError::Download(e.to_string()))?;
        Ok(DownloadedAudio {
            path,
            duration_secs,
        })
    }

    async fn cut_impl(
        &self,
        request: CutRequest<'_>,
        progress: Option<&dyn ProgressReporter>,
    ) -> Result<ProcessedAudio, PipelineError> {
        let dir = self.episode_dir();
        tokio::fs::create_dir_all(&dir)
            .await
            .map_err(|e| PipelineError::Cut(format!("could not create audio dir: {e}")))?;
        let output = dir.join("processed.mp3");
        let duration_secs = bloopfeed_media::ffmpeg::cut_audio_with_progress(
            request.source_path,
            &output,
            request.keep_ranges,
            request.fade_ms,
            request.total_duration_secs,
            progress,
        )
        .await
        .map_err(|e| PipelineError::Cut(e.to_string()))?;
        Ok(ProcessedAudio {
            path: output,
            duration_secs,
        })
    }
}

#[async_trait]
impl PipelineIo for RuntimePipelineIo {
    async fn download(&self, url: &str) -> Result<DownloadedAudio, PipelineError> {
        self.download_impl(url, None).await
    }

    async fn download_with_progress(
        &self,
        url: &str,
        progress: &dyn ProgressReporter,
    ) -> Result<DownloadedAudio, PipelineError> {
        self.download_impl(url, Some(progress)).await
    }

    async fn transcribe(
        &self,
        audio: &DownloadedAudio,
        _config: &TranscribeConfig,
    ) -> Result<Transcript, PipelineError> {
        let transcriber = self
            .transcriber
            .as_ref()
            .map_err(|e| PipelineError::Transcribe(e.clone()))?;
        transcriber
            .transcribe_file(&audio.path, &self.transcribe_config)
            .await
            .map_err(|e| PipelineError::Transcribe(e.to_string()))
    }

    async fn transcribe_with_progress(
        &self,
        audio: &DownloadedAudio,
        _config: &TranscribeConfig,
        progress: &dyn ProgressReporter,
    ) -> Result<Transcript, PipelineError> {
        let transcriber = self
            .transcriber
            .as_ref()
            .map_err(|e| PipelineError::Transcribe(e.clone()))?;
        transcriber
            .transcribe_file_with_progress(&audio.path, &self.transcribe_config, Some(progress))
            .await
            .map_err(|e| PipelineError::Transcribe(e.to_string()))
    }

    async fn classify(
        &self,
        request: ClassifyRequest<'_>,
    ) -> Result<DetectionResponse, PipelineError> {
        let classifier = self
            .classifier
            .as_ref()
            .map_err(|e| PipelineError::Classify {
                chunk: request.chunk_index,
                message: e.clone(),
            })?;
        classifier
            .classify(
                request.chunk_index,
                request.system_prompt,
                request.user_prompt,
            )
            .await
            .map_err(|e| PipelineError::Classify {
                chunk: request.chunk_index,
                message: e.to_string(),
            })
    }

    async fn cut(&self, request: CutRequest<'_>) -> Result<ProcessedAudio, PipelineError> {
        self.cut_impl(request, None).await
    }

    async fn cut_with_progress(
        &self,
        request: CutRequest<'_>,
        progress: &dyn ProgressReporter,
    ) -> Result<ProcessedAudio, PipelineError> {
        self.cut_impl(request, Some(progress)).await
    }

    async fn is_cancelled(&self, _episode_id: i64) -> Result<bool, PipelineError> {
        let job = self
            .store
            .get_job(&self.job_id)
            .await
            .map_err(|e| PipelineError::Io(e.to_string()))?;
        Ok(job.is_none_or(|job| job.status == JobStatus::Cancelled))
    }
}
