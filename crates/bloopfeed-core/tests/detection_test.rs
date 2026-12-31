use bloopfeed_core::detection::{
    parse_model_output, predictions_to_ranges, AdPrediction, ContentType, MatchConfig,
};
use bloopfeed_core::transcript::TranscriptSegment;

fn seg(start: f64, end: f64, text: &str) -> TranscriptSegment {
    TranscriptSegment {
        start,
        end,
        text: text.to_string(),
    }
}

#[test]
fn parse_accepts_plain_json() {
    let raw = r#"{"ad_segments":[{"segment_offset":59.8,"confidence":0.95}],"content_type":"promotional_external","confidence":0.9}"#;
    let parsed = parse_model_output(raw).unwrap();
    assert_eq!(parsed.ad_segments.len(), 1);
    assert!((parsed.ad_segments[0].segment_offset - 59.8).abs() < 1e-9);
    assert_eq!(parsed.content_type, Some(ContentType::PromotionalExternal));
}

#[test]
fn parse_accepts_fenced_and_surrounded_json() {
    let raw = "Here is the result:\n```json\n{\"ad_segments\": []}\n```\nThanks.";
    let parsed = parse_model_output(raw).unwrap();
    assert!(parsed.ad_segments.is_empty());
}

#[test]
fn parse_repairs_truncated_json_missing_closers() {
    let raw = r#"{"ad_segments":[{"segment_offset":10.5,"confidence":0.92}"#;
    let parsed = parse_model_output(raw).unwrap();
    assert_eq!(parsed.ad_segments.len(), 1);
    assert!((parsed.ad_segments[0].confidence - 0.92).abs() < 1e-9);
}

#[test]
fn parse_merges_duplicate_ad_segments_keys() {
    let raw = r#"{"ad_segments":[{"segment_offset":1.0,"confidence":0.9}],"ad_segments":[{"segment_offset":2.0,"confidence":0.8}]}"#;
    let parsed = parse_model_output(raw).unwrap();
    assert_eq!(parsed.ad_segments.len(), 2);
}

#[test]
fn parse_accepts_single_quotes_as_fallback() {
    let raw = "{'ad_segments': [{'segment_offset': 3.0, 'confidence': 0.7}]}";
    let parsed = parse_model_output(raw).unwrap();
    assert_eq!(parsed.ad_segments.len(), 1);
}

#[test]
fn parse_rejects_missing_ad_segments() {
    assert!(parse_model_output(r#"{"content_type":"transition"}"#).is_err());
}

#[test]
fn parse_rejects_empty_and_malformed_output() {
    assert!(parse_model_output("").is_err());
    assert!(parse_model_output("no json here").is_err());
    assert!(parse_model_output("{not json}").is_err());
}

#[test]
fn parse_drops_negative_offsets_and_clamps_confidence() {
    let raw = r#"{"ad_segments":[{"segment_offset":-1.0,"confidence":0.9},{"segment_offset":5.0,"confidence":1.7},{"segment_offset":6.0,"confidence":-0.2}]}"#;
    let parsed = parse_model_output(raw).unwrap();
    assert_eq!(parsed.ad_segments.len(), 2);
    assert!((parsed.ad_segments[0].confidence - 1.0).abs() < 1e-9);
    assert!((parsed.ad_segments[1].confidence - 0.0).abs() < 1e-9);
}

#[test]
fn parse_accepts_educational_slash_self_promo() {
    let raw = r#"{"ad_segments":[],"content_type":"educational/self_promo"}"#;
    let parsed = parse_model_output(raw).unwrap();
    assert_eq!(parsed.content_type, Some(ContentType::EducationalSelfPromo));
}

#[test]
fn parse_ignores_unknown_content_type() {
    let raw = r#"{"ad_segments":[],"content_type":"host_read_sponsor"}"#;
    let parsed = parse_model_output(raw).unwrap();
    assert_eq!(parsed.content_type, None);
}

#[test]
fn predictions_map_to_matching_segment_ranges() {
    let segments = vec![
        seg(0.0, 5.0, "intro"),
        seg(5.0, 15.0, "ad"),
        seg(15.0, 18.0, "ad end"),
        seg(18.0, 30.0, "show"),
    ];
    let predictions = vec![
        AdPrediction {
            segment_offset: 5.1,
            confidence: 0.91,
        },
        AdPrediction {
            segment_offset: 15.0,
            confidence: 0.95,
        },
    ];
    let cfg = MatchConfig {
        min_confidence: 0.8,
        tolerance_secs: 0.75,
    };
    let ranges = predictions_to_ranges(&predictions, &segments, &cfg);
    assert_eq!(ranges.len(), 1);
    assert!((ranges[0].start - 5.0).abs() < 1e-9);
    assert!((ranges[0].end - 18.0).abs() < 1e-9);
}

#[test]
fn predictions_filter_low_confidence_and_unknown_offsets() {
    let segments = vec![seg(0.0, 5.0, "intro"), seg(30.0, 40.0, "ad")];
    let predictions = vec![
        AdPrediction {
            segment_offset: 0.0,
            confidence: 0.5,
        },
        AdPrediction {
            segment_offset: 99.0,
            confidence: 0.99,
        },
        AdPrediction {
            segment_offset: 30.0,
            confidence: 0.8,
        },
    ];
    let cfg = MatchConfig {
        min_confidence: 0.8,
        tolerance_secs: 0.75,
    };
    let ranges = predictions_to_ranges(&predictions, &segments, &cfg);
    assert_eq!(ranges.len(), 1);
    assert!((ranges[0].start - 30.0).abs() < 1e-9);
    assert!((ranges[0].end - 40.0).abs() < 1e-9);
}

#[test]
fn predictions_deduplicate_same_segment() {
    let segments = vec![seg(10.0, 20.0, "ad")];
    let predictions = vec![
        AdPrediction {
            segment_offset: 10.0,
            confidence: 0.9,
        },
        AdPrediction {
            segment_offset: 10.1,
            confidence: 0.95,
        },
    ];
    let cfg = MatchConfig {
        min_confidence: 0.8,
        tolerance_secs: 0.75,
    };
    let ranges = predictions_to_ranges(&predictions, &segments, &cfg);
    assert_eq!(ranges.len(), 1);
    assert!((ranges[0].start - 10.0).abs() < 1e-9);
    assert!((ranges[0].end - 20.0).abs() < 1e-9);
}
