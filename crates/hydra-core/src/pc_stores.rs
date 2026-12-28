//! Dev-OS fork: the PC games other stores installed: Xbox (Game Pass
//! included), Ubisoft Connect, the EA app and Battle.net. Each leaves on the
//! disk what it takes to know its games and to start them: nothing here signs
//! in anywhere. The registry's part is in the app's `services/pc_stores.rs`.

use std::path::{Component, Path, PathBuf};
use std::sync::LazyLock;

use regex::Regex;
use sha2::{Digest, Sha256};

use crate::executables;
use crate::library_stores::Store;

/// A game a store installed here.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Found {
    pub store: Store,
    pub id: String,
    pub title: String,
    pub folder: PathBuf,
    /// The game's program first, then the others it may run as.
    pub programs: Vec<PathBuf>,
    /// How the store starts it (`hydra_launch::store_protocol`); without it
    /// the program is started, and calls its store by itself.
    pub launch: Option<String>,
    /// Its page in the store, to install it again.
    pub page: Option<String>,
}

// ---- texts ----------------------------------------------------------------

/// A small text file, in UTF-8 or UTF-16 (EA writes both).
fn read_text(path: &Path) -> Option<String> {
    const MOST: u64 = 4 << 20;
    if std::fs::metadata(path).ok()?.len() > MOST {
        return None;
    }
    let bytes = std::fs::read(path).ok()?;
    let wide = |of: fn([u8; 2]) -> u16| {
        let units: Vec<u16> = bytes[2..]
            .chunks_exact(2)
            .map(|c| of([c[0], c[1]]))
            .collect();
        String::from_utf16_lossy(&units)
    };
    Some(match bytes.as_slice() {
        [0xff, 0xfe, ..] => wide(u16::from_le_bytes),
        [0xfe, 0xff, ..] => wide(u16::from_be_bytes),
        [0xef, 0xbb, 0xbf, text @ ..] => String::from_utf8_lossy(text).into_owned(),
        text => String::from_utf8_lossy(text).into_owned(),
    })
}

/// XML's own signs, and the ones written by number.
fn plain(text: &str) -> String {
    static NUMBER: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"&#(x[0-9a-fA-F]+|[0-9]+);").unwrap());
    let text = NUMBER.replace_all(text, |found: &regex::Captures| {
        let number = &found[1];
        let code = match number.strip_prefix('x') {
            Some(hex) => u32::from_str_radix(hex, 16),
            None => number.parse(),
        };
        code.ok()
            .and_then(char::from_u32)
            .map(String::from)
            .unwrap_or_default()
    });
    text.replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&apos;", "'")
        .replace("&amp;", "&")
        .trim()
        .to_string()
}

/// The opening tags `<name …>` of a document, their prefix left out.
fn tags<'a>(xml: &'a str, name: &str) -> Vec<&'a str> {
    Regex::new(&format!(r"<(?:\w+:)?{name}(?:\s[^>]*)?/?>"))
        .map(|tag| tag.find_iter(xml).map(|m| m.as_str()).collect())
        .unwrap_or_default()
}

fn attribute(tag: &str, name: &str) -> Option<String> {
    let found = Regex::new(&format!(r#"\s{name}\s*=\s*(?:"([^"]*)"|'([^']*)')"#))
        .ok()?
        .captures(tag)?;
    let value = found.get(1).or(found.get(2))?.as_str();
    Some(plain(value)).filter(|v| !v.is_empty())
}

/// What stands in the first `<name …>…</name>`.
fn inside<'a>(xml: &'a str, name: &str) -> Option<&'a str> {
    Regex::new(&format!(r"(?s)<{name}(?:\s[^>]*)?>(.*?)</{name}>"))
        .ok()?
        .captures(xml)
        .and_then(|found| found.get(1))
        .map(|m| m.as_str())
}

/// A name given relative to a folder, never one that leaves it.
fn within(folder: &Path, name: &str) -> Option<PathBuf> {
    let name = PathBuf::from(name.replace('\\', "/"));
    let stays = name
        .components()
        .all(|c| matches!(c, Component::Normal(_) | Component::CurDir));
    (stays && !name.as_os_str().is_empty())
        .then(|| folder.join(name.components().collect::<PathBuf>()))
}

