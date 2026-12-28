//! Dev-OS fork: Marelle opened by Windows' Xbox mode (the full screen
//! experience of the handhelds) instead of the Xbox app. `hydra-home-app`
//! does it; this is the setting both modes show.

use std::path::PathBuf;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, Ordering};

use gpui::App;
use hydra_core::test_mode;
use hydra_home_app::{Error, HomeApp, files};

use crate::marelle::say;
use crate::ui_thread;

static WORKING: AtomicBool = AtomicBool::new(false);

fn home() -> Option<&'static HomeApp> {
    static HOME: OnceLock<Option<HomeApp>> = OnceLock::new();
    HOME.get_or_init(HomeApp::here).as_ref()
}

/// The small program Windows opens, beside this one.
fn program() -> Option<PathBuf> {
    let path = std::env::current_exe().ok()?.with_file_name(files::PROGRAM);
    path.is_file().then_some(path)
}

/// This PC has the Xbox mode, and this copy of Marelle its small program.
pub fn supported() -> bool {
    static SUPPORTED: OnceLock<bool> = OnceLock::new();
    *SUPPORTED.get_or_init(|| hydra_home_app::supported() && program().is_some())
}

/// Read from Windows each time: its own settings can choose another app.
pub fn enabled() -> bool {
    home().is_some_and(HomeApp::is_chosen)
}

pub fn title() -> &'static str {
    say(
        "Open Marelle in Windows' Xbox mode (instead of the Xbox app)",
        "Ouvrir Marelle dans le mode Xbox de Windows (à la place de l’application Xbox)",
    )
}

pub fn hint() -> &'static str {
    say(
        "The Xbox mode is Windows' full screen for handhelds. Windows asks for an authorization once: its developer mode is turned on while Marelle is registered, then put back as it was.",
        "Le mode Xbox est le plein écran de Windows pour les consoles portables. Windows demande une autorisation\u{a0}: son mode développeur est activé le temps d’inscrire Marelle, puis remis comme avant.",
    )
}

/// Turns it on or off; Windows may ask for the administrator's prompt.
pub fn set(on: bool) {
    if test_mode::block("the home app of the Xbox mode") || WORKING.swap(true, Ordering::AcqRel) {
        return;
    }
    ui_thread::spawn(
        "home-app",
        move || change(on),
        move |done, cx| {
            WORKING.store(false, Ordering::Release);
            tell(on, done, cx);
            cx.refresh_windows();
        },
    );
}

fn change(on: bool) -> Result<(), Error> {
    let nothing = || Error::Files("no home app here".into());
    let home = home().ok_or_else(nothing)?;
    if !on {
        return home.leave();
    }
    let marelle = std::env::current_exe().map_err(|error| Error::Files(error.to_string()))?;
    home.choose(
        &program().ok_or_else(nothing)?,
        &marelle,
        include_bytes!("../../resources/marelle.png"),
    )
}

fn tell(on: bool, done: Result<(), Error>, cx: &mut App) {
    if let Err(error) = &done {
        eprintln!("home app: {error}");
    }
    let text = match (&done, on) {
        (Ok(()), true) => say(
            "Windows' Xbox mode now opens Marelle",
            "Le mode Xbox de Windows ouvre maintenant Marelle",
        ),
        (Ok(()), false) => say(
            "Windows' Xbox mode opens its own app again",
            "Le mode Xbox de Windows ouvre de nouveau son application",
        ),
        (Err(Error::Refused), _) => say(
            "Not authorized: nothing has changed",
            "Autorisation refusée : rien n’a changé",
        ),
        (Err(_), true) => say(
            "Windows didn't take Marelle for its Xbox mode",
            "Windows n’a pas accepté Marelle pour son mode Xbox",
        ),
        (Err(_), false) => say(
            "Marelle couldn't be removed from the Xbox mode",
            "Impossible de retirer Marelle du mode Xbox",
        ),
    };
    let ok = done.is_ok();
    if crate::big_picture::is_open() {
        use crate::big_picture::components::toast;
        let show = if ok {
            toast::show_success
        } else {
            toast::show_error
        };
        show(text, Default::default(), cx);
    } else if ok {
        crate::components::toast::success(text, cx);
    } else {
        crate::components::toast::error(text, cx);
    }
}
