//! Dev-OS fork: "Phone" in General settings: a code that brings a phone in,
//! the phones of the account, and which of them may ask this PC to do things.

use std::cell::RefCell;
use std::rc::Rc;
use std::time::{Duration, Instant};

use gpui::{
    AnyElement, App, Context, IntoElement, ParentElement, SharedString, Styled, div, point,
    prelude::*, px, size,
};
use qrcodegen::{QrCode, QrCodeEcc};

use super::look::checkbox;
use super::{Group, SettingsPage, group};
use crate::app::tr;
use crate::components::modal::{self, Confirm};
use crate::components::{ButtonTheme, button, toast};
use crate::marelle::{self, say};
use crate::services::remote_control as remote;
use crate::services::shared_settings;
use crate::theme::{self, hex};

/// As long as the server takes the code.
const GOOD_FOR: Duration = Duration::from_secs(120);
const CODE_SIZE: f32 = 220.;
/// The white a camera needs around the squares.
const MARGIN: i32 = 4;

thread_local! {
    static CODE: RefCell<Option<(Rc<QrCode>, Instant)>> = const { RefCell::new(None) };
    static LOOKED: RefCell<Option<Instant>> = const { RefCell::new(None) };
}

/// A phone read the code: it is used up.
pub fn paired(cx: &mut App) {
    CODE.with(|code| code.borrow_mut().take());
    toast::success(
        say("Your phone is connected", "Votre téléphone est connecté"),
        cx,
    );
}

fn show_code(cx: &mut App) {
    remote::pairing(|text, cx| {
        let code = text.and_then(|text| QrCode::encode_text(&text, QrCodeEcc::Medium).ok());
        let Some(code) = code else {
            toast::error(
                say(
                    "The server gave no code. Is it up to date?",
                    "Le serveur n'a pas donné de code. Est-il à jour ?",
                ),
                cx,
            );
            return;
        };
        CODE.with(|kept| *kept.borrow_mut() = Some((Rc::new(code), Instant::now())));
        cx.refresh_windows();
        cx.spawn(async move |cx| {
            cx.background_executor().timer(GOOD_FOR).await;
            cx.update(|cx| cx.refresh_windows());
        })
        .detach();
    });
    let _ = cx;
}

fn code() -> Option<Rc<QrCode>> {
    CODE.with(|kept| {
        let mut kept = kept.borrow_mut();
        if kept
            .as_ref()
            .is_some_and(|(_, at)| at.elapsed() >= GOOD_FOR)
        {
            *kept = None;
        }
        kept.as_ref().map(|(code, _)| code.clone())
    })
}

fn drawn(code: Rc<QrCode>) -> AnyElement {
    div()
        .flex_none()
        .size(px(CODE_SIZE))
        .rounded(px(13.))
        .overflow_hidden()
        .bg(hex(0xffffff))
        .child(
            gpui::canvas(
                |_, _, _| {},
                move |bounds, (), window, _| {
                    let count = code.size() + 2 * MARGIN;
                    let side = bounds.size.width / count as f32;
                    for y in 0..code.size() {
                        for x in 0..code.size() {
                            if code.get_module(x, y) {
                                let at = point(
                                    bounds.origin.x + side * (x + MARGIN) as f32,
                                    bounds.origin.y + side * (y + MARGIN) as f32,
                                );
                                // a hair wider: no light line between two squares
                                let square =
                                    gpui::Bounds::new(at, size(side + px(0.3), side + px(0.3)));
                                window.paint_quad(
                                    gpui::PaintQuad::new(square).background(hex(0x000000)),
                                );
                            }
                        }
                    }
                },
            )
            .size_full(),
        )
        .into_any_element()
}

