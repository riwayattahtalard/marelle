//! Dev-OS fork: adds sources known by their address only, those a copy made by
//! an older version still had to give to its server
//! (`own_server::adopt_sources`).

use hydra_db::{Db, keys};
use serde_json::{Value, json};

use super::{fetch, lock_new_sources, new_id, stored, text, url_of};
use crate::library_actions::now_iso;

/// Stores the addresses this computer doesn't have yet.
pub(crate) fn from_urls(db: &Db, urls: &[String]) -> hydra_db::Result<()> {
    let _adding = lock_new_sources();
    let wanted: Vec<Value> = urls.iter().map(|url| json!({ "url": url })).collect();
    for source in missing(&wanted, &stored(db)) {
        db.put_in(keys::DOWNLOAD_SOURCES, text(&source, "id"), &source)?;
    }
    Ok(())
}

/// The records to store for the `remote` sources that `local` does not have.
fn missing(remote: &[Value], local: &[Value]) -> Vec<Value> {
    let mut known: Vec<String> = local.iter().map(url_of).collect();
    let mut sources = Vec::new();
    for source in remote {
        let Some(url) = fetch::normalize_url(text(source, "url")) else {
            continue;
        };
        if known.contains(&url) {
            continue;
        }
        let name = Some(text(source, "name")).filter(|name| !name.is_empty());
        sources.push(json!({
            "id": new_id(),
            "name": name.unwrap_or(&url),
            "url": url,
            "status": "PENDING_MATCHING",
            "downloadCount": 0,
            "createdAt": now_iso(),
        }));
        known.push(url);
    }
    sources
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_new_sources_are_imported() {
        let local = [json!({ "url": "https://a.example/list.json?utm_source=x" })];
        let remote = [
            json!({ "id": "1", "name": "A", "url": "https://a.example/list.json" }),
            json!({ "id": "2", "name": "B", "url": "https://b.example/list.json" }),
            json!({ "id": "3", "name": "B again", "url": "https://b.example/list.json#top" }),
            json!({ "id": "4", "name": "", "url": "https://c.example/list.json" }),
            json!({ "id": "5", "name": "Not a URL", "url": "magnet:?xt=1" }),
        ];
        let sources = missing(&remote, &local);
        let names: Vec<&str> = sources.iter().map(|source| text(source, "name")).collect();
        assert_eq!(names, ["B", "https://c.example/list.json"]);
        assert!(sources.iter().all(super::super::is_pending));
        assert_ne!(text(&sources[0], "id"), text(&sources[1], "id"));
    }
}
