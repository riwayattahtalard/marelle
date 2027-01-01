//! Dev-OS fork: a game the phone asks this PC to download. The phone names
//! the game and one of the versions this PC told it about. The link, the
//! downloader, the title and the folder are this PC's own, as in the download
//! dialog.

use std::path::Path;

use hydra_core::download_sources;
use hydra_core::remote_control::{Game, Version, version_id};
use hydra_core::repacks::{self, Downloader, OptionsContext};
use hydra_downloads::manager::StartPayload;
use serde_json::Value;

use crate::app;
use crate::game::download_flow::{can_write, download_directory, existing_ancestor};

/// More than a phone shows; the newest ones are kept.
const MOST: usize = 60;

/// What is only known on the UI thread.
pub struct Means {
    pub context: OptionsContext,
    pub enabled: Vec<Downloader>,
    pub multipart: bool,
}

/// A version this PC can download, and how.
struct Choice {
    id: String,
    option: Value,
    downloader: Downloader,
    uri: String,
}

fn text<'a>(value: &'a Value, key: &str) -> &'a str {
    value.get(key).and_then(Value::as_str).unwrap_or_default()
}

/// Those with a way to get them here, the newest first.
fn choices(found: Vec<Value>, means: &Means) -> Vec<Choice> {
    repacks::filter_downloadable(found, means.multipart, &means.enabled)
        .into_iter()
        .filter_map(|option| {
            let map = option.as_object()?;
            let ready: Vec<Downloader> =
                repacks::download_options(map, &means.context, &means.enabled)
                    .iter()
                    .filter(|way| way.available && !way.not_configured)
                    .map(|way| way.downloader)
                    .collect();
            let downloader = repacks::default_downloader(&ready)?;
            let uri = repacks::uri_for(map, downloader)?;
            Some(Choice {
                id: version_id(&option),
                option,
                downloader,
                uri,
            })
        })
        .collect()
}

/// A size that isn't told is no reason to refuse, as in the dialog.
fn fits(option: &Value, free: Option<u64>) -> bool {
    let needed = repacks::parse_bytes(text(option, "fileSize")).map(repacks::required_free_space);
    match (free, needed) {
        (Some(free), Some(needed)) => free >= needed,
        _ => true,
    }
}

/// Classics go beside the games of their console.
fn folder(game: &Game, option: &Value) -> String {
    let platform = (game.shop == "launchbox")
        .then(|| option.get("platform").and_then(Value::as_str))
        .flatten();
    download_directory(&app::db(), &app::preferences(), platform)
}

fn free(folder: &str) -> Option<u64> {
    existing_ancestor(Path::new(folder)).and_then(|there| fs2::available_space(there).ok())
}

/// What this PC's sources have of a game. On a worker: reads the disk.
pub fn versions(game: &Game, means: &Means) -> Vec<Version> {
    let found = download_sources::downloads(&app::db(), &game.shop, &game.object_id);
    let words = |text: &str| text.split_whitespace().collect::<Vec<_>>().join(" ");
    choices(found, means)
        .into_iter()
        .take(MOST)
        .map(|choice| Version {
            title: words(text(&choice.option, "title")),
            source: words(text(&choice.option, "downloadSourceName")),
            size: words(text(&choice.option, "fileSize")),
            date: text(&choice.option, "uploadDate").to_string(),
            way: choice.downloader.name().to_string(),
            fits: fits(&choice.option, free(&folder(game, &choice.option))),
            id: choice.id,
        })
        .collect()
}

/// The download the player would start from the dialog, left as it opens.
/// The word says why not. On a worker.
pub fn prepare(
    game: &Game,
    version: &str,
    title: Option<String>,
    means: &Means,
) -> Result<StartPayload, &'static str> {
    let found = download_sources::downloads(&app::db(), &game.shop, &game.object_id);
    let choice = choices(found, means)
        .into_iter()
        .find(|choice| choice.id == version)
        .ok_or("no-version")?;
    let path = folder(game, &choice.option);
    if !fits(&choice.option, free(&path)) {
        return Err("no-room");
    }
    if !can_write(Path::new(&path)) {
        return Err("no-folder");
    }
    let title = title.or_else(|| name(game)).ok_or("no-name")?;
    let prefs = app::preferences();
    let flag = |key: &str| prefs.get(key).and_then(Value::as_bool).unwrap_or(true);
    Ok(payload(
        game,
        choice,
        title,
        path,
        flag("extractFilesByDefault"),
        flag("deleteArchiveFilesAfterExtractionByDefault"),
    ))
}

