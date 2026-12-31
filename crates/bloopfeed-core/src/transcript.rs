use serde::{Deserialize, Serialize};
use thiserror::Error;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TranscriptSegment {
    pub start: f64,
    pub end: f64,
    pub text: String,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Transcript {
    pub language: Option<String>,
    pub segments: Vec<TranscriptSegment>,
}

impl Transcript {
    pub fn new(segments: Vec<TranscriptSegment>) -> Self {
        Self {
            language: None,
            segments,
        }
    }

    pub fn duration(&self) -> f64 {
        self.segments
            .iter()
            .map(|s| s.end)
            .filter(|e| e.is_finite())
            .fold(0.0_f64, f64::max)
            .max(0.0)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ChunkRange {
    pub start_seg: usize,
    pub end_seg: usize,
}

impl ChunkRange {
    pub fn len(&self) -> usize {
        self.end_seg.saturating_sub(self.start_seg)
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
}

#[derive(Debug, Error, PartialEq, Eq)]
pub enum ChunkError {
    #[error("chunk size must be greater than zero")]
    ZeroChunkSize,
    #[error("overlap must be smaller than chunk size")]
    OverlapTooLarge,
}

/// Split `total` segments into overlapping chunks. Each chunk has at most
/// `chunk_size` segments. Consecutive chunks share `overlap` segments.
pub fn chunk_ranges(
    total: usize,
    chunk_size: usize,
    overlap: usize,
) -> Result<Vec<ChunkRange>, ChunkError> {
    if chunk_size == 0 {
        return Err(ChunkError::ZeroChunkSize);
    }
    if overlap >= chunk_size {
        return Err(ChunkError::OverlapTooLarge);
    }
    if total == 0 {
        return Ok(Vec::new());
    }

    let step = chunk_size - overlap;
    let mut chunks = Vec::new();
    let mut start = 0usize;
    loop {
        let end = (start + chunk_size).min(total);
        chunks.push(ChunkRange {
            start_seg: start,
            end_seg: end,
        });
        if end >= total {
            break;
        }
        start += step;
    }
    Ok(chunks)
}

pub fn format_timestamp(secs: f64) -> String {
    if !secs.is_finite() || secs <= 0.0 {
        return "0".to_string();
    }
    let formatted = format!("{secs:.2}");
    let trimmed = formatted.trim_end_matches('0').trim_end_matches('.');
    if trimmed.is_empty() {
        "0".to_string()
    } else {
        trimmed.to_string()
    }
}

pub fn format_excerpt(
    segments: &[TranscriptSegment],
    includes_start: bool,
    includes_end: bool,
) -> String {
    let mut lines = Vec::with_capacity(segments.len() + 2);
    if includes_start {
        lines.push("[TRANSCRIPT START]".to_string());
    }
    for segment in segments {
        lines.push(format!(
            "[{}] {}",
            format_timestamp(segment.start),
            segment.text.trim()
        ));
    }
    if includes_end {
        lines.push("[TRANSCRIPT END]".to_string());
    }
    lines.join("\n")
}
