use chrono::{TimeZone, Utc};
use bloopfeed_core::rss::{
    format_itunes_duration, parse_feed, render_feed_etag, render_feed_xml, RenderEpisode,
    RenderFeed,
};

const SAMPLE_RSS: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<rss version="2.0" xmlns:itunes="http://www.itunes.com/dtds/podcast-1.0.dtd" xmlns:content="http://purl.org/rss/1.0/modules/content/">
<channel>
  <title>Example Show</title>
  <link>https://example.com</link>
  <description>An example podcast</description>
  <itunes:author>Host Person</itunes:author>
  <itunes:image href="https://example.com/art.jpg"/>
  <language>en-us</language>
  <item>
    <title>Episode One</title>
    <guid isPermaLink="false">tag:example.com,2024:1</guid>
    <description>First desc</description>
    <enclosure url="https://cdn.example.com/1.mp3" length="12345" type="audio/mpeg"/>
    <pubDate>Mon, 01 Jan 2024 12:00:00 +0000</pubDate>
    <itunes:duration>1:02:03</itunes:duration>
    <itunes:image href="https://example.com/ep1.jpg"/>
    <itunes:season>2</itunes:season>
    <itunes:episode>7</itunes:episode>
  </item>
  <item>
    <title>No Audio</title>
    <guid>no-audio</guid>
  </item>
  <item>
    <title>Episode Two</title>
    <guid isPermaLink="false">ep-2</guid>
    <enclosure url="https://cdn.example.com/2.mp3" length="999" type="audio/mpeg"/>
    <pubDate>Tue, 02 Jan 2024 12:00:00 +0000</pubDate>
    <itunes:duration>605</itunes:duration>
  </item>
</channel>
</rss>"#;

#[test]
fn parse_feed_extracts_channel_and_episodes() {
    let feed = parse_feed(SAMPLE_RSS.as_bytes()).unwrap();
    assert_eq!(feed.title, "Example Show");
    assert_eq!(feed.description.as_deref(), Some("An example podcast"));
    assert_eq!(feed.author.as_deref(), Some("Host Person"));
    assert_eq!(feed.image_url.as_deref(), Some("https://example.com/art.jpg"));
    assert_eq!(feed.language.as_deref(), Some("en-us"));
    assert_eq!(feed.episodes.len(), 2);

    let first = &feed.episodes[0];
    assert_eq!(first.guid, "tag:example.com,2024:1");
    assert_eq!(first.title, "Episode One");
    assert_eq!(first.download_url, "https://cdn.example.com/1.mp3");
    assert_eq!(first.description.as_deref(), Some("First desc"));
    assert_eq!(first.duration_secs, Some(3723.0));
    assert_eq!(first.image_url.as_deref(), Some("https://example.com/ep1.jpg"));
    assert_eq!(first.release_date, Some(Utc.with_ymd_and_hms(2024, 1, 1, 12, 0, 0).unwrap()));
    assert_eq!(first.season, Some(2));
    assert_eq!(first.episode_number, Some(7));

    let second = &feed.episodes[1];
    assert_eq!(second.guid, "ep-2");
    assert_eq!(second.duration_secs, Some(605.0));
    assert_eq!(second.season, None);
    assert_eq!(second.episode_number, None);
}

#[test]
fn parse_feed_ignores_non_numeric_season_and_episode() {
    let xml = r#"<rss version="2.0" xmlns:itunes="http://www.itunes.com/dtds/podcast-1.0.dtd"><channel><title>T</title>
    <item><title>One</title><guid>g1</guid><itunes:season>abc</itunes:season><itunes:episode>4</itunes:episode><enclosure url="https://x/a.mp3" type="audio/mpeg"/></item>
    </channel></rss>"#;
    let feed = parse_feed(xml.as_bytes()).unwrap();
    assert_eq!(feed.episodes[0].season, None);
    assert_eq!(feed.episodes[0].episode_number, Some(4));
}

#[test]
fn parse_feed_rejects_invalid_xml() {
    assert!(parse_feed(b"not xml").is_err());
}

#[test]
fn parse_feed_skips_entries_without_audio_and_falls_back_guid() {
    let xml = r#"<rss version="2.0"><channel><title>T</title>
    <item><title>One</title><enclosure url="https://x/a.mp3" type="audio/mpeg"/></item>
    </channel></rss>"#;
    let feed = parse_feed(xml.as_bytes()).unwrap();
    assert_eq!(feed.episodes.len(), 1);
    assert!(!feed.episodes[0].guid.is_empty());
}

#[test]
fn format_itunes_duration_formats_ranges() {
    assert_eq!(format_itunes_duration(0), "00:00");
    assert_eq!(format_itunes_duration(65), "01:05");
    assert_eq!(format_itunes_duration(3723), "1:02:03");
}

