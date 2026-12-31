use serde::de::{self, Deserializer, MapAccess, Visitor};
use serde::{Deserialize, Serialize};
use std::fmt;
use thiserror::Error;

use crate::time::TimeRange;
use crate::transcript::TranscriptSegment;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ContentType {
    #[serde(rename = "technical_discussion")]
    TechnicalDiscussion,
    #[serde(rename = "educational/self_promo", alias = "educational_self_promo")]
    EducationalSelfPromo,
    #[serde(rename = "promotional_external")]
    PromotionalExternal,
    #[serde(rename = "transition")]
    Transition,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AdPrediction {
    pub segment_offset: f64,
    pub confidence: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct DetectionResponse {
    pub ad_segments: Vec<AdPrediction>,
    pub content_type: Option<ContentType>,
    pub confidence: Option<f64>,
}

impl ContentType {
    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "technical_discussion" => Some(Self::TechnicalDiscussion),
            "educational/self_promo" | "educational_self_promo" => Some(Self::EducationalSelfPromo),
            "promotional_external" => Some(Self::PromotionalExternal),
            "transition" => Some(Self::Transition),
            _ => None,
        }
    }
}

impl<'de> Deserialize<'de> for DetectionResponse {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        struct ResponseVisitor;

        impl<'de> Visitor<'de> for ResponseVisitor {
            type Value = DetectionResponse;

            fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
                formatter.write_str("a detection response object with ad_segments")
            }

            fn visit_map<A>(self, mut map: A) -> Result<Self::Value, A::Error>
            where
                A: MapAccess<'de>,
            {
                let mut ad_segments: Option<Vec<AdPrediction>> = None;
                let mut content_type: Option<ContentType> = None;
                let mut confidence: Option<f64> = None;

                while let Some(key) = map.next_key::<String>()? {
                    match key.as_str() {
                        "ad_segments" => {
                            let mut incoming: Vec<AdPrediction> =
                                map.next_value::<Option<Vec<AdPrediction>>>()?.unwrap_or_default();
                            ad_segments.get_or_insert_with(Vec::new).append(&mut incoming);
                        }
                        "content_type" => {
                            let raw: Option<String> = map.next_value()?;
                            content_type = raw.as_deref().and_then(ContentType::parse);
                        }
                        "confidence" => {
                            confidence = map.next_value::<Option<f64>>()?;
                        }
                        _ => {
                            let _ = map.next_value::<de::IgnoredAny>()?;
                        }
                    }
                }

                let ad_segments =
                    ad_segments.ok_or_else(|| de::Error::missing_field("ad_segments"))?;
                Ok(DetectionResponse {
                    ad_segments,
                    content_type,
                    confidence,
                })
            }
        }

        deserializer.deserialize_map(ResponseVisitor)
    }
}

#[derive(Debug, Error, PartialEq, Eq)]
pub enum DetectionParseError {
    #[error("model output is empty")]
    Empty,
    #[error("model output has no JSON object")]
    NoJsonObject,
    #[error("model output has invalid JSON: {0}")]
    InvalidJson(String),
}

pub fn parse_model_output(raw: &str) -> Result<DetectionResponse, DetectionParseError> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err(DetectionParseError::Empty);
    }
    let start = trimmed
        .find('{')
        .ok_or(DetectionParseError::NoJsonObject)?;
    let body = &trimmed[start..];
    let candidate = extract_or_repair_json(body);

    let first_error = match serde_json::from_str::<DetectionResponse>(&candidate) {
        Ok(response) => return Ok(sanitize(response)),
        Err(err) => err,
    };

    let single_quoted = candidate.replace('\'', "\"");
    if single_quoted != candidate {
        if let Ok(response) = serde_json::from_str::<DetectionResponse>(&single_quoted) {
            return Ok(sanitize(response));
        }
    }

    Err(DetectionParseError::InvalidJson(first_error.to_string()))
}

fn sanitize(mut response: DetectionResponse) -> DetectionResponse {
    response.ad_segments.retain(|pred| {
        pred.segment_offset.is_finite()
            && pred.segment_offset >= 0.0
            && pred.confidence.is_finite()
    });
    for pred in &mut response.ad_segments {
        pred.confidence = pred.confidence.clamp(0.0, 1.0);
    }
    response
}

fn extract_or_repair_json(body: &str) -> String {
    let mut stack: Vec<char> = Vec::new();
    let mut in_string = false;
    let mut escaped = false;

    for (idx, ch) in body.char_indices() {
        if in_string {
            if escaped {
                escaped = false;
            } else if ch == '\\' {
                escaped = true;
            } else if ch == '"' {
                in_string = false;
            }
            continue;
        }
        match ch {
            '"' => in_string = true,
            '{' | '[' => stack.push(ch),
            '}' | ']' => {
                stack.pop();
                if stack.is_empty() {
                    return body[..=idx].to_string();
                }
            }
            _ => {}
        }
    }

    let mut repaired = body.trim_end().to_string();
    if in_string {
        repaired.push('"');
    }
    repaired = repaired
        .trim_end_matches(|c: char| c == ',' || c.is_whitespace())
        .to_string();
    for open in stack.iter().rev() {
        repaired.push(if *open == '{' { '}' } else { ']' });
    }
    repaired
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MatchConfig {
    pub min_confidence: f64,
    pub tolerance_secs: f64,
}

pub fn predictions_to_ranges(
    predictions: &[AdPrediction],
    segments: &[TranscriptSegment],
    config: &MatchConfig,
) -> Vec<TimeRange> {
    let mut ranges: Vec<TimeRange> = Vec::new();
    for pred in predictions {
        if !pred.segment_offset.is_finite()
            || !pred.confidence.is_finite()
            || pred.segment_offset < 0.0
            || pred.confidence + 1e-9 < config.min_confidence
        {
            continue;
        }

        let mut best: Option<(f64, &TranscriptSegment)> = None;
        for segment in segments {
            let diff = (segment.start - pred.segment_offset).abs();
            if diff <= config.tolerance_secs
                && best.is_none_or(|(best_diff, _)| diff < best_diff)
            {
                best = Some((diff, segment));
            }
        }

        let Some((_, segment)) = best else {
            continue;
        };
        let start = segment.start.max(0.0);
        let end = segment.end;
        if end.is_finite() && end > start {
            ranges.push(TimeRange { start, end });
        }
    }

    ranges.sort_by(|a, b| {
        a.start
            .partial_cmp(&b.start)
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    let mut merged: Vec<TimeRange> = Vec::with_capacity(ranges.len());
    for r in ranges {
        match merged.last_mut() {
            Some(last) if r.start <= last.end + 1e-9 => {
                if r.end > last.end {
                    last.end = r.end;
                }
            }
            _ => merged.push(r),
        }
    }
    merged
}
