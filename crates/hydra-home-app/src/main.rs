//! `marelle-home.exe`: what Windows opens as the home app of its Xbox mode.
//! It opens Marelle in Big Picture and ends. See the library.
#![cfg_attr(windows, windows_subsystem = "windows")]

#[cfg(windows)]
fn main() {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    match arguments.iter().map(String::as_str).collect::<Vec<_>>()[..] {
        // as administrator, for the time of a registration
        ["--developer-mode", caller] => hydra_home_app::hold_developer_mode(caller),
        // the uninstaller
        ["--leave"] => {
            if let Some(home) = hydra_home_app::HomeApp::here() {
                let _ = home.leave();
            }
        }
        _ => hydra_home_app::open(),
    }
}

#[cfg(not(windows))]
fn main() {}
