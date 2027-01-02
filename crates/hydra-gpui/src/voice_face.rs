//! Dev-OS fork: the page to talk with friends, as both modes draw it
//! (services/voice.rs): the call, the rooms of friends, those who could be
//! called, and how the microphone is used.

use std::rc::Rc;
use std::sync::Arc;

use gpui::{
    AnyElement, App, FontWeight, IntoElement, ParentElement, RenderImage, SharedString, Styled,
    div, prelude::*, px,
};
use hydra_core::chat::UserFriend;
use hydra_core::voice::Room;

use crate::bilan_face::{self, Sizes};
use crate::marelle::{self, french, say};
use crate::services::voice::{self, Choice, Face, KEYS, Shown};
use crate::theme::hex;

pub fn title() -> &'static str {
    say("Voice", "Vocal")
}

/// Something to press.
pub struct Act {
    pub id: String,
    pub words: SharedString,
    pub on: bool,
    pub run: Rc<dyn Fn(&mut App)>,
}

impl Act {
    pub fn new(
        id: impl Into<String>,
        words: impl Into<SharedString>,
        on: bool,
        run: impl Fn(&mut App) + 'static,
    ) -> Self {
        Act {
            id: id.into(),
            words: words.into(),
            on,
            run: Rc::new(run),
        }
    }
}

fn act(
    id: impl Into<String>,
    words: impl Into<SharedString>,
    on: bool,
    run: impl Fn(&mut App) + 'static,
) -> Act {
    Act::new(format!("voice-{}", id.into()), words, on, run)
}

/// How a mode draws a player's picture and its buttons.
pub trait Host {
    fn picture(&mut self, url: &str, size: f32) -> Option<Arc<RenderImage>>;
    /// A line of buttons; `name` is its own.
    fn acts(&mut self, name: &str, acts: Vec<Act>) -> AnyElement;
    /// Messages are written in the chat's window; without one, a few are
    /// ready to be sent.
    fn message(&self, friend: &UserFriend) -> Vec<Act>;
}

/// The ready-made messages, for a mode without a chat.
pub fn ready_messages(friend: &UserFriend) -> Vec<Act> {
    crate::chat_window::quick_answers(french())
        .into_iter()
        .take(2)
        .map(|text| {
            let id = friend.id.clone();
            act(format!("say-{text}-{id}"), text, false, move |_| {
                voice::write(&id, text)
            })
        })
        .collect()
}

/// The button that opens the chat's window.
pub fn open_chat(friend: &UserFriend) -> Act {
    let friend = friend.clone();
    act(
        format!("chat-{}", friend.id),
        say("Message", "Écrire"),
        false,
        move |cx| crate::chat_window::open(friend.clone(), cx),
    )
}

fn small(text: impl Into<SharedString>, s: Sizes) -> gpui::Div {
    div()
        .text_size(px(s.small + 1.))
        .line_height(px(s.small + 8.))
        .text_color(hex(marelle::MUTE))
        .child(text.into())
}

fn heading(text: &'static str, s: Sizes) -> gpui::Div {
    marelle::title(text, s.title)
}

fn panel(s: Sizes) -> gpui::Div {
    div()
        .w_full()
        .px(px(s.gap + 2.))
        .py(px(s.gap - 2.))
        .rounded(px(14.))
        .bg(hex(marelle::PANEL))
        .flex()
        .items_center()
        .gap(px(s.gap))
}

fn name(text: &str, s: Sizes) -> gpui::Div {
    div()
        .truncate()
        .text_size(px(s.text))
        .line_height(px(s.text + 7.))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(hex(marelle::INK))
        .child(text.to_string())
}

