pub const SYSTEM_PROMPT: &str = r#"You identify advertisements in podcast transcript excerpts.

Return only JSON with this shape:
{"ad_segments":[{"segment_offset":<seconds>,"confidence":<0.0-1.0>}],"content_type":"<taxonomy>","confidence":<0.0-1.0>}\n\ncontent_type is one of: "technical_discussion", "educational/self_promo", "promotional_external", "transition".

Rules:
- An advertisement is external sponsor or promotional content with sales intent, such as a sponsor read, promo code, URL, or discount offer.
- Do not mark technical discussion, company examples, or educational content as an advertisement.
- Host self-promotion for their own products is lower confidence unless it has clear external sponsorship language.
- Include transitions that belong to the ad block, such as "a word from our sponsor" and "back to the show".
- segment_offset is the start timestamp in seconds from the transcript line.
- If there are no ads, return {"ad_segments":[]}.
- Keep ad blocks contiguous so the whole ad is removed.
"#;

pub fn build_user_prompt(podcast_title: &str, transcript_excerpt: &str) -> String {
    format!(
        "You are analyzing \"{podcast_title}\".\n\
Return only the JSON contract from the system prompt for the transcript excerpt below.\n\n\
{transcript_excerpt}"
    )
}
