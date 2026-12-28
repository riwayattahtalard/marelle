//! Dev-OS fork: Marelle's updates come from its own GitHub releases. Each
//! release carries the zip and `marelle-windows.yml`, which
//! tools/package/update-info.ps1 writes. Not `latest.yml`: the old
//! Electron app reads that one from the same releases, and must not take
//! this zip for its own update.

/// Where the newest release's files are. A prerelease is never "latest".
#[cfg(windows)]
pub const FEED: &str = "https://github.com/riwayattahtalard/marelle/releases/latest/download";
/// Only Windows has packages.
#[cfg(not(windows))]
pub const FEED: &str = "";

pub const CHANNEL_FILE: &str = "marelle-windows.yml";

/// Every `marelle-windows.yml` of that feed is signed with the other half of
/// this key (tools/package/sign-update.mjs), which only the author has.
pub const PUBLIC_KEY: &str = "SzV6B3k+GKJquFdqP3tTkeBOY1Zmb8kOalqxVv5mWmY=";

/// The key to check `feed` with: `configured` first, ours for our releases.
pub fn key(configured: Option<String>, feed: Option<&str>) -> Option<String> {
    configured.or_else(|| (feed == Some(FEED)).then(|| PUBLIC_KEY.to_string()))
}

/// The feed to use: `configured` (the environment or `.env`) first; `off`
/// turns the updates off.
pub fn feed(configured: Option<String>) -> Option<String> {
    match configured.as_deref() {
        Some("off") => None,
        Some(_) => configured,
        None => (!FEED.is_empty()).then(|| FEED.to_string()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Config, Target, manifest};

    #[test]
    fn the_feed_can_be_replaced_or_turned_off() {
        assert_eq!(feed(Some("off".into())), None);
        assert_eq!(feed(Some("http://a".into())).as_deref(), Some("http://a"));
        assert_eq!(feed(None).as_deref(), (!FEED.is_empty()).then_some(FEED));
    }

    #[cfg(windows)]
    #[test]
    fn our_releases_are_checked_with_our_key() {
        assert_eq!(key(None, Some(FEED)).as_deref(), Some(PUBLIC_KEY));
        assert_eq!(key(Some("a".into()), Some(FEED)).as_deref(), Some("a"));
        assert_eq!(key(None, Some("http://a")), None);
        assert_eq!(key(None, None), None);
        let ours = crate::verify::public_key(PUBLIC_KEY).unwrap().unwrap();
        assert!(crate::verify::check_signature(b"version: 9", "AAAA", &ours).is_err());
        // made once by sign-update.mjs
        let signed = include_bytes!("../tests/signed.yml");
        let signature = include_str!("../tests/signed.yml.sig");
        crate::verify::check_signature(signed, signature, &ours).unwrap();
        assert!(crate::verify::check_signature(b"other", signature, &ours).is_err());
    }

    #[cfg(windows)]
    #[test]
    fn a_release_is_found_from_its_info_file() {
        let config = Config {
            feed_url: feed(None),
            ..Default::default()
        };
        assert_eq!(
            config.releases_page().as_deref(),
            Some("https://github.com/riwayattahtalard/marelle/releases/latest")
        );
        let info = manifest::parse(
            "version: 5.0.6-devos\nfiles:\n  - url: https://github.com/riwayattahtalard/marelle/releases/download/neo-v5.0.6-devos/Hydra-Neo-5.0.6-devos-abc-windows-x64.zip\n    sha512: eA==\n    size: 1\n",
        )
        .unwrap();
        assert!(manifest::is_newer(&info.version, "5.0.5-devos"));
        assert!(!manifest::is_newer(&info.version, "5.0.6-devos"));
        let target = Target::Folder {
            dir: "C:/x".into(),
            exe_name: "Hydra Neo.exe".into(),
        };
        let files = info.file_list();
        let file = manifest::pick(&files, target.extensions(), false).unwrap();
        // the tag's own address: a newer release meanwhile can't mix files
        assert!(manifest::resolve(FEED, &file.url).contains("/download/neo-v5.0.6-devos/"));
    }
}