pub fn page(host: &mut impl Host, s: Sizes) -> gpui::Div {
    let call = voice::call();
    let mut acts = Vec::new();
    match &call {
        Some(call) => {
            acts.push(act(
                "mute",
                if call.muted {
                    say("Microphone off", "Micro coupé")
                } else {
                    say("Turn the microphone off", "Couper le micro")
                },
                call.muted,
                voice::toggle_mute,
            ));
            acts.push(act(
                "hang-up",
                say("Hang up", "Raccrocher"),
                false,
                voice::hang_up,
            ));
        }
        None if voice::possible() => acts.push(act(
            "open",
            say("Open a room", "Ouvrir un salon"),
            false,
            |cx| voice::enter(None, cx),
        )),
        None => {}
    }
    let head = div()
        .w_full()
        .flex()
        .flex_wrap()
        .items_center()
        .justify_between()
        .gap(px(14.))
        .child(marelle::title(title(), 36.))
        .when(!acts.is_empty(), |d| d.child(host.acts("head", acts)));
    let column = div()
        .w_full()
        .flex()
        .flex_col()
        .gap(px(s.gap + 6.))
        .child(head);
    if !voice::possible() {
        return column.child(bilan_face::message(
            say(
                "Talking with friends needs your own server, one they have an account on, up to date: Settings > General > My server.",
                "Pour parler avec vos amis, il faut votre propre serveur, où ils ont un compte, et à jour : Réglages > Général > Mon serveur.",
            ),
            s,
        ));
    }
    let rooms = voice::rooms();
    let column = match &call {
        Some(call) => column.child(talk(host, call, s)),
        None if rooms.is_empty() => column.child(small(
            say(
                "Nobody is talking. Call a friend below, or open a room: your friends see it and come in.",
                "Personne ne parle. Appelez un ami ci-dessous, ou ouvrez un salon : vos amis le voient et vous rejoignent.",
            ),
            s,
        )),
        None => column,
    };
    let rooms: Vec<AnyElement> = rooms.iter().map(|room| one_room(host, room, s)).collect();
    let friends: Vec<AnyElement> = voice::friends()
        .iter()
        .map(|friend| one_friend(host, friend, call.as_ref(), s))
        .collect();
    column
        .children(rooms)
        .child(heading(say("Your friends", "Vos amis"), s))
        .map(|d| {
            if friends.is_empty() {
                d.child(small(
                    say(
                        "No friend on this server yet.",
                        "Pas encore d’ami sur ce serveur.",
                    ),
                    s,
                ))
            } else {
                d.child(div().flex().flex_col().gap(px(8.)).children(friends))
            }
        })
        .child(heading(say("Your microphone", "Votre micro"), s))
        .child(settings(host, s))
}

fn avatar(host: &mut impl Host, url: Option<&str>, size: f32) -> gpui::Div {
    let image = url.and_then(|url| host.picture(url, size));
    marelle::face(image.map(gpui::ImageSource::Render), size)
}

fn talk(host: &mut impl Host, call: &Shown, s: Sizes) -> AnyElement {
    let people: Vec<AnyElement> = call
        .people
        .iter()
        .map(|one| somebody(host, one, s))
        .collect();
    div()
        .flex()
        .flex_col()
        .gap(px(s.gap))
        .when(call.away, |d| {
            d.child(small(
                say("Connecting to the server…", "Connexion au serveur…"),
                s,
            ))
        })
        .children(call.trouble.as_ref().map(|why| {
            let words = say(
                "Your microphone isn’t heard. Check that Windows lets apps use it (Settings > Privacy > Microphone).",
                "Votre micro n’est pas entendu. Vérifiez que Windows laisse les applications s’en servir (Paramètres > Confidentialité > Microphone).",
            );
            div()
                .text_size(px(s.small + 1.))
                .text_color(hex(marelle::CORAL))
                .child(if why.is_empty() {
                    say("No microphone is plugged in.", "Aucun micro n’est branché.").to_string()
                } else {
                    format!("{words} {why}")
                })
        }))
        .child(div().flex().flex_wrap().gap(px(s.gap)).children(people))
        .into_any_element()
}

/// Somebody of the call: the ring is their voice.
fn somebody(host: &mut impl Host, one: &Face, s: Sizes) -> AnyElement {
    let size = s.text * 4.6;
    let line = if one.muted {
        say("Microphone off", "Micro coupé")
    } else if one.talking {
        say("Talking", "Parle")
    } else if one.me {
        say("You", "Vous")
    } else {
        say("Listening", "Écoute")
    };
    let sound = (!one.me).then(|| {
        let (id, volume) = (one.id.clone(), one.volume);
        host.acts(
            &format!("person-{}", one.id),
            vec![act(
                format!("volume-{}", one.id),
                format!("{} {volume} %", say("Sound", "Son")),
                volume != 100,
                move |cx| {
                    let id = id.clone();
                    voice::choose(
                        move |choice| {
                            choice.volumes.insert(id, next_volume(volume));
                        },
                        cx,
                    )
                },
            )],
        )
    });
    div()
        .w(px(size * 2.5))
        .p(px(s.gap))
        .rounded(px(16.))
        .bg(hex(marelle::PANEL))
        .border_3()
        .border_color(if one.talking {
            hex(marelle::CITRON)
        } else {
            hex(marelle::PANEL)
        })
        .flex()
        .flex_col()
        .items_center()
        .gap(px(6.))
        .child(avatar(host, one.picture.as_deref(), size).when(one.muted, |d| d.opacity(0.5)))
        .child(name(&one.name, s).max_w_full())
        .child(small(line, s))
        .children(sound)
        .into_any_element()
}