// ---- Xbox -----------------------------------------------------------------

/// The folders the Xbox app installs in on a drive, from its `.GamingRoot`:
/// "RGBX", how many, then each name in UTF-16 ended by a zero.
pub fn gaming_roots(drive: &Path) -> Vec<PathBuf> {
    let Ok(bytes) = std::fs::read(drive.join(".GamingRoot")) else {
        return Vec::new();
    };
    let Some(rest) = bytes.strip_prefix(b"RGBX") else {
        return Vec::new();
    };
    let Some((count, names)) = rest.split_first_chunk::<4>() else {
        return Vec::new();
    };
    let units: Vec<u16> = names
        .chunks_exact(2)
        .map(|c| u16::from_le_bytes([c[0], c[1]]))
        .collect();
    units
        .split(|u| *u == 0)
        .take(u32::from_le_bytes(*count).min(255) as usize)
        .filter_map(|name| within(drive, &String::from_utf16_lossy(name)))
        .collect()
}

/// The 13 signs at the end of a package's name: the start of its publisher's
/// SHA-256, five bits a sign.
fn publisher_id(publisher: &str) -> String {
    const SIGNS: &[u8; 32] = b"0123456789abcdefghjkmnpqrstvwxyz";
    let wide: Vec<u8> = publisher
        .encode_utf16()
        .flat_map(|u| u.to_le_bytes())
        .collect();
    let hash = Sha256::digest(wide);
    let bits = hash[..8].iter().fold(0u128, |all, b| all << 8 | *b as u128) << 1;
    (0..13)
        .map(|at| SIGNS[(bits >> (60 - at * 5) & 31) as usize] as char)
        .collect()
}

/// The games of one of the Xbox app's folders.
pub fn xbox(folder: &Path) -> Vec<Found> {
    let mut found: Vec<Found> = std::fs::read_dir(folder)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|entry| xbox_game(&entry.path()))
        .collect();
    found.sort_by(|a, b| a.title.cmp(&b.title));
    found
}

fn xbox_game(folder: &Path) -> Option<Found> {
    let content = [folder.join("Content"), folder.to_path_buf()]
        .into_iter()
        .find(|at| at.join("appxmanifest.xml").is_file())?;
    let manifest = read_text(&content.join("appxmanifest.xml"))?;
    let config = read_text(&content.join("MicrosoftGame.config")).unwrap_or_default();

    let identity = *tags(&manifest, "Identity").first()?;
    let name = attribute(identity, "Name")?;
    let publisher = publisher_id(&attribute(identity, "Publisher")?);
    let family = format!("{name}_{publisher}");
    let app = *tags(&manifest, "Application").first()?;
    let launch = format!("shell:AppsFolder\\{family}!{}", attribute(app, "Id")?);

    // the names Windows would have to look up are left out
    let own = |title: String| Some(title).filter(|t| !t.starts_with("ms-resource"));
    let title = tags(&config, "ShellVisuals")
        .first()
        .and_then(|tag| attribute(tag, "DefaultDisplayName"))
        .and_then(own)
        .or_else(|| {
            let properties = inside(&manifest, "Properties")?;
            own(plain(inside(properties, "DisplayName")?))
        })
        .or_else(|| Some(folder.file_name()?.to_string_lossy().into_owned()))?;

    let helper = |exe: &String| !exe.to_lowercase().ends_with("gamelaunchhelper.exe");
    let mut names: Vec<String> = tags(&config, "Executable")
        .into_iter()
        .filter(|tag| {
            attribute(tag, "TargetDeviceFamily").is_none_or(|f| f.eq_ignore_ascii_case("PC"))
        })
        .filter_map(|tag| attribute(tag, "Name"))
        .chain(attribute(app, "Executable"))
        .filter(helper)
        .collect();
    names.dedup();
    // Windows may name a program by the package's own folder
    let full = format!(
        "{name}_{}_{}__{publisher}",
        attribute(identity, "Version").unwrap_or_default(),
        attribute(identity, "ProcessorArchitecture").unwrap_or_else(|| "neutral".into()),
    );
    let packages = content
        .ancestors()
        .last()
        .map(|drive| drive.join("Program Files").join("WindowsApps").join(full));
    let mut programs: Vec<PathBuf> = names.iter().filter_map(|n| within(&content, n)).collect();
    programs.retain(|p| p.is_file());
    if programs.is_empty() {
        return None;
    }
    programs.extend(
        packages
            .iter()
            .flat_map(|at| names.iter().filter_map(move |n| within(at, n))),
    );

    let product = inside(&config, "StoreId")
        .map(plain)
        .filter(|id| !id.is_empty() && id.chars().all(|c| c.is_ascii_alphanumeric()));
    Some(Found {
        store: Store::Xbox,
        id: family,
        title,
        folder: folder.to_path_buf(),
        programs,
        launch: Some(launch),
        page: product.map(|id| format!("msxbox://game/?productId={id}")),
    })
}