fn ask_remove(id: String, name: &str, cx: &mut App) {
    let confirm = Confirm::new(
        SharedString::from(say("Sign {name} out?", "Déconnecter {name} ?").replace("{name}", name)),
        SharedString::from(say(
            "The phone leaves your account and can no longer ask this PC anything. What it kept stays on it until it is opened again.",
            "Le téléphone quitte votre compte et ne peut plus rien demander à ce PC. Ce qu'il a gardé y reste jusqu'à sa prochaine ouverture.",
        )),
        SharedString::from(say("Sign out", "Déconnecter")),
        tr("settings.cancel"),
        true,
        move |_, cx| remote::remove(id.clone(), cx),
    );
    modal::confirm(confirm, cx);
}

impl SettingsPage {
    /// Nothing without a server a phone can reach.
    pub(super) fn phones_section(&self, _: &mut Context<Self>) -> Option<Group> {
        if !remote::possible() {
            return None;
        }
        let old = LOOKED.with(|at| {
            let mut at = at.borrow_mut();
            let old = at.is_none_or(|at| at.elapsed() > Duration::from_secs(30));
            if old {
                *at = Some(Instant::now());
            }
            old
        });
        if old {
            remote::refresh_devices();
        }
        let choice = remote::choice();
        let on = choice.on;
        let muted = |text: &'static str| div().text_color(hex(theme::MUTED)).child(text);
        let rows = remote::phones().into_iter().map(|phone| {
            let allowed = choice.phones.contains(&phone.id);
            let (id, name) = (phone.id.clone(), phone.name.clone());
            let removed = phone.id.clone();
            // the switch takes a line of its own: a phone's name can be long
            div()
                .flex()
                .flex_col()
                .gap(px(10.))
                .px(px(16.))
                .py(px(12.))
                .rounded(px(13.))
                .bg(hex(marelle::GROUND))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(16.))
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .child(
                                    div()
                                        .truncate()
                                        .text_color(hex(marelle::INK))
                                        .child(phone.name),
                                )
                                .child(muted(if phone.web {
                                    say("In its browser", "Dans son navigateur")
                                } else if phone.online {
                                    say("Open now", "Ouvert en ce moment")
                                } else {
                                    say("Not open", "Fermé")
                                })),
                        )
                        .child(
                            button(
                                SharedString::from(format!("phone-remove-{removed}")),
                                ButtonTheme::Outline,
                            )
                            .label(say("Sign out", "Déconnecter"))
                            .on_click(move |_, _, cx| ask_remove(removed.clone(), &name, cx)),
                        ),
                )
                .child(
                    checkbox(
                        SharedString::from(format!("phone-allowed-{id}")),
                        allowed,
                        say("May control this PC", "Peut piloter ce PC"),
                        !on,
                    )
                    .when(on, |d| {
                        d.on_click(move |_, _, cx| {
                            remote::choose(|choice| choice.allow(&id, !allowed), cx)
                        })
                    }),
                )
        });
        let shown = code();
        Some(
            group(say("Phone and other PCs", "Téléphone et autres PC").into())
                .child(muted(say(
                    "With Marelle on your phone, start this PC's games, have it download others, follow its downloads and update your ports from the sofa.",
                    "Avec Marelle sur votre téléphone, lancez les jeux de ce PC, faites-lui en télécharger d’autres, suivez ses téléchargements et mettez vos ports à jour depuis le canapé.",
                )))
                .child(
                    checkbox(
                        "remote-control-on",
                        on,
                        say(
                            "Let the phones chosen below control this PC",
                            "Laisser les téléphones choisis ci-dessous piloter ce PC",
                        ),
                        false,
                    )
                    .on_click(move |_, _, cx| remote::choose(|choice| choice.on = !on, cx)),
                )
                .children(rows)
                .child(
                    checkbox(
                        "remote-control-power",
                        choice.power,
                        say(
                            "They may also put this PC to sleep, turn it off and turn it on",
                            "Ils peuvent aussi mettre ce PC en veille, l'éteindre et l'allumer",
                        ),
                        !on,
                    )
                    .when(on, |d| {
                        d.on_click(move |_, _, cx| {
                            remote::choose(|choice| choice.power = !choice.power, cx)
                        })
                    }),
                )
                .when(on && choice.power, |d| {
                    d.child(muted(say(
                        "Turning it on works best by network cable, and has to be allowed in the PC's BIOS (\"Wake on LAN\"). Your server sends the signal, so it must stay on.",
                        "L'allumer marche surtout avec un câble réseau, et doit être permis dans le BIOS du PC (« Wake on LAN »). C'est votre serveur qui envoie le signal : il doit rester allumé.",
                    )))
                })
                .child(
                    checkbox(
                        "remote-control-share",
                        !choice.hide_games,
                        say(
                            "Show my other PCs which games are installed here",
                            "Montrer à mes autres PC les jeux installés ici",
                        ),
                        false,
                    )
                    .on_click(move |_, _, cx| {
                        remote::choose(|choice| choice.hide_games = !choice.hide_games, cx)
                    }),
                )
                .child(
                    checkbox(
                        "remote-control-pcs",
                        choice.pcs,
                        say(
                            "Let my other PCs copy the games installed here, and install ports",
                            "Laisser mes autres PC copier les jeux installés ici, et installer des ports sur ce PC",
                        ),
                        false,
                    )
                    .on_click(move |_, _, cx| {
                        let on = !remote::choice().pcs;
                        remote::choose(|choice| choice.pcs = on, cx);
                        if on && !hydra_core::test_mode::block("the door of the copies") {
                            hydra_downloads::home_copy::knock();
                        }
                    }),
                )
                .when(choice.pcs, |d| {
                    d.child(muted(say(
                        "A game goes from one PC to the other over your home network, without downloading it again. If Windows asks about the network, accept for private networks. The games of Steam, Epic, GOG, Xbox and the like stay with their store.",
                        "Un jeu passe d'un PC à l'autre par le réseau de la maison, sans le retélécharger. Si Windows pose une question sur le réseau, acceptez pour les réseaux privés. Les jeux de Steam, Epic, GOG, Xbox et autres restent à leur boutique.",
                    )))
                })
                .child(
                    checkbox(
                        "shared-settings",
                        shared_settings::on(),
                        say(
                            "Keep the same settings on all my PCs",
                            "Garder les mêmes réglages sur tous mes PC",
                        ),
                        false,
                    )
                    .on_click(|_, _, cx| {
                        shared_settings::set(!shared_settings::on());
                        cx.refresh_windows();
                    }),
                )
                .child(muted(say(
                    "Language, notifications, library, break reminder. Folders, screen, power, controllers and startup stay each PC's own.",
                    "Langue, notifications, bibliothèque, rappel de pause. Les dossiers, l'écran, la puissance, les manettes et le démarrage restent propres à chaque PC.",
                )))
                .children(self.phone_addresses().map(|address| {
                    let words = if marelle::french() {
                        format!(
                            "Sans l'application, sur un iPhone par exemple : ouvrez cette adresse dans son navigateur, puis « Mon PC ». Le téléphone apparaît ici : cochez-le. Son adresse : {address}."
                        )
                    } else {
                        format!(
                            "Without the app, on an iPhone for example: open this address in its browser, then \"My PC\". The phone shows here: tick it. Its address: {address}."
                        )
                    };
                    div().text_color(hex(theme::MUTED)).child(words)
                }))
                .child(match shown {
                    Some(code) => div()
                        .flex()
                        .items_center()
                        .gap(px(20.))
                        .child(drawn(code))
                        .child(div().flex_1().min_w_0().child(muted(say(
                            "In Marelle on the phone, press \"Scan the code of my PC\". It works once, for two minutes. That phone is signed in to your account and may control this PC: show the code to nobody else.",
                            "Dans Marelle sur le téléphone, touchez « Scanner le code de mon PC ». Il sert une fois, pendant deux minutes. Ce téléphone est alors connecté à votre compte et peut piloter ce PC : ne montrez le code à personne d'autre.",
                        ))))
                        .into_any_element(),
                    None => div()
                        .flex()
                        .child(
                            button("phone-pair", ButtonTheme::Outline)
                                .label(say("Connect a phone", "Associer un téléphone"))
                                .on_click(|_, _, cx| show_code(cx)),
                        )
                        .into_any_element(),
                }),
        )
    }
}