fn next_volume(volume: u32) -> u32 {
    const STEPS: [u32; 6] = [100, 150, 200, 0, 25, 50];
    let at = STEPS.iter().position(|v| *v == volume).unwrap_or(5);
    STEPS[(at + 1) % STEPS.len()]
}

fn one_room(host: &mut impl Host, room: &Room, s: Sizes) -> AnyElement {
    let faces: Vec<gpui::Div> = room
        .people
        .iter()
        .take(5)
        .map(|one| avatar(host, one.profile_image_url.as_deref(), s.text * 2.4))
        .collect();
    let names: Vec<&str> = room
        .people
        .iter()
        .map(|one| one.display_name.as_str())
        .collect();
    let line = match (room.full, room.invited) {
        (true, _) => say("This room is full", "Ce salon est complet"),
        (_, true) => say("You are called", "On vous appelle"),
        _ => say("Talking now", "En train de parler"),
    };
    let join = (!room.full).then(|| {
        let id = room.id.clone();
        host.acts(
            &format!("room-{}", room.id),
            vec![act(
                format!("join-{}", room.id),
                say("Join", "Rejoindre"),
                room.invited,
                move |cx| voice::enter(Some(id.clone()), cx),
            )],
        )
    });
    panel(s)
        .child(div().flex().gap(px(6.)).children(faces))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .child(name(&names.join(", "), s))
                .child(small(line, s)),
        )
        .children(join)
        .into_any_element()
}

fn one_friend(
    host: &mut impl Host,
    friend: &UserFriend,
    call: Option<&Shown>,
    s: Sizes,
) -> AnyElement {
    let inside = call.is_some_and(|c| c.people.iter().any(|one| one.id == friend.id));
    let called = call.is_some_and(|c| c.called.contains(&friend.id));
    let line: SharedString = if inside {
        say("In the call", "Dans l’appel").into()
    } else if called {
        say("Called", "Appelé").into()
    } else if let Some(game) = friend.current_game.as_ref().filter(|g| !g.title.is_empty()) {
        format!("{} {}", say("Playing", "Joue à"), game.title).into()
    } else if friend.online() {
        say("Online", "En ligne").into()
    } else {
        say("Offline", "Hors ligne").into()
    };
    let mut acts = Vec::new();
    if !inside {
        let id = friend.id.clone();
        acts.push(act(
            format!("call-{id}"),
            if called {
                say("Call again", "Rappeler")
            } else {
                say("Call", "Appeler")
            },
            false,
            move |cx| voice::invite(&id, cx),
        ));
    }
    acts.extend(host.message(friend));
    let acts = host.acts(&format!("friend-{}", friend.id), acts);
    let picture = avatar(host, friend.profile_image_url.as_deref(), s.text * 2.8)
        .when(!friend.online(), |d| d.opacity(0.5));
    panel(s)
        .child(picture)
        .child(
            div()
                .flex_1()
                .min_w_0()
                .child(name(&friend.display_name, s))
                .child(small(line, s)),
        )
        .child(acts)
        .into_any_element()
}

/// The next device: Windows' own choice, then each of them.
fn next_device(devices: &[hydra_voice::Device], now: Option<&str>) -> Option<String> {
    let at = match now {
        None => 0,
        Some(now) => devices
            .iter()
            .position(|d| d.id == now)
            .map_or(devices.len(), |at| at + 1),
    };
    devices.get(at).map(|d| d.id.clone())
}