// ---- EA -------------------------------------------------------------------

/// The game of a folder the EA app (or Origin) made: its installer leaves
/// what the game is in `__Installer`.
pub fn ea(folder: &Path) -> Option<Found> {
    let data = read_text(&folder.join("__Installer").join("installerdata.xml"))?;
    let id = plain(inside(&data, "contentID")?);
    let titles = |tag: &str| {
        let english = Regex::new(&format!(
            r#"(?s)<{tag}\s[^>]*locale="en_US"[^>]*>(.*?)</{tag}>"#
        ));
        english
            .ok()
            .and_then(|r| Some(r.captures(&data)?.get(1)?.as_str().to_string()))
    };
    let title = titles("gameTitle")
        .or_else(|| {
            let info = titles("localeInfo")?;
            Some(inside(&info, "title")?.to_string())
        })
        .or_else(|| inside(&data, "gameTitle").map(str::to_string))
        .map(|t| plain(&t))
        .filter(|t| !t.is_empty() && !t.contains('<'))
        .or_else(|| Some(folder.file_name()?.to_string_lossy().into_owned()))?;
    static LAUNCHER: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"(?s)<launcher(?:\s[^>]*)?>(.*?)</launcher>").unwrap());
    let mut programs: Vec<PathBuf> = LAUNCHER
        .captures_iter(&data)
        .filter_map(|found| {
            let launcher = found.get(1)?.as_str();
            let trial = inside(launcher, "trial").is_some_and(|t| t.trim() == "1");
            // "[HKEY_LOCAL_MACHINE\…\Install Dir]game.exe"
            let path = plain(inside(launcher, "filePath")?);
            let name = path.rsplit(']').next()?.to_string();
            (!trial).then(|| within(folder, &name)).flatten()
        })
        .filter(|p| p.is_file())
        .collect();
    programs.dedup();
    if programs.is_empty() {
        programs = programs_in(folder);
    }
    (!programs.is_empty()).then(|| Found {
        store: Store::Ea,
        id,
        title,
        folder: folder.to_path_buf(),
        programs,
        launch: None,
        page: None,
    })
}

// ---- Battle.net -----------------------------------------------------------

/// What Battle.net calls its games: in its database, to start them, and their
/// names. One that is missing here is started by its program.
const BLIZZARD: [(&str, &str, &str); 19] = [
    ("s1", "S1", "StarCraft"),
    ("s2", "S2", "StarCraft II"),
    ("w3", "W3", "Warcraft III: Reforged"),
    ("wow", "WoW", "World of Warcraft"),
    (
        "wow_classic",
        "WoW_wow_classic",
        "World of Warcraft Classic",
    ),
    ("diablo3", "D3", "Diablo III"),
    ("osi", "OSI", "Diablo II: Resurrected"),
    ("fenris", "Fen", "Diablo IV"),
    ("anbs", "ANBS", "Diablo Immortal"),
    ("hs_beta", "WTCG", "Hearthstone"),
    ("heroes", "Hero", "Heroes of the Storm"),
    ("prometheus", "Pro", "Overwatch"),
    ("rtro", "RTRO", "Blizzard Arcade Collection"),
    ("viper", "VIPR", "Call of Duty: Black Ops 4"),
    ("odin", "ODIN", "Call of Duty: Modern Warfare"),
    (
        "lazarus",
        "LAZR",
        "Call of Duty: Modern Warfare 2 Campaign Remastered",
    ),
    ("zeus", "ZEUS", "Call of Duty: Black Ops Cold War"),
    ("fore", "FORE", "Call of Duty: Vanguard"),
    ("auks", "AUKS", "Call of Duty"),
];

