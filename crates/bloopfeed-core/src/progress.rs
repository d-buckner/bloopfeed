use async_trait::async_trait;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PipelineStage {
    Download,
    Transcribe,
    Detect,
    Cut,
}

impl PipelineStage {
    pub fn as_str(self) -> &'static str {
        match self {
            PipelineStage::Download => "download",
            PipelineStage::Transcribe => "transcribe",
            PipelineStage::Detect => "detect",
            PipelineStage::Cut => "cut",
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct StageProgress {
    pub stage: PipelineStage,
    pub fraction: f64,
}

impl StageProgress {
    pub fn new(stage: PipelineStage, fraction: f64) -> Self {
        let fraction = if fraction.is_finite() {
            fraction.clamp(0.0, 1.0)
        } else {
            0.0
        };
        Self { stage, fraction }
    }
}

#[async_trait]
pub trait ProgressReporter: Send + Sync {
    async fn report(&self, progress: StageProgress);
}

pub struct NoProgress;

#[async_trait]
impl ProgressReporter for NoProgress {
    async fn report(&self, _progress: StageProgress) {}
}