fn settings(host: &mut impl Host, s: Sizes) -> AnyElement {
    let choice = voice::choice();
    let key_name = |key: i32| {
        KEYS.iter()
            .find(|(code, ..)| *code == key)
            .map_or("?", |(_, en, fr)| say(en, fr))
    };
    let change = |run: fn(&mut Choice)| move |cx: &mut App| voice::choose(run, cx);
    let mut rows = vec![
        (
            say("When I’m heard", "Quand on m’entend"),
            if choice.hold && choice.key == 0 {
                say(
                    "Choose a key below first.",
                    "Choisissez d’abord une touche ci-dessous.",
                )
            } else {
                say(
                    "With a key, nothing else is ever heard.",
                    "Avec une touche, rien d’autre ne s’entend jamais.",
                )
            },
            act(
                "hold",
                if choice.hold {
                    say("While I hold the key", "Quand je tiens la touche")
                } else {
                    say("When I speak", "Quand je parle")
                },
                choice.hold,
                change(|c| c.hold = !c.hold),
            ),
        ),
        (
            say("Key", "Touche"),
            if choice.hold {
                say(
                    "Hold it to talk, also in a game.",
                    "Tenez-la pour parler, même dans un jeu.",
                )
            } else {
                say(
                    "It turns the microphone off and on, also in a game. On the ROG, M1 or M2 can do it too (Settings).",
                    "Elle coupe et rouvre le micro, même dans un jeu. Sur la ROG, M1 ou M2 peuvent aussi le faire (Réglages).",
                )
            },
            act(
                "key",
                key_name(choice.key),
                choice.key != 0,
                change(|c| {
                    let at = KEYS.iter().position(|(code, ..)| *code == c.key);
                    c.key = KEYS[at.map_or(0, |at| (at + 1) % KEYS.len())].0;
                }),
            ),
        ),
        (
            say("Without the noise", "Sans le bruit"),
            say(
                "Takes the fans and the keyboard out.",
                "Retire le ventilateur et le clavier.",
            ),
            act(
                "clean",
                on_off(choice.clean),
                choice.clean,
                change(|c| c.clean = !c.clean),
            ),
        ),
        (
            say("I play on speakers", "Je joue sur haut-parleurs"),
            say(
                "Without headphones: your friends don’t hear themselves come back.",
                "Sans casque : vos amis ne s’entendent pas revenir.",
            ),
            act(
                "speakers",
                on_off(choice.speakers),
                choice.speakers,
                change(|c| c.speakers = !c.speakers),
            ),
        ),
        (
            say("Sound of the others", "Son des autres"),
            say("All of them together.", "Tous ensemble."),
            act(
                "volume",
                format!("{} %", choice.volume),
                choice.volume != 100,
                change(|c| {
                    c.volume = match next_volume(c.volume) {
                        0 => 25,
                        volume => volume,
                    }
                }),
            ),
        ),
    ];
    for microphone in [true, false] {
        let devices = voice::devices(microphone);
        let now = if microphone {
            choice.input.clone()
        } else {
            choice.output.clone()
        };
        let named = now
            .as_ref()
            .and_then(|id| devices.iter().find(|d| d.id == *id))
            .map_or(
                say("Windows’ choice", "Celui de Windows").to_string(),
                |d| d.name.clone(),
            );
        rows.push((
            if microphone {
                say("Microphone", "Micro")
            } else {
                say("Played on", "Écoute sur")
            },
            "",
            act(
                if microphone { "input" } else { "output" },
                named,
                now.is_some(),
                move |cx| {
                    let next = next_device(&voice::devices(microphone), now.as_deref());
                    voice::choose(
                        move |c| {
                            if microphone {
                                c.input = next;
                            } else {
                                c.output = next;
                            }
                        },
                        cx,
                    );
                },
            ),
        ));
    }
    let rows: Vec<AnyElement> = rows
        .into_iter()
        .map(|(title, line, one)| {
            let button = host.acts(&one.id.clone(), vec![one]);
            panel(s)
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .child(name(title, s))
                        .when(!line.is_empty(), |d| d.child(small(line, s))),
                )
                .child(button)
                .into_any_element()
        })
        .collect();
    div()
        .flex()
        .flex_col()
        .gap(px(8.))
        .children(rows)
        .into_any_element()
}

fn on_off(on: bool) -> &'static str {
    if on {
        say("On", "Activé")
    } else {
        say("Off", "Désactivé")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_devices_go_round() {
        let device = |id: &str| hydra_voice::Device {
            id: id.into(),
            name: id.into(),
        };
        let all = [device("a"), device("b")];
        let first = next_device(&all, None);
        assert_eq!(first.as_deref(), Some("a"));
        assert_eq!(next_device(&all, Some("a")).as_deref(), Some("b"));
        assert_eq!(next_device(&all, Some("b")), None);
        // one that was unplugged
        assert_eq!(next_device(&all, Some("c")), None);
        assert_eq!(next_device(&[], None), None);
    }

    #[test]
    fn the_volumes_go_round() {
        let mut volume = 100;
        for _ in 0..6 {
            volume = next_volume(volume);
        }
        assert_eq!(volume, 100);
        assert_eq!(next_volume(73), 100);
    }
}
