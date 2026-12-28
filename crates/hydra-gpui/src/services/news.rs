//! Dev-OS fork: what is new with a game (`/news/<shop>/<id>`), from its menu:
//! the announcements and patch notes of its Steam page, in the app's language
//! when they were translated, or the release notes of a port.

use std::collections::{HashMap, HashSet};
use std::sync::{Arc, LazyLock, Mutex, MutexGuard};
use std::time::{Duration, Instant};

use gpui::App;
use hydra_core::library::LibraryGame;
use serde_json::Value;

use crate::marelle::say;

const FRESH: Duration = Duration::from_secs(30 * 60);
const RETRY: Duration = Duration::from_secs(20);
const TIMEOUT: Duration = Duration::from_secs(20);
const COUNT: usize = 20;

#[derive(Clone, Debug, PartialEq)]
pub struct Item {
    pub id: String,
    pub title: String,
    pub at_ms: i64,
    pub text: String,
    pub link: String,
    /// Patch notes, a release; the rest are announcements.
    pub update: bool,
}

#[derive(Clone)]
pub enum State {
    Looking,
    Ready(Arc<Vec<Item>>),
    Failed,
}

static NEWS: LazyLock<Mutex<HashMap<String, (Instant, State)>>> = LazyLock::new(Mutex::default);
/// The news shown whole.
static OPEN: LazyLock<Mutex<HashSet<String>>> = LazyLock::new(Mutex::default);

fn news() -> MutexGuard<'static, HashMap<String, (Instant, State)>> {
    NEWS.lock().unwrap_or_else(|e| e.into_inner())
}

fn open() -> MutexGuard<'static, HashSet<String>> {
    OPEN.lock().unwrap_or_else(|e| e.into_inner())
}

pub fn label() -> &'static str {
    say("News", "Actualités")
}

/// Whether someone tells the news of this game.
pub fn has(game: &LibraryGame) -> bool {
    game.shop() == "steam" || hydra_recomp::is_catalog_object_id(game.object_id())
}

pub fn path(game: &LibraryGame) -> String {
    format!("/news/{}/{}", game.shop(), game.object_id())
}

pub fn is_open(item: &Item) -> bool {
    open().contains(&item.id)
}

/// The rest of an item, or its start only again.
pub fn turn(id: &str) {
    let mut open = open();
    if !open.remove(id) {
        open.insert(id.to_string());
    }
}

/// The game's news, asked for when they aren't known.
pub fn of(shop: &str, object_id: &str) -> State {
    let key = format!("{shop}:{object_id}");
    let mut news = news();
    if let Some((at, state)) = news.get(&key) {
        let stands = match state {
            State::Looking => TIMEOUT * 3,
            State::Ready(_) => FRESH,
            State::Failed => RETRY,
        };
        if at.elapsed() < stands {
            return state.clone();
        }
    }
    let known = match news.get(&key) {
        // kept in sight while they are asked again
        Some((_, state @ State::Ready(_))) => state.clone(),
        _ => State::Looking,
    };
    news.insert(key.clone(), (Instant::now(), known.clone()));
    drop(news);
    let (shop, object_id) = (shop.to_string(), object_id.to_string());
    let language = crate::app::i18n().language().to_string();
    crate::ui_thread::spawn(
        "game-news",
        move || fetch(&shop, &object_id, &language),
        move |found, cx: &mut App| {
            let mut news = self::news();
            match found {
                Ok(items) => {
                    news.insert(key, (Instant::now(), State::Ready(Arc::new(items))));
                }
                Err(error) => {
                    log::info!("[news] {key}: {error}");
                    let before = news.get(&key).map(|(_, state)| state.clone());
                    if !matches!(before, Some(State::Ready(_))) {
                        news.insert(key, (Instant::now(), State::Failed));
                    }
                }
            }
            drop(news);
            cx.refresh_windows();
        },
    );
    known
}

fn fetch(shop: &str, object_id: &str, language: &str) -> Result<Vec<Item>, String> {
    let client = crate::emulation_saves::http();
    if let Some(slug) = object_id.strip_prefix(hydra_recomp::OBJECT_ID_PREFIX) {
        let dir = hydra_recomp::default_cache_dir();
        let (catalog, _) = hydra_recomp::fetch::shared_or_disk(&dir).ok_or("no catalog")?;
        let item = catalog.find(slug).ok_or("not in the catalog")?;
        let notes = hydra_recomp::notes::fetch(client, item)?;
        return Ok(notes
            .into_iter()
            .enumerate()
            .map(|(i, note)| Item {
                id: format!("{object_id}-{i}-{}", note.at),
                title: note.name,
                at_ms: hydra_core::library::parse_iso_millis(&note.at).unwrap_or(0),
                text: from_markdown(&note.text),
                link: note.page,
                update: true,
            })
            .collect());
    }
    if shop != "steam" || object_id.parse::<u32>().is_err() {
        return Err("nobody tells its news".into());
    }
    let get = |url: String| {
        client
            .get(url)
            .timeout(TIMEOUT)
            .send()
            .and_then(|r| r.error_for_status())
            .and_then(|r| r.json::<Value>())
            .map_err(|e| e.to_string())
    };
    // the store's own list has the translations; Steam's documented one is
    // there for the day it changes
    let language = hydra_store::steam::steam_language(language);
    let events = get(format!(
        "https://store.steampowered.com/events/ajaxgetpartnereventspageable/?clan_accountid=0&appid={object_id}&offset=0&count={COUNT}&l={language}"
    ));
    match events {
        Ok(answer) if answer["events"].is_array() => Ok(from_events(object_id, &answer)),
        _ => get(format!(
            "https://api.steampowered.com/ISteamNews/GetNewsForApp/v2/?appid={object_id}&count={COUNT}&feeds=steam_community_announcements"
        ))
        .map(|answer| from_news(&answer)),
    }
}