/// The fields of a protobuf message: (number, bytes or number).
struct Fields<'a>(&'a [u8]);

enum Field<'a> {
    Bytes(&'a [u8]),
    Number(u64),
}

impl<'a> Fields<'a> {
    fn number(&mut self) -> Option<u64> {
        let mut value = 0u64;
        for at in 0..10 {
            let (byte, rest) = self.0.split_first()?;
            self.0 = rest;
            value |= u64::from(byte & 0x7f) << (7 * at);
            if byte & 0x80 == 0 {
                return Some(value);
            }
        }
        None
    }

    fn take(&mut self, many: usize) -> Option<&'a [u8]> {
        let (taken, rest) = self.0.split_at_checked(many)?;
        self.0 = rest;
        Some(taken)
    }
}

impl<'a> Iterator for Fields<'a> {
    type Item = (u64, Field<'a>);

    fn next(&mut self) -> Option<Self::Item> {
        let key = self.number()?;
        let field = match key & 7 {
            0 => Field::Number(self.number()?),
            1 => Field::Bytes(self.take(8)?),
            2 => {
                let many = usize::try_from(self.number()?).ok()?;
                Field::Bytes(self.take(many)?)
            }
            5 => Field::Bytes(self.take(4)?),
            _ => return None,
        };
        Some((key >> 3, field))
    }
}

fn message(bytes: &[u8], wanted: u64) -> Option<&[u8]> {
    Fields(bytes).find_map(|(number, field)| match field {
        Field::Bytes(bytes) if number == wanted => Some(bytes),
        _ => None,
    })
}

fn text(bytes: &[u8], wanted: u64) -> Option<String> {
    message(bytes, wanted)
        .and_then(|bytes| std::str::from_utf8(bytes).ok())
        .filter(|t| !t.is_empty())
        .map(str::to_string)
}

/// The games of Battle.net's `product.db`.
pub fn battle_net(database: &[u8]) -> Vec<Found> {
    Fields(database)
        .filter_map(|(number, field)| match field {
            // product_installs
            Field::Bytes(install) if number == 1 => battle_net_game(install),
            _ => None,
        })
        .collect()
}

fn battle_net_game(install: &[u8]) -> Option<Found> {
    let id = text(install, 1)?;
    // its own parts
    if matches!(text(install, 2).as_deref(), Some("agent" | "bna")) {
        return None;
    }
    let folder =
        PathBuf::from(text(message(install, 3)?, 1)?.replace('/', std::path::MAIN_SEPARATOR_STR));
    // cached_product_state.base_product_state: installed, playable
    let ready = message(install, 4)
        .and_then(|state| message(state, 1))
        .is_some_and(|state| {
            Fields(state).any(|(number, field)| {
                matches!(number, 1 | 2) && matches!(field, Field::Number(n) if n != 0)
            })
        });
    if !ready || !folder.is_dir() {
        return None;
    }
    let programs = programs_in(&folder);
    if programs.is_empty() {
        return None;
    }
    let known = BLIZZARD.iter().find(|(uid, ..)| *uid == id);
    let title = match known {
        Some((_, _, title)) => title.to_string(),
        None => folder.file_name()?.to_string_lossy().into_owned(),
    };
    Some(Found {
        store: Store::BattleNet,
        id,
        title,
        folder,
        programs,
        launch: known.map(|(_, code, _)| format!("battlenet:{code}")),
        page: known.map(|(_, code, _)| format!("battlenet://{code}")),
    })
}

// ---- Ubisoft --------------------------------------------------------------

/// A game of Ubisoft Connect, whose registry gives the number and the folder.
pub fn ubisoft(id: &str, title: Option<&str>, folder: &Path) -> Option<Found> {
    if id.is_empty() || !id.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let programs = programs_in(folder);
    let title = match title.map(str::trim).filter(|t| !t.is_empty()) {
        Some(title) => title.to_string(),
        None => folder.file_name()?.to_string_lossy().into_owned(),
    };
    (!programs.is_empty()).then(|| Found {
        store: Store::Ubisoft,
        id: id.to_string(),
        title,
        folder: folder.to_path_buf(),
        programs,
        launch: Some(format!("uplay://launch/{id}/0")),
        page: Some(format!("uplay://install/{id}")),
    })
}

// ---- programs -------------------------------------------------------------

/// Whether another store put the folder there: the game is that store's, and
/// already in the library.
pub fn from_elsewhere(folder: &Path) -> bool {
    let path = folder.to_string_lossy().to_lowercase().replace('\\', "/");
    path.contains("/steamapps/common/") || folder.join(".egstore").is_dir()
}

/// The programs a game runs as in a folder that doesn't say: the biggest, and
/// those near its size.
fn programs_in(folder: &Path) -> Vec<PathBuf> {
    const DEEPEST: usize = 4;
    const MOST: usize = 4;
    const ASIDE: [&str; 9] = [
        "unins", "setup", "install", "crash", "report", "helper", "updater", "launcher", "redist",
    ];
    fn walk(folder: &Path, root: &Path, depth: usize, out: &mut Vec<(u64, PathBuf)>) {
        for entry in std::fs::read_dir(folder).into_iter().flatten().flatten() {
            let (path, name) = (entry.path(), entry.file_name());
            let name = name.to_string_lossy().to_lowercase();
            let Ok(kind) = entry.file_type() else {
                continue;
            };
            if kind.is_dir() {
                if depth < DEEPEST && !executables::is_redistributable_directory(&name) {
                    walk(&path, root, depth + 1, out);
                }
            } else if name.ends_with(".exe")
                && !ASIDE.iter().any(|word| name.contains(word))
                && path
                    .strip_prefix(root)
                    .is_ok_and(|p| !executables::is_redistributable_path(&p.to_string_lossy()))
                && let Ok(data) = entry.metadata()
            {
                out.push((data.len(), path));
            }
        }
    }
    let mut found = Vec::new();
    walk(folder, folder, 0, &mut found);
    found.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.cmp(&b.1)));
    let near = found.first().map_or(0, |(size, _)| size / 3);
    found
        .into_iter()
        .filter(|(size, _)| *size >= near)
        .take(MOST)
        .map(|(_, path)| path)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn folder(name: &str) -> PathBuf {
        let at = std::env::temp_dir().join(format!("marelle-stores-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&at);
        std::fs::create_dir_all(&at).unwrap();
        at
    }

    fn write(path: PathBuf, bytes: impl AsRef<[u8]>) {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, bytes).unwrap();
    }

    fn wide(text: &str) -> Vec<u8> {
        text.encode_utf16().flat_map(|u| u.to_le_bytes()).collect()
    }

    #[test]
    fn a_publisher_has_the_name_windows_gives_it() {
        let microsoft =
            "CN=Microsoft Corporation, O=Microsoft Corporation, L=Redmond, S=Washington, C=US";
        assert_eq!(publisher_id(microsoft), "8wekyb3d8bbwe");
    }

    #[test]
    fn the_xbox_apps_folders_are_read_from_its_mark() {
        let drive = folder("roots");
        assert!(gaming_roots(&drive).is_empty());
        // the file of a real PC
        let mut mark = b"RGBX\x01\0\0\0".to_vec();
        mark.extend(wide("XboxGames\0"));
        write(drive.join(".GamingRoot"), &mark);
        assert_eq!(gaming_roots(&drive), [drive.join("XboxGames")]);
        let mut two = b"RGBX\x02\0\0\0".to_vec();
        two.extend(wide("Jeux\\Xbox\0..\\ailleurs\0"));
        write(drive.join(".GamingRoot"), &two);
        assert_eq!(gaming_roots(&drive), [drive.join("Jeux").join("Xbox")]);
        write(drive.join(".GamingRoot"), b"RGB");
        assert!(gaming_roots(&drive).is_empty());
        let _ = std::fs::remove_dir_all(drive);
    }

    #[test]
    fn an_xbox_game_says_its_name_and_how_it_starts() {
        let root = folder("xbox");
        let content = root.join("Pentiment").join("Content");
        write(
            content.join("appxmanifest.xml"),
            r#"<?xml version="1.0" encoding="utf-8"?>
<Package xmlns="http://schemas.microsoft.com/appx/manifest/foundation/windows10" xmlns:uap="x">
  <Identity Name="Microsoft.Pentiment" Version="1.2.3.0" ProcessorArchitecture="x64"
    Publisher="CN=Microsoft Corporation, O=Microsoft Corporation, L=Redmond, S=Washington, C=US" />
  <Properties><DisplayName>ms-resource:Name</DisplayName></Properties>
  <Applications>
    <Application Id="Game" Executable="GameLaunchHelper.exe" EntryPoint="Windows.FullTrustApplication">
      <uap:VisualElements DisplayName="Pentiment" />
    </Application>
  </Applications>
</Package>"#,
        );
        write(
            content.join("MicrosoftGame.config"),
            r#"<Game configVersion="1">
  <Identity Name="Microsoft.Pentiment" Publisher="CN=x" Version="1.2.3.0"/>
  <ExecutableList>
    <Executable Name="Pentiment.exe" Id="Game" TargetDeviceFamily="PC"/>
    <Executable Name="Console.exe" Id="Console" TargetDeviceFamily="Scarlett"/>
  </ExecutableList>
  <ShellVisuals DefaultDisplayName="Pentiment&#8482; &amp; Co" PublisherDisplayName="Obsidian"/>
  <StoreId>9NVNR6FLKHXS</StoreId>
</Game>"#,
        );
        write(content.join("Pentiment.exe"), "x");
        write(root.join("GameSave").join("pgs").join("a"), "x");
        // the game's files aren't all there yet
        write(
            root.join("Waiting")
                .join("Content")
                .join("appxmanifest.xml"),
            r#"<Package><Identity Name="A" Publisher="CN=a"/><Application Id="B" Executable="C.exe"/></Package>"#,
        );
        let found = xbox(&root);
        assert_eq!(found.len(), 1, "{found:?}");
        let game = &found[0];
        assert_eq!(game.title, "Pentiment™ & Co");
        assert_eq!(game.id, "Microsoft.Pentiment_8wekyb3d8bbwe");
        assert_eq!(
            game.launch.as_deref(),
            Some("shell:AppsFolder\\Microsoft.Pentiment_8wekyb3d8bbwe!Game")
        );
        assert_eq!(
            game.page.as_deref(),
            Some("msxbox://game/?productId=9NVNR6FLKHXS")
        );
        assert_eq!(game.programs.len(), 2);
        assert_eq!(game.programs[0], content.join("Pentiment.exe"));
        assert!(
            game.programs[1]
                .parent()
                .unwrap()
                .ends_with("WindowsApps/Microsoft.Pentiment_1.2.3.0_x64__8wekyb3d8bbwe")
        );
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn an_ea_game_is_read_in_what_its_installer_left() {
        let root = folder("ea");
        let game = root.join("Battlefield 1");
        write(game.join("bf1.exe"), "x");
        write(game.join("bf1Trial.exe"), "x");
        let data = r#"<?xml version="1.0" encoding="utf-16"?>
<DiPManifest version="4.0">
  <contentIDs><contentID>1026023</contentID><contentID>1026024</contentID></contentIDs>
  <gameTitles>
    <gameTitle locale="fr_FR">Battlefield 1 (FR)</gameTitle>
    <gameTitle locale="en_US">Battlefield™ 1</gameTitle>
  </gameTitles>
  <runtime>
    <launcher uid="1"><name locale="en_US">Trial</name><filePath>[HKEY_LOCAL_MACHINE\SOFTWARE\EA Games\Battlefield 1\Install Dir]bf1Trial.exe</filePath><trial>1</trial></launcher>
    <launcher uid="2"><filePath>[HKEY_LOCAL_MACHINE\SOFTWARE\EA Games\Battlefield 1\Install Dir]bf1.exe</filePath><trial>0</trial></launcher>
  </runtime>
</DiPManifest>"#;
        let mut bytes = vec![0xff, 0xfe];
        bytes.extend(wide(data));
        write(game.join("__Installer").join("installerdata.xml"), bytes);
        let found = ea(&game).unwrap();
        assert_eq!(
            (found.id.as_str(), found.title.as_str()),
            ("1026023", "Battlefield™ 1")
        );
        assert_eq!(found.programs, [game.join("bf1.exe")]);
        assert_eq!(found.launch, None);

        // Origin's older ones
        let old = root.join("Mirror's Edge");
        write(old.join("Binaries").join("MirrorsEdge.exe"), "x");
        write(
            old.join("__Installer").join("installerdata.xml"),
            r#"<game><metadata><localeInfo locale="en_US"><title>Mirror&apos;s Edge</title></localeInfo></metadata>
<contentIDs><contentID>70409</contentID></contentIDs></game>"#,
        );
        let found = ea(&old).unwrap();
        assert_eq!(found.title, "Mirror's Edge");
        assert_eq!(
            found.programs,
            [old.join("Binaries").join("MirrorsEdge.exe")]
        );
        assert_eq!(ea(&root), None);
        let _ = std::fs::remove_dir_all(root);
    }

    /// A protobuf field: a message, a text or a yes.
    fn field(number: u8, bytes: &[u8]) -> Vec<u8> {
        let mut out = vec![number << 3 | 2, bytes.len() as u8];
        assert!(bytes.len() < 128);
        out.extend(bytes);
        out
    }

    fn install(uid: &str, code: &str, path: &str, installed: bool) -> Vec<u8> {
        let settings = field(3, &field(1, path.as_bytes()));
        let state = field(4, &field(1, &[1 << 3, installed as u8]));
        let all = [
            field(1, uid.as_bytes()),
            field(2, code.as_bytes()),
            settings,
            state,
        ]
        .concat();
        let mut out = vec![1 << 3 | 2];
        let mut size = all.len();
        while size > 127 {
            out.push(size as u8 | 0x80);
            size >>= 7;
        }
        out.push(size as u8);
        out.extend(all);
        out
    }

    #[test]
    fn battle_nets_own_list_gives_its_games() {
        let root = folder("bnet");
        let at = |name: &str| root.join(name).to_string_lossy().replace('\\', "/");
        write(
            root.join("Hearthstone").join("Hearthstone.exe"),
            vec![0; 900],
        );
        write(
            root.join("Hearthstone")
                .join("Hearthstone Beta Launcher.exe"),
            vec![0; 5000],
        );
        write(root.join("Neuf").join("bin").join("Neuf.exe"), "x");
        write(root.join("Parti").join("Parti.exe"), "x");
        let database = [
            install("agent", "agent", &at("Hearthstone"), true),
            install("hs_beta", "hsb", &at("Hearthstone"), true),
            install("neuf", "neuf", &at("Neuf"), true),
            install("parti", "parti", &at("Parti"), false),
            install("absent", "absent", &at("Absent"), true),
        ]
        .concat();
        let found = battle_net(&database);
        assert_eq!(found.len(), 2, "{found:?}");
        assert_eq!(found[0].title, "Hearthstone");
        assert_eq!(found[0].launch.as_deref(), Some("battlenet:WTCG"));
        assert_eq!(
            found[0].programs,
            [root.join("Hearthstone").join("Hearthstone.exe")]
        );
        assert_eq!((found[1].title.as_str(), &found[1].launch), ("Neuf", &None));
        // a cut file gives what it can, never a crash
        for end in 0..database.len() {
            battle_net(&database[..end]);
        }
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn a_ubisoft_game_is_its_biggest_program() {
        let root = folder("ubi");
        write(root.join("bin").join("Game.exe"), vec![0; 3000]);
        write(root.join("bin").join("Game_BE.exe"), vec![0; 2000]);
        write(root.join("bin").join("tool.exe"), vec![0; 10]);
        write(root.join("UbisoftGameLauncherInstaller.exe"), vec![0; 9000]);
        write(root.join("_CommonRedist").join("big.exe"), vec![0; 9000]);
        let found = ubisoft("5595", Some("Anno 1800"), &root).unwrap();
        assert_eq!(found.title, "Anno 1800");
        assert_eq!(found.launch.as_deref(), Some("uplay://launch/5595/0"));
        assert_eq!(
            found.programs,
            [
                root.join("bin").join("Game.exe"),
                root.join("bin").join("Game_BE.exe")
            ]
        );
        assert_eq!(ubisoft("5595/../1", None, &root), None);
        assert!(from_elsewhere(Path::new(
            "D:\\SteamLibrary\\steamapps\\common\\Anno 1800"
        )));
        assert!(!from_elsewhere(&root));
        let _ = std::fs::remove_dir_all(root);
    }
}