fn payload(
    game: &Game,
    choice: Choice,
    title: String,
    path: String,
    extract: bool,
    delete_archives: bool,
) -> StartPayload {
    let parts = choice
        .option
        .get("uriGroups")
        .and_then(Value::as_array)
        .and_then(|groups| {
            groups
                .iter()
                .filter_map(Value::as_array)
                .find(|group| group.first().and_then(Value::as_str) == Some(choice.uri.as_str()))
        })
        .map(|group| {
            group
                .iter()
                .filter_map(|part| part.as_str().map(str::to_string))
                .collect()
        });
    StartPayload {
        object_id: game.object_id.clone(),
        title,
        shop: game.shop.clone(),
        download_path: path,
        downloader: choice.downloader,
        uri: choice.uri,
        parts,
        automatically_extract: extract,
        automatically_delete_archive_files: delete_archives,
        file_size: choice
            .option
            .get("fileSize")
            .and_then(Value::as_str)
            .map(str::to_string),
        file_indices: None,
        selected_files_size: None,
    }
}

/// The name the server's catalogue gives it, never one the phone sent.
fn name(game: &Game) -> Option<String> {
    let assets = app::api()
        .get(
            &format!("/games/{}/{}/assets", game.shop, game.object_id),
            &[],
            hydra_core::api::Options::public(),
        )
        .ok()?;
    let title = text(&assets, "title").trim();
    (!title.is_empty()).then(|| title.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn means() -> Means {
        Means {
            context: OptionsContext {
                real_debrid_token: false,
                premiumize_token: false,
                all_debrid_token: false,
                torbox_token: false,
                subscription: false,
            },
            enabled: Downloader::ALL.to_vec(),
            multipart: true,
        }
    }

    fn option(title: &str, uri: &str) -> Value {
        json!({ "id": format!("s:2026:{title}"), "title": title, "fileSize": "2 GB", "uris": [uri], "unavailableUris": [], "uploadDate": "2026-01-01" })
    }

    #[test]
    fn a_version_keeps_its_id_and_the_link_stays_here() {
        let torrent = "magnet:?xt=urn:btih:0123456789012345678901234567890123456789";
        let found = vec![option("One", torrent), option("Two", "ftp://nowhere/x")];
        let first = choices(found.clone(), &means());
        assert_eq!(first.len(), 1, "no way to get the second one");
        assert_eq!(first[0].id, choices(found, &means())[0].id);
        assert!(first[0].id.len() == 24 && first[0].id.bytes().all(|b| b.is_ascii_hexdigit()));
        assert_ne!(first[0].id, version_id(&option("Three", torrent)));

        let game = Game {
            shop: "steam".into(),
            object_id: "400".into(),
        };
        let choice = first.into_iter().next().unwrap();
        let start = payload(
            &game,
            choice,
            "Portal".into(),
            "D:\\Jeux".into(),
            true,
            false,
        );
        assert_eq!(start.uri, torrent);
        assert_eq!(start.downloader, Downloader::Torrent);
        assert_eq!(
            (start.title.as_str(), start.file_size.as_deref()),
            ("Portal", Some("2 GB"))
        );
        assert!(start.automatically_extract && !start.automatically_delete_archive_files);
    }

    #[test]
    fn room_is_counted_as_the_dialog_does() {
        let game = option("One", "x");
        let giga = 1024 * 1024 * 1024;
        assert!(!fits(&game, Some(2 * giga)));
        assert!(fits(&game, Some(3 * giga)));
        assert!(fits(&game, None) && fits(&json!({}), Some(1)));
    }
}
