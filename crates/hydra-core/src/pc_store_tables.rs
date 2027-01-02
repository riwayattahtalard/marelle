//! Dev-OS fork: the games itch.io and Amazon Games installed here. Both keep
//! their list in a small database of their own (SQLite), which is only read:
//! no account, no server. The other stores are in `pc_stores`.

use std::path::{Path, PathBuf};

use serde_json::Value;

use crate::library_stores::Store;
use crate::pc_stores::{Found, programs_in, within};
#[cfg(windows)]
use crate::windows_sqlite::rows;

/// Neither store's list is read elsewhere.
#[cfg(not(windows))]
fn rows(_: &Path, _: &str) -> Vec<Vec<String>> {
    Vec::new()
}

/// The games of the itch app's `butler.db`. They start by themselves, the
/// app isn't needed.
pub fn itch(file: &Path) -> Vec<Found> {
    let games = rows(
        file,
        "SELECT g.id, g.title, c.verdict, c.install_folder_name, c.custom_install_folder, l.path \
         FROM caves c JOIN games g ON g.id = c.game_id \
         LEFT JOIN install_locations l ON l.id = c.install_location_id",
    );
    games
        .into_iter()
        .filter_map(|row| {
            let [id, title, verdict, name, custom, place] = <[String; 6]>::try_from(row).ok()?;
            let verdict: Value = serde_json::from_str(&verdict).unwrap_or_default();
            let folder = if !custom.is_empty() {
                PathBuf::from(custom)
            } else if !place.is_empty() && !name.is_empty() {
                Path::new(&place).join(name)
            } else {
                PathBuf::from(verdict["basePath"].as_str()?)
            };
            itch_game(id.parse().ok()?, title.trim(), &verdict, folder)
        })
        .collect()
}

fn itch_game(id: i64, title: &str, verdict: &Value, folder: PathBuf) -> Option<Found> {
    if title.is_empty() || !folder.is_dir() {
        return None;
    }
    // what the app itself would start, a program of Windows
    let mut programs: Vec<PathBuf> = verdict["candidates"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|one| one["flavor"] == "windows")
        .filter_map(|one| within(&folder, one["path"].as_str()?))
        .filter(|path| path.is_file())
        .collect();
    if programs.is_empty() {
        programs = programs_in(&folder);
    }
    (!programs.is_empty()).then(|| Found {
        store: Store::Itch,
        id: id.to_string(),
        title: title.to_string(),
        folder,
        programs,
        launch: None,
        page: Some(format!("itch://games/{id}")),
    })
}

/// The games of Amazon Games' `GameInstallInfo.sqlite` (Prime Gaming's too).
pub fn amazon(file: &Path) -> Vec<Found> {
    let games = rows(
        file,
        "SELECT Id, ProductTitle, InstallDirectory FROM DbSet WHERE Installed = 1",
    );
    games
        .into_iter()
        .filter_map(|row| {
            let [id, title, folder] = <[String; 3]>::try_from(row).ok()?;
            amazon_game(id, title.trim(), PathBuf::from(folder))
        })
        .collect()
}

fn amazon_game(id: String, title: &str, folder: PathBuf) -> Option<Found> {
    let simple = |c: char| c.is_ascii_alphanumeric() || "._-".contains(c);
    if id.is_empty() || !id.chars().all(simple) || !folder.is_dir() {
        return None;
    }
    let title = if title.is_empty() {
        folder.file_name()?.to_string_lossy().into_owned()
    } else {
        title.to_string()
    };
    let programs = match fuel_program(&folder) {
        Some(program) => vec![program],
        None => programs_in(&folder),
    };
    (!programs.is_empty()).then(|| Found {
        store: Store::Amazon,
        launch: Some(format!("amazon-games://play/{id}")),
        id,
        title,
        folder,
        programs,
        page: None,
    })
}

