//! Dev-OS fork: the 4.x "Updates & diagnostics" tools in General settings:
//! the logs folder and a diagnostic summary copied to the clipboard.

use gpui::{
    AnyElement, Context, IntoElement, ParentElement, StatefulInteractiveElement, Styled, div, px,
};

use super::SettingsPage;
use crate::components::{ButtonTheme, button};

fn t(en: &'static str, fr: &'static str) -> &'static str {
    if crate::app::i18n().language().starts_with("fr") {
        fr
    } else {
        en
    }
}

/// The diagnostic summary: versions, system, folders and the fork's state.
fn summary() -> String {
    let catalog = hydra_recomp::fetch::shared()
        .map(|(c, _)| c.items.len().to_string())
        .unwrap_or_else(|| "-".into());
    let installs = crate::app::db()
        .entries::<String>(hydra_db::keys::RECOMPILATION_INSTALLS)
        .map(|e| e.len())
        .unwrap_or(0);
    [
        format!("Marelle {} (Dev-OS)", env!("CARGO_PKG_VERSION")),
        format!("OS: {} {}", std::env::consts::OS, std::env::consts::ARCH),
        format!(
            "Logs: {}",
            hydra_core::logger::logs_dir()
                .map(|d| d.display().to_string())
                .unwrap_or_default()
        ),
        format!(
            "ROG Ally M1/M2: {}",
            hydra_capture::screenshot_input::has_ally_back_buttons()
        ),
        format!("Recomp catalog: {catalog} ports"),
        format!("Recomp installs: {installs}"),
    ]
    .join("\n")
}

impl SettingsPage {
    pub(super) fn diagnostics_section(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let fps = crate::game_overlay::fps_counter::enabled();
        div()
            .flex()
            .flex_col()
            .gap(px(12.))
            .child(
                super::look::checkbox(
                    "settings-fps-counter",
                    fps,
                    t(
                        "Show an FPS counter in games (top left)",
                        "Afficher un compteur de FPS en jeu (en haut à gauche)",
                    ),
                    false,
                )
                .on_click(cx.listener(move |_, _, _, cx| {
                    let mut patch = serde_json::Map::new();
                    patch.insert(
                        crate::game_overlay::fps_counter::PREF.into(),
                        serde_json::Value::Bool(!fps),
                    );
                    crate::services::prefs::update(patch, cx);
                    cx.notify();
                })),
            )
            .child({
                let oled = crate::oled_theme::enabled();
                super::look::checkbox(
                    "settings-oled-theme",
                    oled,
                    t(
                        "OLED theme (true black, saves battery on handhelds)",
                        "Thème OLED (noir pur, économise la batterie sur console portable)",
                    ),
                    false,
                )
                .on_click(cx.listener(move |_, _, window, cx| {
                    crate::oled_theme::set(!oled);
                    let mut patch = serde_json::Map::new();
                    patch.insert(
                        crate::oled_theme::PREF.into(),
                        serde_json::Value::Bool(!oled),
                    );
                    crate::services::prefs::update(patch, cx);
                    window.refresh();
                    cx.notify();
                }))
            })
            .children((!crate::services::run_as_admin::is_elevated()).then(|| {
                div().flex().child(
                    super::ally_back_buttons::value_button(
                        "settings-restart-as-admin".into(),
                        t(
                            "Restart as administrator, this time only (overlay and FPS counter in games that run as admin)",
                            "Relancer en administrateur, cette fois seulement (overlay et compteur FPS dans les jeux lancés en admin)",
                        ),
                    )
                    .on_click(cx.listener(|_, _, _, cx| {
                        crate::services::run_as_admin::restart(cx);
                    })),
                )
            }))
            .child({
                use crate::services::break_reminder as pause;
                let minutes = pause::minutes();
                div()
                    .flex()
                    .items_center()
                    .gap(px(12.))
                    .child(pause::title())
                    .child(
                        super::ally_back_buttons::value_button(
                            "settings-break-reminder".into(),
                            pause::label(minutes),
                        )
                        .on_click(cx.listener(
                            move |_, _, _, cx| {
                                pause::set(pause::next(minutes), cx);
                                cx.notify();
                            },
                        )),
                    )
            })
            .child(self.diagnostics_buttons())
            .into_any_element()
    }

    fn diagnostics_buttons(&self) -> gpui::Div {
        div()
            .flex()
            .flex_wrap()
            .gap(px(8.))
            .child(
                button("settings-open-logs", ButtonTheme::Outline)
                    .label(t("Open the logs folder", "Ouvrir le dossier des logs"))
                    .on_click(|_, _, _| {
                        if let Some(dir) = hydra_core::logger::logs_dir() {
                            crate::game::options::reveal(dir);
                        }
                    }),
            )
            .child(
                button("settings-copy-diagnostics", ButtonTheme::Outline)
                    .label(t("Copy the diagnostic", "Copier le diagnostic"))
                    .on_click(|_, _, cx| {
                        cx.write_to_clipboard(gpui::ClipboardItem::new_string(summary()));
                        crate::components::toast::success(
                            t(
                                "Diagnostic copied",
                                "Diagnostic copié dans le presse-papiers",
                            ),
                            cx,
                        );
                    }),
            )
    }
}