/// Steam's kinds of events: a small update, a regular one, a major one.
const UPDATES: [i64; 3] = [12, 13, 14];

fn from_events(app: &str, answer: &Value) -> Vec<Item> {
    let list = answer["events"].as_array().map_or(&[][..], Vec::as_slice);
    list.iter()
        .filter_map(|event| {
            let id = event["gid"].as_str()?;
            let body = &event["announcement_body"];
            let title = body["headline"]
                .as_str()
                .or_else(|| event["event_name"].as_str())?;
            Some(Item {
                id: format!("{app}-{id}"),
                title: title.trim().to_string(),
                at_ms: body["posttime"].as_i64().unwrap_or(0) * 1000,
                text: from_bbcode(body["body"].as_str().unwrap_or_default()),
                link: format!("https://store.steampowered.com/news/app/{app}/view/{id}"),
                update: event["event_type"]
                    .as_i64()
                    .is_some_and(|kind| UPDATES.contains(&kind)),
            })
        })
        .collect()
}

fn from_news(answer: &Value) -> Vec<Item> {
    let list = answer["appnews"]["newsitems"]
        .as_array()
        .map_or(&[][..], Vec::as_slice);
    list.iter()
        .filter_map(|item| {
            let link = item["url"].as_str()?.to_string();
            Some(Item {
                id: format!("{}-{}", item["appid"], item["gid"].as_str()?),
                title: item["title"].as_str()?.trim().to_string(),
                at_ms: item["date"].as_i64().unwrap_or(0) * 1000,
                text: from_bbcode(item["contents"].as_str().unwrap_or_default()),
                update: item["tags"]
                    .as_array()
                    .is_some_and(|tags| tags.iter().any(|t| t == "patchnotes")),
                link,
            })
            .filter(|item| item.link.starts_with("https://"))
        })
        .collect()
}

/// One blank line at most between two paragraphs, none at the ends.
fn tidy(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut blank = 0;
    for line in text.lines() {
        let line = line.trim();
        if line.is_empty() || line == "•" {
            blank += 1;
            continue;
        }
        if !out.is_empty() {
            out.push_str(if blank > 0 { "\n\n" } else { "\n" });
        }
        blank = 0;
        out.push_str(line);
    }
    out
}

/// Steam's markup as plain text: pictures and players go, links keep their
/// words, a list has its dots.
fn from_bbcode(text: &str) -> String {
    const SILENT: [&str; 6] = [
        "img",
        "previewyoutube",
        "dynamiclink",
        "video",
        "carousel",
        "steamemoji",
    ];
    const BLOCKS: [&str; 14] = [
        "p", "h1", "h2", "h3", "h4", "h5", "h6", "list", "olist", "quote", "tr", "table", "hr",
        "code",
    ];
    let text = text.replace("\\[", "\u{1}").replace("\\]", "\u{2}");
    let mut out = String::with_capacity(text.len());
    let mut rest = text.as_str();
    // the silent tag we are in
    let mut silent: Option<&str> = None;
    while let Some(start) = rest.find('[') {
        if silent.is_none() {
            out.push_str(&rest[..start]);
        }
        let after = &rest[start + 1..];
        let Some(end) = after.find(']') else {
            rest = &rest[start..];
            break;
        };
        let tag = &after[..end];
        let closing = tag.starts_with('/');
        let name = tag
            .trim_start_matches('/')
            .split([' ', '='])
            .next()
            .unwrap_or_default()
            .to_ascii_lowercase();
        let known = name == "*"
            || (!name.is_empty()
                && name.len() <= 16
                && name.bytes().all(|b| b.is_ascii_alphanumeric()));
        if let Some(quiet) = SILENT.iter().find(|s| **s == name) {
            silent = (!closing).then_some(*quiet);
        } else if silent.is_none() {
            if name == "*" && !closing {
                out.push_str("\n• ");
            } else if BLOCKS.contains(&name.as_str()) {
                // a list's dot stays on the line of its paragraph
                if !out.ends_with("• ") {
                    out.push('\n');
                }
            } else if !known {
                // brackets of the text itself
                out.push('[');
                out.push_str(tag);
                out.push(']');
            }
        }
        rest = &after[end + 1..];
    }
    if silent.is_none() {
        out.push_str(rest);
    }
    let out = strip_tags(&out).replace('\u{1}', "[").replace('\u{2}', "]");
    tidy(&out)
}

