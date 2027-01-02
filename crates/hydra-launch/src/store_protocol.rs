//! Dev-OS fork: a game the Xbox app, Ubisoft Connect, Battle.net or Amazon Games installed
//! starts through its store, as Steam's do: its program alone is refused, or
//! starts signed out. What starts it is on its record, `pcStoreLaunch`,
//! written by `hydra_core::pc_stores`; only the forms below are taken.

use serde_json::{Map, Value};

#[derive(Debug, PartialEq, Eq)]
enum Way<'a> {
    /// Windows starts the package's app.
    Package(&'a str),
    /// An address the store answers to.
    Address(&'a str),
    /// The Battle.net app, with the game's code.
    BattleNet(&'a str),
}

fn way(launch: &str) -> Option<Way<'_>> {
    let made_of = |text: &str, more: &str| {
        !text.is_empty()
            && text
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || more.contains(c))
    };
    if let Some(app) = launch.strip_prefix("shell:AppsFolder\\") {
        let (family, id) = app.split_once('!')?;
        return (made_of(family, "._-") && made_of(id, "._-")).then_some(Way::Package(launch));
    }
    if let Some(game) = launch.strip_prefix("uplay://launch/") {
        let id = game.strip_suffix("/0")?;
        return (!id.is_empty() && id.bytes().all(|b| b.is_ascii_digit()))
            .then_some(Way::Address(launch));
    }
    if let Some(id) = launch.strip_prefix("amazon-games://play/") {
        return made_of(id, "._-").then_some(Way::Address(launch));
    }
    let code = launch.strip_prefix("battlenet:")?;
    made_of(code, "_").then_some(Way::BattleNet(code))
}

/// How the game's store starts it. `None` for a program the player chose.
pub fn of<'a>(game: Option<&'a Map<String, Value>>, executable: &str) -> Option<&'a str> {
    let text = |key: &str| game?.get(key)?.as_str();
    (text("pcStoreExecutable")? == executable)
        .then(|| text("pcStoreLaunch"))
        .flatten()
}

/// False when it can't: the program is started then.
pub fn start(launch: &str) -> bool {
    match way(launch) {
        Some(Way::Address(url)) => crate::open_path(url),
        Some(Way::Package(app)) => package(app),
        Some(Way::BattleNet(code)) => battle_net(code),
        None => false,
    }
}

/// By Explorer, which starts it as the player even when Marelle runs as
/// administrator.
#[cfg(windows)]
fn package(app: &str) -> bool {
    if hydra_core::test_mode::block("start a packaged game") {
        return true;
    }
    hydra_core::process::command("explorer.exe")
        .arg(app)
        .spawn()
        .is_ok()
}

#[cfg(windows)]
fn battle_net(code: &str) -> bool {
    use std::os::windows::process::CommandExt;
    use winreg::enums::{HKEY_LOCAL_MACHINE, KEY_READ, KEY_WOW64_32KEY};
    if hydra_core::test_mode::block("start a Battle.net game") {
        return true;
    }
    let Some(client) = winreg::RegKey::predef(HKEY_LOCAL_MACHINE)
        .open_subkey_with_flags(
            "SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\Uninstall\\Battle.net",
            KEY_READ | KEY_WOW64_32KEY,
        )
        .and_then(|key| key.get_value::<String, _>("InstallLocation"))
        .map(|folder| std::path::Path::new(&folder).join("Battle.net.exe"))
        .ok()
        .filter(|client| client.is_file())
    else {
        return false;
    };
    hydra_core::process::command(&client)
        .raw_arg(format!("--exec=\"launch {code}\""))
        .spawn()
        .is_ok()
}

#[cfg(not(windows))]
fn package(_: &str) -> bool {
    false
}

#[cfg(not(windows))]
fn battle_net(_: &str) -> bool {
    false
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn only_a_stores_own_way_is_taken() {
        let xbox = "shell:AppsFolder\\Microsoft.Pentiment_8wekyb3d8bbwe!Game";
        assert_eq!(way(xbox), Some(Way::Package(xbox)));
        assert_eq!(way("battlenet:WTCG"), Some(Way::BattleNet("WTCG")));
        assert!(way("uplay://launch/5595/0").is_some());
        assert!(way("amazon-games://play/amzn1.adg.product.1-a").is_some());
        for no in [
            "",
            "calc.exe",
            "https://example.com",
            "shell:AppsFolder\\a",
            "shell:AppsFolder\\a!b c",
            "shell:Startup",
            "uplay://launch/5595/../0",
            "uplay://uninstall/5595",
            "battlenet:X\" --other",
            "battlenet:",
            "amazon-games://play/",
            "amazon-games://play/../a",
        ] {
            assert_eq!(way(no), None, "{no}");
        }
    }

    #[test]
    fn a_program_the_player_chose_starts_by_itself() {
        let game = json!({ "pcStoreExecutable": "C:\\a.exe", "pcStoreLaunch": "battlenet:Pro" });
        let game = game.as_object();
        assert_eq!(of(game, "C:\\a.exe"), Some("battlenet:Pro"));
        assert_eq!(of(game, "C:\\b.exe"), None);
        assert_eq!(of(None, "C:\\a.exe"), None);
        assert_eq!(of(json!({}).as_object(), ""), None);
    }
}
