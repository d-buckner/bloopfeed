use serde::{Deserialize, Serialize};
use thiserror::Error;

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct TimeRange {
    pub start: f64,
    pub end: f64,
}

#[derive(Debug, Error, PartialEq, Eq)]
pub enum RangeError {
    #[error("range start and end must be finite")]
    NotFinite,
    #[error("range start must be non-negative")]
    NegativeStart,
    #[error("range end must be greater than or equal to start")]
    Inverted,
}

impl TimeRange {
    pub fn new(start: f64, end: f64) -> Result<Self, RangeError> {
        if !start.is_finite() || !end.is_finite() {
            return Err(RangeError::NotFinite);
        }
        if start < 0.0 {
            return Err(RangeError::NegativeStart);
        }
        if end < start {
            return Err(RangeError::Inverted);
        }
        Ok(Self { start, end })
    }

    pub fn duration(&self) -> f64 {
        (self.end - self.start).max(0.0)
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CutConfig {
    pub fade_ms: u32,
    pub min_ad_length_secs: f64,
    pub merge_gap_secs: f64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct CutPlan {
    pub ad_ranges: Vec<TimeRange>,
    pub keep_ranges: Vec<TimeRange>,
    pub fade_ms: u32,
}

/// Merge ad ranges that overlap or sit within `merge_gap_secs`. Clamp to the
/// episode, extend a trailing ad that starts within the merge gap of the end,
/// then drop ads shorter than `min_ad_length_secs`.
pub fn merge_ad_ranges(
    detected: &[TimeRange],
    duration_secs: f64,
    merge_gap_secs: f64,
    min_ad_length_secs: f64,
) -> Vec<TimeRange> {
    if !duration_secs.is_finite() || duration_secs <= 0.0 {
        return Vec::new();
    }
    let gap = if merge_gap_secs.is_finite() {
        merge_gap_secs.max(0.0)
    } else {
        0.0
    };

    let mut ranges: Vec<TimeRange> = detected
        .iter()
        .filter_map(|r| {
            if !r.start.is_finite() || !r.end.is_finite() {
                return None;
            }
            let start = r.start.max(0.0);
            let end = r.end.min(duration_secs);
            if end > start {
                Some(TimeRange { start, end })
            } else {
                None
            }
        })
        .collect();
    ranges.sort_by(|a, b| {
        a.start
            .partial_cmp(&b.start)
            .unwrap_or(std::cmp::Ordering::Equal)
    });

    let mut merged: Vec<TimeRange> = Vec::with_capacity(ranges.len());
    for r in ranges {
        match merged.last_mut() {
            Some(last) if r.start <= last.end + gap => {
                if r.end > last.end {
                    last.end = r.end;
                }
            }
            _ => merged.push(r),
        }
    }

    if let Some(last) = merged.last_mut() {
        if duration_secs - last.end <= gap {
            last.end = duration_secs;
        }
    }

    let min_len = if min_ad_length_secs.is_finite() {
        min_ad_length_secs.max(0.0)
    } else {
        0.0
    };
    merged.retain(|r| r.duration() + 1e-9 >= min_len);
    merged
}

/// Compute the full cut plan for an episode.
pub fn plan_cuts(duration_secs: f64, detected: &[TimeRange], config: &CutConfig) -> CutPlan {
    if !duration_secs.is_finite() || duration_secs <= 0.0 {
        return CutPlan {
            ad_ranges: Vec::new(),
            keep_ranges: Vec::new(),
            fade_ms: config.fade_ms,
        };
    }

    let ad_ranges = merge_ad_ranges(
        detected,
        duration_secs,
        config.merge_gap_secs,
        config.min_ad_length_secs,
    );

    let mut keep_ranges = Vec::new();
    let mut cursor = 0.0;
    for ad in &ad_ranges {
        if ad.start > cursor + 1e-9 {
            keep_ranges.push(TimeRange {
                start: cursor,
                end: ad.start,
            });
        }
        cursor = cursor.max(ad.end);
    }
    if cursor < duration_secs - 1e-9 {
        keep_ranges.push(TimeRange {
            start: cursor,
            end: duration_secs,
        });
    }

    CutPlan {
        ad_ranges,
        keep_ranges,
        fade_ms: config.fade_ms,
    }
}
