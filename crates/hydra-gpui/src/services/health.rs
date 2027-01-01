//! Dev-OS fork: how things are going: the server and its copies, the saves
//! that wait, the disks, the graphics driver, the battery, and what to do
//! about each. Looked at when its page opens; nothing is changed by looking.

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::{Duration, Instant};

use gpui::App;
use hydra_core::{api::Options, own_server, server_reach};
use serde_json::Value;

use crate::downloads_face::size;
use crate::marelle::{french, say};

/// Days after which a copy, or a driver, is old.
const OLD_COPY: i64 = 3;
const OLD_DRIVER: i64 = 540;
/// Under this share left, a disk is nearly full.
const NEARLY_FULL: f64 = 0.08;
/// Under this share of its first capacity, a battery is worn.
const WORN: f64 = 0.7;

/// The worst first.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum State {
    Bad,
    Watch,
    Good,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Act {
    /// A page, in the main window and in Big Picture.
    Page(&'static str, &'static str),
    /// A page of Windows' settings.
    Windows(&'static str),
    LookAgain,
    CompareSaves,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Check {
    pub id: &'static str,
    pub state: State,
    pub title: &'static str,
    pub line: String,
    pub act: Option<(&'static str, Act)>,
}

impl Check {
    fn new(id: &'static str, state: State, title: &'static str, line: impl Into<String>) -> Self {
        Check {
            id,
            state,
            title,
            line: line.into(),
            act: None,
        }
    }

    fn act(mut self, words: &'static str, act: Act) -> Self {
        self.act = Some((words, act));
        self
    }
}

thread_local! {
    static CHECKS: RefCell<Rc<Vec<Check>>> = RefCell::default();
    static LOOKING: Cell<bool> = const { Cell::new(false) };
}

pub fn looking() -> bool {
    LOOKING.with(Cell::get)
}

pub fn checks() -> Rc<Vec<Check>> {
    CHECKS.with(|c| c.borrow().clone())
}

/// "Tout va bien", or how many things ask for a look.
pub fn summary(checks: &[Check]) -> String {
    let off = checks.iter().filter(|c| c.state != State::Good).count();
    match (off, french()) {
        (0, _) if looking() => say("Looking…", "On regarde…").into(),
        (0, _) => say("All is well.", "Tout va bien.").into(),
        (1, true) => "1 point à regarder".into(),
        (n, true) => format!("{n} points à regarder"),
        (1, false) => "1 thing to look at".into(),
        (n, false) => format!("{n} things to look at"),
    }
}

fn put(mut checks: Vec<Check>, over: bool, cx: &mut App) {
    CHECKS.with(|kept| {
        // the first ones show while the slower ones are still asked
        if !over {
            let old = kept.borrow().clone();
            let missing = old
                .iter()
                .filter(|c| !checks.iter().any(|now| now.id == c.id));
            checks = missing.cloned().chain(checks.clone()).collect();
        }
        checks.sort_by_key(|c| c.state);
        *kept.borrow_mut() = Rc::new(checks);
    });
    if over {
        LOOKING.with(|l| l.set(false));
    }
    cx.refresh_windows();
}

pub fn look(cx: &mut App) {
    if LOOKING.with(|l| l.replace(true)) {
        return;
    }
    if std::env::var_os("HYDRA_DEV_HEALTH").is_some() {
        return put(sample(), true, cx);
    }
    let updates = super::port_updates::entity(cx).map_or(0, |updates| updates.read(cx).ready());
    crate::ui_thread::spawn(
        "health",
        move || {
            let mut checks = server();
            checks.extend(saves());
            checks.extend(drives());
            checks.push(ports(updates));
            let first = checks.clone();
            crate::ui_thread::invoke(move |cx| put(first, false, cx));
            #[cfg(windows)]
            checks.extend(machine::look());
            checks
        },
        |checks, cx| put(checks, true, cx),
    );
}

pub fn run(act: Act, cx: &mut App) {
    match act {
        Act::Page(window, big) => {
            if crate::big_picture::is_open() {
                crate::big_picture::navigate(big, cx);
            } else {
                crate::shell::navigate(window, cx);
            }
        }
        Act::Windows(page) => cx.open_url(page),
        Act::LookAgain => {
            server_reach::nudge();
            look(cx);
        }
        Act::CompareSaves => {
            super::server_away::compare_waiting();
            cx.spawn(async move |cx| {
                cx.background_executor().timer(Duration::from_secs(5)).await;
                cx.update(look);
            })
            .detach();
        }
    }
}

const SERVER: (&str, &str) = ("/settings?tab=general", "/settings");

/// None of it with Hydra's own server.
fn server() -> Vec<Check> {
    let title = say("Your server", "Votre serveur");
    let Some(server) = own_server::saved() else {
        return Vec::new();
    };
    let again = say("Look again", "Regarder à nouveau");
    let api = crate::app::api();
    let since = Instant::now();
    let version = (!server_reach::any_down())
        .then(|| own_server::version(&hydra_store::http_client(), server))
        .flatten();
    let Some(version) = version else {
        let line = say(
            "It doesn't answer. Is it switched on, and on the network? You can still play: your saves wait here.",
            "Il ne répond pas. Est-il allumé, et relié au réseau ? Vous pouvez jouer : vos sauvegardes attendent ici.",
        );
        return vec![Check::new("server", State::Bad, title, line).act(again, Act::LookAgain)];
    };
    let ms = since.elapsed().as_millis();
    let mut checks = vec![if own_server::is_behind(&version) {
        let line = if french() {
            format!(
                "Il est en {version}, l’app attend la {}. Mettez-le à jour pour tout avoir.",
                own_server::carried_version()
            )
        } else {
            format!(
                "It runs {version}, the app expects {}. Update it to have everything.",
                own_server::carried_version()
            )
        };
        Check::new("server", State::Watch, title, line).act(
            say("My server", "Mon serveur"),
            Act::Page(SERVER.0, SERVER.1),
        )
    } else if server.local {
        let line = say("It runs on this PC", "Il tourne sur ce PC");
        Check::new("server", State::Good, title, format!("{line} · {version}"))
    } else {
        let line = say("It answers", "Il répond");
        Check::new(
            "server",
            State::Good,
            title,
            format!("{line} · {ms} ms · {version}"),
        )
    }];
    let options = Options {
        needs_auth: true,
        ..Options::default()
    };
    // refused to an account that doesn't look after it, unknown before 0.9.0
    if api.is_logged_in()
        && let Ok(said) = api.get("/profile/server-health", &[], options)
    {
        let today = chrono::Utc::now().date_naive();
        checks.push(copies(said["lastBackup"].as_str(), today));
        checks.extend(room(&said, server.local));
    }
    checks
}

fn copies(last: Option<&str>, today: chrono::NaiveDate) -> Check {
    let title = say("Copies of your account", "Copies de votre compte");
    let day = last.and_then(|day| chrono::NaiveDate::parse_from_str(day, "%Y-%m-%d").ok());
    let Some(day) = day else {
        let line = say(
            "None yet: the server makes one a day.",
            "Aucune pour l’instant : le serveur en fait une par jour.",
        );
        return Check::new("copies", State::Watch, title, line);
    };
    let words = day.format(if french() { "%d/%m/%Y" } else { "%Y-%m-%d" });
    let old = (today - day).num_days() > OLD_COPY;
    let line = match (old, french()) {
        (false, true) => format!("La dernière est du {words}."),
        (false, false) => format!("The last one is from {words}."),
        (true, true) => format!("La dernière est du {words} : le serveur n’en fait plus."),
        (true, false) => format!("The last one is from {words}: the server stopped making them."),
    };
    let state = if old { State::Watch } else { State::Good };
    Check::new("copies", state, title, line)
}

/// The room on the server's own disk; this PC's are told apart.
fn room(said: &Value, local: bool) -> Option<Check> {
    let free = said["disk"]["free"].as_f64()?;
    let total = said["disk"]["total"].as_f64().filter(|t| *t > 0.)?;
    (!local).then(|| {
        let title = say("The server's disk", "Le disque du serveur");
        Check::new(
            "server-disk",
            fullness(free, total),
            title,
            left(free, total),
        )
    })
}

fn fullness(free: f64, total: f64) -> State {
    match free / total {
        part if part < NEARLY_FULL / 4. => State::Bad,
        part if part < NEARLY_FULL => State::Watch,
        _ => State::Good,
    }
}

fn left(free: f64, total: f64) -> String {
    if french() {
        format!("{} libres sur {}", size(free), size(total))
    } else {
        format!("{} free of {}", size(free), size(total))
    }
}

fn saves() -> Option<Check> {
    let ctx = hydra_cloud_save::ctx::try_ctx()?;
    let title = say("Your saves", "Vos sauvegardes");
    let waiting = hydra_cloud_save::waiting::list(&ctx).len();
    if waiting == 0 {
        let line = say("None is waiting.", "Aucune n’attend.");
        return Some(Check::new("saves", State::Good, title, line));
    }
    let line = match (waiting, french()) {
        (1, true) => "Celle d’un jeu attend d’être comparée avec le serveur.".into(),
        (n, true) => format!("Celles de {n} jeux attendent d’être comparées avec le serveur."),
        (1, false) => "One game's waits to be compared with the server.".into(),
        (n, false) => format!("Those of {n} games wait to be compared with the server."),
    };
    let words = say("Compare now", "Comparer maintenant");
    Some(Check::new("saves", State::Watch, title, line).act(words, Act::CompareSaves))
}

fn drives() -> Option<Check> {
    let title = say("Room for your games", "Place pour vos jeux");
    let drives = hydra_downloads::transfer::available_drives();
    let worst = drives
        .iter()
        .filter(|d| d.total > 0)
        .map(|d| fullness(d.free as f64, d.total as f64))
        .min()?;
    let line = drives
        .iter()
        .filter(|d| d.total > 0)
        .map(|d| format!("{} {}", d.label, left(d.free as f64, d.total as f64)))
        .collect::<Vec<_>>()
        .join(" · ");
    let check = Check::new("drives", worst, title, line);
    Some(if worst == State::Good {
        check
    } else {
        check.act(
            say("Free up space", "Faire de la place"),
            Act::Page("/cleanup", "/cleanup"),
        )
    })
}

fn ports(ready: usize) -> Check {
    let title = say("Ports and emulators", "Ports et émulateurs");
    if ready == 0 {
        return Check::new("ports", State::Good, title, say("Up to date.", "À jour."));
    }
    let line = match (ready, french()) {
        (1, true) => "1 mise à jour est prête.".into(),
        (n, true) => format!("{n} mises à jour sont prêtes."),
        (1, false) => "1 update is ready.".into(),
        (n, false) => format!("{n} updates are ready."),
    };
    // both homes show them and start them
    Check::new("ports", State::Watch, title, line)
        .act(say("See them", "Les voir"), Act::Page("/", "/"))
}

fn driver(name: &str, version: &str, days: i64) -> Check {
    let title = say("Graphics driver", "Pilote graphique");
    if days <= OLD_DRIVER {
        return Check::new("driver", State::Good, title, format!("{name} · {version}"));
    }
    let months = days / 30;
    let line = if french() {
        format!("{name} : il a {months} mois. Un plus récent peut corriger des jeux.")
    } else {
        format!("{name}: it is {months} months old. A newer one may fix games.")
    };
    Check::new("driver", State::Watch, title, line).act(
        "Windows Update",
        Act::Windows("ms-settings:windowsupdate-optionalupdates"),
    )
}

fn devices(names: &[String]) -> Check {
    let title = say("Devices", "Périphériques");
    if names.is_empty() {
        let line = say(
            "Windows reports no trouble.",
            "Windows ne signale aucun problème.",
        );
        return Check::new("devices", State::Good, title, line);
    }
    let some = names
        .iter()
        .take(3)
        .map(String::as_str)
        .collect::<Vec<_>>()
        .join(", ");
    let line = if french() {
        format!("Windows signale un problème : {some}.")
    } else {
        format!("Windows reports a problem: {some}.")
    };
    Check::new("devices", State::Watch, title, line).act(
        "Windows Update",
        Act::Windows("ms-settings:windowsupdate-optionalupdates"),
    )
}

fn disks(sick: &[String]) -> Check {
    let title = say("Condition of the disks", "État des disques");
    if sick.is_empty() {
        let line = say(
            "Windows finds them healthy.",
            "Windows les trouve en bon état.",
        );
        return Check::new("disks", State::Good, title, line);
    }
    let names = sick.join(", ");
    let line = if french() {
        format!("{names} : Windows annonce une panne possible. Copiez ce qui compte ailleurs.")
    } else {
        format!("{names}: Windows expects it may fail. Copy what matters elsewhere.")
    };
    Check::new("disks", State::Bad, title, line)
}

fn wear(design: f64, full: f64) -> Check {
    let part = (full / design).min(1.);
    let percent = (part * 100.).round();
    let line = if french() {
        format!("Elle garde {percent} % de sa capacité d’origine.")
    } else {
        format!("It keeps {percent}% of its first capacity.")
    };
    let state = if part < WORN {
        State::Watch
    } else {
        State::Good
    };
    Check::new("battery", state, say("Battery", "Batterie"), line)
}

/// What Windows knows of the PC; asked without any right, nothing written.
#[cfg(windows)]
mod machine {
    use std::os::windows::process::CommandExt;
    use std::process::Command;

    use serde_json::Value;

    use super::Check;

    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    const ASK: &str = "$ErrorActionPreference='SilentlyContinue';\
        [Console]::OutputEncoding=[Text.Encoding]::UTF8;\
        @{video=@(Get-CimInstance Win32_VideoController|?{$_.DriverDate}|%{@{name=$_.Name;version=$_.DriverVersion;\
        days=[int]((Get-Date)-$_.DriverDate).TotalDays}});\
        disks=@(Get-PhysicalDisk|?{$_.HealthStatus -in 'Unhealthy','Warning'}|%{[string]$_.FriendlyName});\
        seen=@(Get-PhysicalDisk).Count;\
        devices=@(Get-PnpDevice -PresentOnly -Status ERROR|%{[string]$_.FriendlyName})}|ConvertTo-Json -Depth 4 -Compress";

    pub fn look() -> Vec<Check> {
        let mut checks = Vec::new();
        let said = Command::new("powershell.exe")
            .args(["-NoProfile", "-NonInteractive", "-Command", ASK])
            .creation_flags(CREATE_NO_WINDOW)
            .output()
            .ok()
            .and_then(|out| serde_json::from_slice::<Value>(&out.stdout).ok());
        if let Some(said) = said {
            checks.extend(read(&said));
        } else {
            log::warn!("[health] Windows said nothing of this PC");
        }
        checks.extend(battery());
        checks
    }

    pub(super) fn read(said: &Value) -> Vec<Check> {
        let names = |key: &str| -> Vec<String> {
            said[key]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(Value::as_str)
                .filter(|name| !name.trim().is_empty())
                .map(str::to_string)
                .collect()
        };
        let mut checks = Vec::new();
        if said["seen"].as_u64().unwrap_or(0) > 0 {
            checks.push(super::disks(&names("disks")));
        }
        checks.push(super::devices(&names("devices")));
        // the oldest of two graphics chips is the one to update
        let video = said["video"].as_array().into_iter().flatten();
        if let Some(card) = video.max_by_key(|card| card["days"].as_i64()) {
            checks.push(super::driver(
                card["name"].as_str().unwrap_or_default(),
                card["version"].as_str().unwrap_or_default(),
                card["days"].as_i64().unwrap_or(0),
            ));
        }
        checks
    }

    /// Windows' own report, the only one that gives the first capacity
    /// without being an administrator.
    fn battery() -> Option<Check> {
        crate::services::battery::read()?;
        let file = std::env::temp_dir().join(format!("marelle-battery-{}.xml", std::process::id()));
        let _ = Command::new("powercfg.exe")
            .args(["/batteryreport", "/xml", "/duration", "1", "/output"])
            .arg(&file)
            .creation_flags(CREATE_NO_WINDOW)
            .output();
        let text = std::fs::read_to_string(&file).ok();
        let _ = std::fs::remove_file(&file);
        capacities(&text?).map(|(design, full)| super::wear(design, full))
    }

    pub(super) fn capacities(report: &str) -> Option<(f64, f64)> {
        let number = |name: &str| -> Option<f64> {
            let from = report.find(&format!("<{name}>"))? + name.len() + 2;
            let to = from + report[from..].find('<')?;
            report[from..to].trim().parse().ok().filter(|n| *n > 0.)
        };
        Some((number("DesignCapacity")?, number("FullChargeCapacity")?))
    }
}

/// `HYDRA_DEV_HEALTH=1`: a PC with a bit of everything.
fn sample() -> Vec<Check> {
    let today = chrono::Utc::now().date_naive();
    vec![
        Check::new(
            "server",
            State::Good,
            say("Your server", "Votre serveur"),
            say("It answers · 12 ms · 0.9.0", "Il répond · 12 ms · 0.9.0"),
        ),
        copies(Some("2026-01-02"), today),
        ports(3),
        driver("Radeon 890M", "32.0.1", 700),
        disks(&["SSD 990".to_string()]),
        devices(&[]),
        wear(80_000., 71_000.),
        Check::new(
            "drives",
            fullness(5e10, 1e12),
            say("Room for your games", "Place pour vos jeux"),
            left(5e10, 1e12),
        )
        .act(
            say("Free up space", "Faire de la place"),
            Act::Page("/cleanup", "/cleanup"),
        ),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_disk_is_told_before_it_is_full() {
        assert_eq!(fullness(500., 1000.), State::Good);
        assert_eq!(fullness(60., 1000.), State::Watch);
        assert_eq!(fullness(10., 1000.), State::Bad);
        // the worst comes first
        assert!(State::Bad < State::Watch && State::Watch < State::Good);
    }

    #[cfg(windows)]
    #[test]
    fn windows_report_gives_the_capacities() {
        let report = "<DesignCapacity>80003</DesignCapacity>\n<FullChargeCapacity>79634</FullChargeCapacity>";
        assert_eq!(machine::capacities(report), Some((80_003., 79_634.)));
        assert_eq!(
            machine::capacities("<DesignCapacity>0</DesignCapacity>"),
            None
        );
    }
}