/// The program the game's `fuel.json` names. That file may have comments and
/// commas too many: only its command is looked for.
fn fuel_program(folder: &Path) -> Option<PathBuf> {
    let text = std::fs::read_to_string(folder.join("fuel.json")).ok()?;
    let main = &text[text.find("\"Main\"")?..];
    let found = regex::Regex::new(r#""Command"\s*:\s*("(?:[^"\\]|\\.)*")"#)
        .ok()?
        .captures(main)?;
    let command: String = serde_json::from_str(found.get(1)?.as_str()).ok()?;
    within(folder, &command).filter(|path| path.is_file())
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;
    use crate::windows_sqlite::write as tables;

    fn folder(name: &str) -> PathBuf {
        let at = std::env::temp_dir().join(format!("marelle-tables-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&at);
        std::fs::create_dir_all(&at).unwrap();
        at
    }

    fn write(path: PathBuf, text: &str) {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }

    #[test]
    fn itch_says_what_it_would_start() {
        let root = folder("itch");
        write(root.join("apps/celeste/Celeste.exe"), "x");
        write(root.join("apps/celeste/readme.html"), "x");
        write(root.join("mine/other/tool.exe"), "x");
        let file = root.join("butler.db");
        let apps = root.join("apps").display().to_string();
        let custom = root.join("mine/other").display().to_string();
        let verdict = r#"{"basePath":"x","candidates":[
            {"path":"readme.html","flavor":"html"},
            {"path":"Celeste.exe","flavor":"windows"},
            {"path":"../evil.exe","flavor":"windows"}]}"#;
        tables(
            &file,
            &[
                "CREATE TABLE games (id INTEGER PRIMARY KEY, title TEXT)",
                "CREATE TABLE install_locations (id TEXT PRIMARY KEY, path TEXT)",
                "CREATE TABLE caves (id TEXT PRIMARY KEY, game_id INTEGER, verdict JSON,
                   install_location_id TEXT, install_folder_name TEXT, custom_install_folder TEXT)",
                "INSERT INTO games VALUES (7, 'Celeste Classic'), (8, 'Other'), (9, 'Gone')",
                &format!("INSERT INTO install_locations VALUES ('appdata', '{apps}')"),
                &format!(
                    "INSERT INTO caves VALUES ('a', 7, '{verdict}', 'appdata', 'celeste', ''),
                       ('b', 8, NULL, '', '', '{custom}'), ('c', 9, NULL, 'appdata', 'gone', NULL)"
                ),
            ],
        );

        let found = itch(&file);
        assert_eq!(found.len(), 2, "{found:?}");
        assert_eq!(found[0].title, "Celeste Classic");
        assert_eq!(
            found[0].programs,
            [root.join("apps").join("celeste").join("Celeste.exe")]
        );
        assert_eq!(found[0].page.as_deref(), Some("itch://games/7"));
        assert!(found[0].launch.is_none());
        assert_eq!(found[1].id, "8");
        assert!(found[1].programs[0].ends_with("tool.exe"));
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn amazon_gives_its_games_and_how_they_start() {
        let root = folder("amazon");
        write(
            root.join("Hue/fuel.json"),
            "{\n  // made by hand\n  \"SchemaVersion\": \"2\",\n  \"PostInstall\": [{ \"Command\": \"redist\\\\vc.exe\" }],\n  \"Main\": { \"Command\": \"bin\\\\Hue.exe\", \"Args\": [], }\n}",
        );
        write(root.join("Hue/bin/Hue.exe"), "x");
        write(root.join("Hue/redist/vc.exe"), "xx");
        let file = root.join("GameInstallInfo.sqlite");
        let hue = root.join("Hue").display().to_string();
        tables(
            &file,
            &[
                "CREATE TABLE DbSet (Id TEXT PRIMARY KEY, InstallDirectory TEXT, Installed INTEGER, ProductTitle TEXT)",
                &format!(
                    "INSERT INTO DbSet VALUES ('amzn1.adg.product.1-a', '{hue}', 1, 'Hue '),
                       ('off', '{hue}', 0, 'Hue'), ('bad id', '{hue}', 1, 'Hue')"
                ),
            ],
        );
        let found = amazon(&file);
        assert_eq!(found.len(), 1, "{found:?}");
        assert_eq!(found[0].title, "Hue");
        assert_eq!(
            found[0].programs,
            [root.join("Hue").join("bin").join("Hue.exe")]
        );
        assert_eq!(
            found[0].launch.as_deref(),
            Some("amazon-games://play/amzn1.adg.product.1-a")
        );
        assert!(amazon(&root.join("none.sqlite")).is_empty());
        // another table than the one expected
        assert!(itch(&file).is_empty());
        let _ = std::fs::remove_dir_all(root);
    }
}
