//! What the authors of a port wrote with each of its releases.

use serde::Deserialize;

use crate::hosts::{Host, encode};
use crate::model::CatalogItem;

/// Releases read at once.
const COUNT: usize = 15;

#[derive(Debug, Clone, PartialEq)]
pub struct ReleaseNotes {
    pub name: String,
    pub at: String,
    /// Markdown
    pub text: String,
    pub page: String,
}

/// GitHub and Forgejo write `body` and `published_at`, GitLab `description`
/// and `released_at`.
#[derive(Debug, Deserialize)]
struct Written {
    tag_name: String,
    #[serde(default)]
    name: Option<String>,
    #[serde(default, alias = "description")]
    body: Option<String>,
    #[serde(default, alias = "released_at")]
    published_at: Option<String>,
    #[serde(default)]
    html_url: Option<String>,
    #[serde(default)]
    draft: bool,
}

fn read(host: &Host, list: Vec<Written>) -> Vec<ReleaseNotes> {
    list.into_iter()
        .filter(|release| !release.draft)
        .filter_map(|release| {
            let name = release
                .name
                .map(|name| name.trim().to_string())
                .filter(|name| !name.is_empty())
                .unwrap_or_else(|| release.tag_name.clone());
            let page = release
                .html_url
                .filter(|url| url.starts_with("https://"))
                .unwrap_or_else(|| host.page());
            Some(ReleaseNotes {
                name,
                at: release.published_at?,
                text: release.body.unwrap_or_default(),
                page,
            })
        })
        .collect()
}

/// The last releases of a port, the newest first. Blocking.
pub fn fetch(
    client: &reqwest::blocking::Client,
    item: &CatalogItem,
) -> Result<Vec<ReleaseNotes>, String> {
    let host = item.project().ok_or("unsupported host")?;
    let url = match &host {
        Host::GitHub(path) => {
            format!("https://api.github.com/repos/{path}/releases?per_page={COUNT}")
        }
        Host::Forgejo(server, path) => {
            format!("https://{server}/api/v1/repos/{path}/releases?limit={COUNT}")
        }
        Host::GitLab(path) => format!(
            "https://gitlab.com/api/v4/projects/{}/releases?per_page={COUNT}",
            encode(path)
        ),
    };
    let list: Vec<Written> = client
        .get(url)
        .header("Accept", "application/json")
        .send()
        .and_then(|r| r.error_for_status())
        .and_then(|r| r.json())
        .map_err(|e| e.to_string())?;
    Ok(read(&host, list))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_host_tells_its_releases() {
        let github = Host::GitHub("a/b".into());
        let list: Vec<Written> = serde_json::from_str(
            r#"[{"tag_name":"v2","name":"","body":"* fast","published_at":"2026-12-01T10:00:00Z",
                 "html_url":"https://github.com/a/b/releases/tag/v2","draft":false},
                {"tag_name":"v3","body":null,"published_at":null,"draft":true}]"#,
        )
        .unwrap();
        let notes = read(&github, list);
        assert_eq!(notes.len(), 1);
        assert_eq!(notes[0].name, "v2");
        assert_eq!(notes[0].page, "https://github.com/a/b/releases/tag/v2");

        let gitlab = Host::GitLab("a/b".into());
        let list: Vec<Written> = serde_json::from_str(
            r#"[{"tag_name":"1.0","name":"First","description":"hello","released_at":"2026-11-01T10:00:00Z"}]"#,
        )
        .unwrap();
        let notes = read(&gitlab, list);
        assert_eq!(notes[0].text, "hello");
        assert_eq!(notes[0].page, "https://gitlab.com/a/b");
    }
}