fn render_fixture() -> (RenderFeed, Vec<RenderEpisode>) {
    let feed = RenderFeed {
        uuid: "feed-uuid".to_string(),
        title: "Example Show".to_string(),
        description: Some("A & B <tag>".to_string()),
        author: Some("Host".to_string()),
        image_url: Some("https://example.com/art.jpg".to_string()),
        language: Some("en".to_string()),
        last_changed_at: Utc.with_ymd_and_hms(2024, 2, 1, 10, 0, 0).unwrap(),
    };
    let episodes = vec![
        RenderEpisode {
            uuid: "ep-old".to_string(),
            guid: "guid-old".to_string(),
            title: "Old <Episode>".to_string(),
            description: Some("<p>Hello &amp; welcome</p>".to_string()),
            release_date: Some(Utc.with_ymd_and_hms(2024, 1, 1, 12, 0, 0).unwrap()),
            duration_secs: Some(65.0),
            image_url: Some("https://example.com/ep1.jpg".to_string()),
            enclosure_url: "https://base/audio/ep-old.mp3".to_string(),
            enclosure_length: 1234,
            season: Some(1),
            episode_number: Some(3),
        },
        RenderEpisode {
            uuid: "ep-new".to_string(),
            guid: "guid-new".to_string(),
            title: "New Episode".to_string(),
            description: None,
            release_date: Some(Utc.with_ymd_and_hms(2024, 1, 2, 12, 0, 0).unwrap()),
            duration_secs: Some(3723.0),
            image_url: None,
            enclosure_url: "https://base/audio/ep-new.mp3".to_string(),
            enclosure_length: 9999,
            season: None,
            episode_number: None,
        },
    ];
    (feed, episodes)
}

#[test]
fn render_feed_xml_has_required_structure_and_order() {
    let (feed, episodes) = render_fixture();
    let xml = render_feed_xml("https://base", &feed, &episodes);
    assert!(xml.contains(r#"<rss version="2.0""#));
    assert!(xml.contains(r#"xmlns:itunes="http://www.itunes.com/dtds/podcast-1.0.dtd""#));
    assert!(xml.contains(r#"xmlns:content="http://purl.org/rss/1.0/modules/content/""#));
    assert!(xml.contains("<title>[bloopfeed] Example Show</title>"));
    assert!(xml.contains("https://base/feeds/feed-uuid/rss.xml"));
    assert!(xml.contains("<itunes:author>Host</itunes:author>"));
    assert!(xml.contains("https://base/audio/ep-new.mp3"));
    assert!(xml.contains("https://base/audio/ep-old.mp3"));
    assert!(xml.contains("length=\"9999\""));
    assert!(xml.contains("type=\"audio/mpeg\""));
    assert!(xml.contains("guid-new"));
    assert!(xml.contains("guid-old"));
    assert!(xml.contains("01:05"));
    assert!(xml.contains("1:02:03"));
    assert!(xml.contains("https://example.com/ep1.jpg"));
    assert!(xml.contains("<itunes:season>1</itunes:season>"));
    assert!(xml.contains("<itunes:episode>3</itunes:episode>"));
    assert!(xml.contains("Feb 2024"));
    assert!(xml.contains("Jan 2024"));
    assert!(xml.contains("+0000"));
    let new_pos = xml.find("New Episode").unwrap();
    let old_pos = xml.find("Old &lt;Episode&gt;").unwrap();
    assert!(new_pos < old_pos, "newest episode must come first");
    assert!(xml.contains("<content:encoded><![CDATA[<p>Hello &amp; welcome</p>]]></content:encoded>"));
    assert!(xml.contains("A &amp; B &lt;tag&gt;"));
}

#[test]
fn render_feed_xml_escapes_cdata_end_marker() {
    let (feed, mut episodes) = render_fixture();
    episodes[0].description = Some("x ]]> y".to_string());
    let xml = render_feed_xml("https://base", &feed, &episodes);
    assert!(xml.contains("]]]]><![CDATA[>"));
}

#[test]
fn render_feed_etag_is_stable_and_changes_with_content() {
    let (feed, episodes) = render_fixture();
    let xml = render_feed_xml("https://base", &feed, &episodes);
    let etag = render_feed_etag(&xml);
    assert_eq!(etag.len(), 64);
    assert!(etag.chars().all(|c| c.is_ascii_hexdigit()));
    assert_eq!(etag, render_feed_etag(&xml));
    let changed = render_feed_xml("https://other", &feed, &episodes);
    assert_ne!(etag, render_feed_etag(&changed));
}
