use chrono::{DateTime, Utc};
use quick_xml::events::{BytesCData, BytesDecl, BytesEnd, BytesStart, BytesText, Event};
use quick_xml::{Reader, Writer};
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::io::Cursor;
use thiserror::Error;

use crate::feed::EpisodeInput;

#[derive(Debug, Error)]
#[error("could not parse feed: {0}")]
pub struct FeedParseError(String);

#[derive(Debug, Clone, PartialEq)]
pub struct ParsedFeed {
    pub title: String,
    pub description: Option<String>,
    pub author: Option<String>,
    pub image_url: Option<String>,
    pub language: Option<String>,
    pub episodes: Vec<EpisodeInput>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct RenderFeed {
    pub uuid: String,
    pub title: String,
    pub description: Option<String>,
    pub author: Option<String>,
    pub image_url: Option<String>,
    pub language: Option<String>,
    pub last_changed_at: DateTime<Utc>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct RenderEpisode {
    pub uuid: String,
    pub guid: String,
    pub title: String,
    pub description: Option<String>,
    pub release_date: Option<DateTime<Utc>>,
    pub duration_secs: Option<f64>,
    pub image_url: Option<String>,
    pub enclosure_url: String,
    pub enclosure_length: u64,
    pub season: Option<u32>,
    pub episode_number: Option<u32>,
}

pub fn parse_feed(bytes: &[u8]) -> Result<ParsedFeed, FeedParseError> {
    let feed = feed_rs::parser::parse(Cursor::new(bytes))
        .map_err(|e| FeedParseError(e.to_string()))?;

    let title = feed
        .title
        .map(|t| t.content.trim().to_string())
        .filter(|t| !t.is_empty())
        .unwrap_or_else(|| "Untitled Podcast".to_string());
    let description = feed
        .description
        .map(|t| t.content)
        .filter(|t| !t.trim().is_empty());
    let author = feed
        .authors
        .first()
        .map(|p| p.name.trim().to_string())
        .filter(|p| !p.is_empty());
    let image_url = feed.logo.map(|img| img.uri);
    let language = feed.language;

    let mut episodes = Vec::new();
    let numbering = parse_itunes_numbering(bytes);
    for entry in feed.entries {
        let download_url = entry
            .links
            .iter()
            .find(|l| {
                l.rel.as_deref() == Some("enclosure")
                    || l.media_type
                        .as_deref()
                        .is_some_and(|m| m.starts_with("audio/"))
            })
            .map(|l| l.href.clone())
            .or_else(|| {
                entry
                    .media
                    .iter()
                    .flat_map(|m| m.content.iter())
                    .find(|c| {
                        c.content_type
                            .as_ref()
                            .is_some_and(|t| t.as_str().starts_with("audio/"))
                            && c.url.is_some()
                    })
                    .and_then(|c| c.url.as_ref().map(|u| u.to_string()))
            });
        let Some(download_url) = download_url else {
            continue;
        };

        let guid = {
            let id = entry.id.trim();
            if id.is_empty() {
                download_url.clone()
            } else {
                id.to_string()
            }
        };
        let title = entry
            .title
            .map(|t| t.content.trim().to_string())
            .filter(|t| !t.is_empty())
            .unwrap_or_else(|| "Untitled Episode".to_string());
        let description = entry
            .summary
            .map(|t| t.content)
            .or_else(|| entry.content.and_then(|c| c.body))
            .filter(|d| !d.trim().is_empty());
        let release_date = entry.published.or(entry.updated);
        let duration_secs = entry
            .media
            .iter()
            .find_map(|m| m.duration)
            .map(|d| d.as_secs_f64());
        let image_url = entry
            .media
            .iter()
            .flat_map(|m| m.thumbnails.iter())
            .map(|t| t.image.uri.clone())
            .next()
            .or_else(|| image_url.clone());

        let (season, episode_number) = numbering
            .get(&guid)
            .copied()
            .unwrap_or((None, None));

        episodes.push(EpisodeInput {
            guid,
            download_url,
            title,
            description,
            release_date,
            duration_secs,
            image_url,
            season,
            episode_number,
        });
    }

    Ok(ParsedFeed {
        title,
        description,
        author,
        image_url,
        language,
        episodes,
    })
}

/// feed-rs drops the iTunes numbering tags, so read them in a second pass.
/// Maps episode guid to (season, episode).
fn parse_itunes_numbering(bytes: &[u8]) -> HashMap<String, (Option<u32>, Option<u32>)> {
    let mut reader = Reader::from_reader(bytes);
    let mut buf = Vec::new();
    let mut numbering = HashMap::new();
    let mut in_item = false;
    let mut guid: Option<String> = None;
    let mut enclosure_url: Option<String> = None;
    let mut season: Option<u32> = None;
    let mut episode: Option<u32> = None;
    let mut field: Option<&'static str> = None;

    loop {
        match reader.read_event_into(&mut buf) {
            Ok(Event::Start(e)) => match e.name().as_ref() {
                b"item" => {
                    in_item = true;
                    guid = None;
                    enclosure_url = None;
                    season = None;
                    episode = None;
                }
                b"guid" if in_item => field = Some("guid"),
                b"enclosure" if in_item => {
                    enclosure_url = e
                        .try_get_attribute("url")
                        .ok()
                        .flatten()
                        .and_then(|a| String::from_utf8(a.value.to_vec()).ok());
                }
                b"itunes:season" if in_item => field = Some("season"),
                b"itunes:episode" if in_item => field = Some("episode"),
                _ => {}
            },
            Ok(Event::Text(t)) => {
                let Some(name) = field else { continue };
                let Ok(text) = t.unescape() else { continue };
                let text = text.trim().to_string();
                match name {
                    "guid" => guid = Some(text),
                    "season" => season = text.parse().ok(),
                    "episode" => episode = text.parse().ok(),
                    _ => {}
                }
            }
            Ok(Event::End(e)) if e.name().as_ref() == b"guid"
                || e.name().as_ref() == b"itunes:season"
                || e.name().as_ref() == b"itunes:episode" => field = None,
            Ok(Event::End(e)) if e.name().as_ref() == b"item" => {
                in_item = false;
                let key = guid
                    .take()
                    .filter(|g| !g.is_empty())
                    .or(enclosure_url.take());
                if let Some(key) = key {
                    if season.is_some() || episode.is_some() {
                        numbering.insert(key, (season, episode));
                    }
                }
            }
            Ok(Event::Eof) | Err(_) => break,
            _ => {}
        }
        buf.clear();
    }

    numbering
}

pub fn format_itunes_duration(seconds: u64) -> String {
    let hours = seconds / 3600;
    let minutes = (seconds % 3600) / 60;
    let secs = seconds % 60;
    if hours > 0 {
        format!("{hours}:{minutes:02}:{secs:02}")
    } else {
        format!("{minutes:02}:{secs:02}")
    }
}

pub fn render_feed_xml(base_url: &str, feed: &RenderFeed, episodes: &[RenderEpisode]) -> String {
    let base = base_url.trim_end_matches('/');
    let feed_url = format!("{base}/feeds/{}/rss.xml", feed.uuid);
    let mut writer = Writer::new(Vec::new());

    let decl = BytesDecl::new("1.0", Some("UTF-8"), None);
    write_event(&mut writer, Event::Decl(decl));

    let mut rss = BytesStart::new("rss");
    rss.push_attribute(("version", "2.0"));
    rss.push_attribute(("xmlns:itunes", "http://www.itunes.com/dtds/podcast-1.0.dtd"));
    rss.push_attribute(("xmlns:content", "http://purl.org/rss/1.0/modules/content/"));
    write_event(&mut writer, Event::Start(rss));
    write_start(&mut writer, "channel");

    let title = format!("[bloopfeed] {}", feed.title);
    write_element(&mut writer, "title", &title);
    write_element(&mut writer, "link", &feed_url);
    if let Some(desc) = &feed.description {
        write_element(&mut writer, "description", desc);
    }
    if let Some(lang) = &feed.language {
        write_element(&mut writer, "language", lang);
    }
    if let Some(author) = &feed.author {
        write_element(&mut writer, "itunes:author", author);
    }
    write_element(
        &mut writer,
        "lastBuildDate",
        &feed.last_changed_at.to_rfc2822(),
    );
    if let Some(image) = &feed.image_url {
        write_start(&mut writer, "image");
        write_element(&mut writer, "url", image);
        write_element(&mut writer, "title", &title);
        write_element(&mut writer, "link", &feed_url);
        write_end(&mut writer, "image");
        write_empty_with_href(&mut writer, "itunes:image", image);
    }

    let mut sorted: Vec<&RenderEpisode> = episodes.iter().collect();
    sorted.sort_by_key(|episode| std::cmp::Reverse(episode.release_date));

    for episode in sorted {
        write_start(&mut writer, "item");
        write_element(&mut writer, "title", &episode.title);
        write_element(&mut writer, "link", &feed_url);
        let mut guid = BytesStart::new("guid");
        guid.push_attribute(("isPermaLink", "false"));
        write_event(&mut writer, Event::Start(guid));
        write_text(&mut writer, &episode.guid);
        write_end(&mut writer, "guid");

        if let Some(desc) = &episode.description {
            write_element(&mut writer, "description", desc);
            write_start(&mut writer, "content:encoded");
            let safe = desc.replace("]]>", "]]]]><![CDATA[>");
            write_event(&mut writer, Event::CData(BytesCData::new(safe)));
            write_end(&mut writer, "content:encoded");
        }

        let mut enclosure = BytesStart::new("enclosure");
        enclosure.push_attribute(("url", episode.enclosure_url.as_str()));
        let length = episode.enclosure_length.to_string();
        enclosure.push_attribute(("length", length.as_str()));
        enclosure.push_attribute(("type", "audio/mpeg"));
        write_event(&mut writer, Event::Empty(enclosure));

        if let Some(date) = episode.release_date {
            write_element(&mut writer, "pubDate", &date.to_rfc2822());
        }
        if let Some(duration) = episode.duration_secs {
            let secs = duration.max(0.0).round() as u64;
            write_element(&mut writer, "itunes:duration", &format_itunes_duration(secs));
        }
        if let Some(season) = episode.season {
            write_element(&mut writer, "itunes:season", &season.to_string());
        }
        if let Some(number) = episode.episode_number {
            write_element(&mut writer, "itunes:episode", &number.to_string());
        }
        if let Some(image) = &episode.image_url {
            write_empty_with_href(&mut writer, "itunes:image", image);
        }
        write_end(&mut writer, "item");
    }

    write_end(&mut writer, "channel");
    write_end(&mut writer, "rss");
    String::from_utf8(writer.into_inner()).unwrap_or_default()
}

pub fn render_feed_etag(xml: &str) -> String {
    let digest = Sha256::digest(xml.as_bytes());
    hex::encode(digest)
}

fn write_event(writer: &mut Writer<Vec<u8>>, event: Event<'_>) {
    writer
        .write_event(event)
        .expect("writing XML to a Vec cannot fail");
}

fn write_start(writer: &mut Writer<Vec<u8>>, name: &str) {
    write_event(writer, Event::Start(BytesStart::new(name)));
}

fn write_end(writer: &mut Writer<Vec<u8>>, name: &str) {
    write_event(writer, Event::End(BytesEnd::new(name)));
}

fn write_text(writer: &mut Writer<Vec<u8>>, text: &str) {
    write_event(writer, Event::Text(BytesText::new(text)));
}

fn write_element(writer: &mut Writer<Vec<u8>>, name: &str, text: &str) {
    write_start(writer, name);
    write_text(writer, text);
    write_end(writer, name);
}

fn write_empty_with_href(writer: &mut Writer<Vec<u8>>, name: &str, href: &str) {
    let mut start = BytesStart::new(name);
    start.push_attribute(("href", href));
    write_event(writer, Event::Empty(start));
}
