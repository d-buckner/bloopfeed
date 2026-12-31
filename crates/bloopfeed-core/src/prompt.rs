pub const SYSTEM_PROMPT: &str = r#"You identify advertisements in podcast transcript excerpts.

Return only JSON with this shape:
{"ad_segments":[{"segment_offset":<seconds>,"confidence":<0.0-1.0>}],"content_type":"<taxonomy>","confidence":<0.0-1.0>}

content_type is one of: "technical_discussion", "educational/self_promo", "promotional_external", "transition".

Rules:
- An advertisement is external sponsor or promotional content with sales intent: sponsor reads, promo codes, URLs, discounts, movie or product trailers, and "brought to you by" announcements.
- Do not mark technical discussion, company examples, or educational content as an advertisement.
- Host self-promotion for the show's own products, such as Patreon, merch, a newsletter, or a YouTube channel, is lower confidence unless it has clear external sponsorship language.
- Include transitions that belong to an ad block, such as "a word from our sponsor", "we'll be right back", and "back to the show".
- Output one ad_segments entry for EVERY transcript line that is part of an ad block, using the exact start timestamp shown for that line. Do not output only the first line of an ad block.
- Copy timestamps verbatim from transcript lines. Do not invent or estimate timestamps.
- A sponsor break can contain several ads back to back, and one ad can span many lines. Mark every line of every ad.
- If there are no ads, return {"ad_segments":[]}.
"#;

pub fn build_user_prompt(podcast_title: &str, transcript_excerpt: &str) -> String {
    format!(
        "You are analyzing \"{podcast_title}\".\n\
Return only the JSON contract from the system prompt for the transcript excerpt below.\n\n\
{transcript_excerpt}"
    )
}
