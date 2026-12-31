use bloopfeed_core::transcript::{
    chunk_ranges, format_excerpt, format_timestamp, Transcript, TranscriptSegment,
};

fn seg(start: f64, end: f64, text: &str) -> TranscriptSegment {
    TranscriptSegment {
        start,
        end,
        text: text.to_string(),
    }
}

#[test]
fn chunk_ranges_splits_with_overlap() {
    let chunks = chunk_ranges(10, 6, 2).unwrap();
    assert_eq!(chunks.len(), 2);
    assert_eq!((chunks[0].start_seg, chunks[0].end_seg), (0, 6));
    assert_eq!((chunks[1].start_seg, chunks[1].end_seg), (4, 10));
}

#[test]
fn chunk_ranges_advances_by_step_and_covers_every_segment() {
    let chunks = chunk_ranges(12, 5, 1).unwrap();
    assert_eq!(
        chunks
            .iter()
            .map(|c| (c.start_seg, c.end_seg))
            .collect::<Vec<_>>(),
        vec![(0, 5), (4, 9), (8, 12)]
    );
    let mut covered = vec![false; 12];
    for chunk in &chunks {
        for slot in covered
            .iter_mut()
            .take(chunk.end_seg)
            .skip(chunk.start_seg)
        {
            *slot = true;
        }
    }
    assert!(covered.into_iter().all(|v| v));
}

#[test]
fn chunk_ranges_handles_small_transcript() {
    let chunks = chunk_ranges(3, 10, 2).unwrap();
    assert_eq!(chunks.len(), 1);
    assert_eq!((chunks[0].start_seg, chunks[0].end_seg), (0, 3));
}

#[test]
fn chunk_ranges_handles_empty_transcript() {
    assert!(chunk_ranges(0, 5, 2).unwrap().is_empty());
}

#[test]
fn chunk_ranges_rejects_invalid_overlap() {
    assert!(chunk_ranges(10, 5, 5).is_err());
    assert!(chunk_ranges(10, 0, 0).is_err());
    assert!(chunk_ranges(10, 5, 6).is_err());
}

#[test]
fn format_timestamp_trims_trailing_zeros() {
    assert_eq!(format_timestamp(0.0), "0");
    assert_eq!(format_timestamp(59.8), "59.8");
    assert_eq!(format_timestamp(59.85), "59.85");
    assert_eq!(format_timestamp(60.0), "60");
    assert_eq!(format_timestamp(-5.0), "0");
}

#[test]
fn format_excerpt_adds_markers_only_when_requested() {
    let segments = vec![seg(1.5, 2.0, "hello"), seg(2.0, 4.0, "world")];
    let plain = format_excerpt(&segments, false, false);
    assert_eq!(plain, "[1.5] hello\n[2] world");

    let marked = format_excerpt(&segments, true, true);
    assert_eq!(marked, "[TRANSCRIPT START]\n[1.5] hello\n[2] world\n[TRANSCRIPT END]");
}

#[test]
fn transcript_duration_uses_last_segment_end() {
    let transcript = Transcript::new(vec![seg(0.0, 10.0, "a"), seg(10.0, 25.5, "b")]);
    assert!((transcript.duration() - 25.5).abs() < 1e-6);
    let empty = Transcript::new(vec![]);
    assert_eq!(empty.duration(), 0.0);
}