/// HTML's tags and its usual entities.
fn strip_tags(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(start) = rest.find('<') {
        out.push_str(&rest[..start]);
        let after = &rest[start + 1..];
        let tag = after.starts_with(|c: char| c.is_ascii_alphabetic() || c == '/' || c == '!');
        match (tag, after.find('>')) {
            (true, Some(end)) => {
                let name = after[..end].trim_start_matches('/').to_ascii_lowercase();
                if ["br", "p", "li", "div", "h1", "h2", "h3"]
                    .iter()
                    .any(|t| name.split([' ', '/']).next() == Some(t))
                {
                    out.push('\n');
                }
                rest = &after[end + 1..];
            }
            _ => {
                out.push('<');
                rest = after;
            }
        }
    }
    out.push_str(rest);
    out.replace("&nbsp;", " ")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&amp;", "&")
}

/// Release notes as plain text.
fn from_markdown(text: &str) -> String {
    let text = text.replace("\r\n", "\n").replace("```", "");
    let lines: Vec<String> = text
        .lines()
        .map(|line| {
            let line = line.trim();
            let line = line.trim_start_matches('#').trim_start_matches("> ").trim();
            let line = match line
                .strip_prefix("- ")
                .or_else(|| line.strip_prefix("* "))
                .or_else(|| line.strip_prefix("+ "))
            {
                Some(item) => format!("• {}", item.trim_start_matches("[ ] ")),
                None if !line.is_empty() && line.chars().all(|c| matches!(c, '-' | '*' | '_')) => {
                    String::new()
                }
                None => line.to_string(),
            };
            without_links(&line).replace("**", "").replace('`', "")
        })
        .collect();
    tidy(&strip_tags(&lines.join("\n")))
}

/// `[words](address)` as its words, a picture as nothing.
fn without_links(line: &str) -> String {
    let mut out = String::with_capacity(line.len());
    let mut rest = line;
    while let Some(start) = rest.find('[') {
        let picture = rest[..start].ends_with('!');
        let before = &rest[..start - usize::from(picture)];
        let after = &rest[start + 1..];
        let link = after.find("](").and_then(|end| {
            let address = &after[end + 2..];
            // a picture in a link: the words hold brackets
            (!after[..end].contains('['))
                .then(|| address.find(')'))
                .flatten()
                .map(|close| (&after[..end], &address[close + 1..]))
        });
        match link {
            Some((words, next)) => {
                out.push_str(before);
                if !picture {
                    out.push_str(words);
                }
                rest = next;
            }
            None => {
                out.push_str(&rest[..=start]);
                rest = after;
            }
        }
    }
    out.push_str(rest);
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn steam_markup_becomes_text() {
        let text = from_bbcode(
            "[h2][b]Patch 1.2[/b][/h2][p]See [url=https://x.y]the page[/url] \\[soon\\][/p]\
             [img]{STEAM}/a.png[/img][p][/p][list][*][p]Faster[/p][/*][*]Fixed [i]a crash[/i][/*][/list]\
             [previewyoutube=\"abc;full\"][/previewyoutube]Bye [1/2] &amp; thanks",
        );
        assert_eq!(
            text,
            "Patch 1.2\n\nSee the page [soon]\n\n• Faster\n\n• Fixed a crash\nBye [1/2] & thanks"
        );
    }

    #[test]
    fn release_notes_become_text() {
        let text = from_markdown(
            "## What's new\r\n\r\n- **Fast** [mode](https://x.y) by @a\r\n* `fix` <b>it</b>\r\n![logo](https://x/y.png)\r\n---\r\n1 < 2",
        );
        assert_eq!(text, "What's new\n\n• Fast mode by @a\n• fix it\n\n1 < 2");
    }

    #[test]
    fn the_store_tells_updates_from_the_rest() {
        let event = |id: &str, kind: i64| {
            json!({
                "gid": id, "event_name": "name", "event_type": kind,
                "announcement_body": { "headline": " Titre ", "body": "[p]a[/p]", "posttime": 100 }
            })
        };
        let items = from_events("12", &json!({ "events": [event("1", 12), event("2", 28)] }));
        assert_eq!(items.len(), 2);
        assert_eq!(items[0].title, "Titre");
        assert_eq!(items[0].at_ms, 100_000);
        assert_eq!(
            items[0].link,
            "https://store.steampowered.com/news/app/12/view/1"
        );
        assert!(items[0].update && !items[1].update);
    }

    #[test]
    fn the_documented_list_is_read_too() {
        let answer = json!({ "appnews": { "newsitems": [
            { "gid": "7", "appid": 12, "title": "A", "url": "https://s/7", "contents": "x",
              "date": 5, "tags": ["patchnotes"] },
            { "gid": "8", "appid": 12, "title": "B", "url": "http://s/8", "contents": "x", "date": 5 }
        ] } });
        let items = from_news(&answer);
        assert_eq!(items.len(), 1);
        assert!(items[0].update);
        assert_eq!(items[0].id, "12-7");
    }
}
