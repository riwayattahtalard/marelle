//! Dev-OS fork: the note of a game in Big Picture (`/note/<shop>/<id>`), from
//! the game's menu. What is typed is kept when the page is left, as on paper.

use gpui::{
    AnyElement, App, FontWeight, InteractiveElement, IntoElement, ParentElement, ScrollHandle,
    SharedString, StatefulInteractiveElement, Styled, Window, div, prelude::*, px,
};
use gpui_elements::editable_text::text_area;
use hydra_bp_nav::layout::NOTE_PAGE_REGION_ID;
use hydra_core::library::LibraryGame;

use crate::big_picture::components::button::Button;
use crate::big_picture::components::filter_panel::ring;
use crate::big_picture::components::input::InputState;
use crate::big_picture::components::virtual_keyboard;
use crate::big_picture::nav::{
    self, Handler,
    elements::{FocusItem, Group},
};
use crate::big_picture::theme;
use crate::bilan_face::{self, BIG_PICTURE};
use crate::components::input_viewport::boxed_area_viewport;
use crate::marelle::{self, say};
use crate::services::game_notes;
use crate::theme::{hex, hsla};

const FIELD_ID: &str = "note-text";
const SAVE_ID: &str = "note-save";
const HEIGHT: f32 = 250.;

/// The game whose note is open, with the note as it was found.
struct Open {
    game: LibraryGame,
    was: String,
}

pub struct NotePage {
    input: InputState,
    scroll: ScrollHandle,
    open: Option<Open>,
    typing: bool,
}

impl NotePage {
    pub fn new(cx: &mut App) -> Self {
        let input = InputState::new_in(cx);
        {
            let mut info = input.info_mut();
            info.focus_item = Some(FIELD_ID.into());
            info.max_length = Some(hydra_core::game_notes::MAX_LENGTH);
            // Enter starts a new line
            info.rich = true;
        }
        Self {
            input,
            scroll: ScrollHandle::new(),
            open: None,
            typing: false,
        }
    }

    /// The page was left: what was typed is kept.
    pub fn left(&mut self, cx: &mut App) {
        self.keep(cx);
        self.open = None;
    }

    fn keep(&mut self, cx: &mut App) {
        let Some(open) = &mut self.open else { return };
        let text = self.input.value(cx);
        if text.trim() != open.was.trim() {
            open.was = text.clone();
            game_notes::save(&open.game, text, cx);
        }
    }

    pub fn render(
        &mut self,
        shop: &str,
        object_id: &str,
        window: &mut Window,
        cx: &mut App,
    ) -> AnyElement {
        let group = crate::app::find_library_game(shop, object_id);
        if let Some(group) = &group
            && !self
                .open
                .as_ref()
                .is_some_and(|open| open.game.id() == group.game.id())
        {
            self.left(cx);
            let was = game_notes::of(&group.game);
            self.input.set_value(&was, cx);
            self.open = Some(Open {
                game: group.game.clone(),
                was,
            });
        }
        let focus = &self.input.focus;
        let typing = focus.is_focused(window) || virtual_keyboard::is_target(focus);
        if std::mem::replace(&mut self.typing, typing) && !typing {
            self.keep(cx);
        }
        let title = group
            .as_ref()
            .map(|g| g.game.title().to_string())
            .unwrap_or_default();
        Group::vertical(NOTE_PAGE_REGION_ID)
            .scope(|| {
                let body = match &group {
                    None => bilan_face::message(
                        say(
                            "This game isn’t in the library.",
                            "Ce jeu n’est pas dans la bibliothèque.",
                        ),
                        BIG_PICTURE,
                    ),
                    Some(_) => div()
                        .flex()
                        .flex_col()
                        .gap(px(18.))
                        .child(self.field())
                        .child(
                            div().flex().child(
                                Button::new(SAVE_ID, say("Save", "Enregistrer"))
                                    .on_click(Handler::new(|_, cx| {
                                        crate::big_picture::go_back(cx);
                                    }))
                                    .render(window),
                            ),
                        )
                        .into_any_element(),
                };
                div()
                    .size_full()
                    .px(px(theme::spacing(16.)))
                    .pt(px(16.))
                    .flex()
                    .flex_col()
                    .gap(px(18.))
                    .child(marelle::title(title, 36.).truncate())
                    .child(
                        div()
                            .text_size(px(BIG_PICTURE.small + 1.))
                            .text_color(hex(marelle::MUTE))
                            .child(say(
                                "Your note is shown on the game’s page and in the overlay while you play.",
                                "La note s’affiche sur la page du jeu et dans l’overlay pendant la partie.",
                            )),
                    )
                    .child(body)
                    .into_any_element()
            })
            .into_any_element()
    }

    fn field(&self) -> AnyElement {
        let focus = self.input.focus.clone();
        let lit = nav::is_focus_visible(FIELD_ID) || self.typing;
        let open = Handler::new(move |window, cx| {
            focus.focus(window, cx);
            virtual_keyboard::request_open(focus.downgrade(), window);
        });
        let text = text_area("note-area")
            .state(self.input.text.downgrade())
            .placeholder(SharedString::from(game_notes::placeholder()))
            .placeholder_color(hsla(hex(marelle::MUTE)))
            .caret_color(hsla(hex(marelle::CITRON)))
            .caret_w(px(2.))
            .grayscale_text()
            .w_full()
            .min_h(px(HEIGHT - 44.))
            .text_size(px(18.))
            .line_height(px(27.))
            .font_weight(FontWeight::MEDIUM)
            .text_color(hex(marelle::INK));
        let panel = div()
            .id("note-panel")
            .relative()
            .rounded(px(18.))
            .bg(hex(marelle::SINK))
            .child(
                div()
                    .id("note-scroll")
                    .h(px(HEIGHT))
                    .overflow_y_scroll()
                    .track_scroll(&self.scroll)
                    .p(px(22.))
                    .cursor_text()
                    .child(boxed_area_viewport(
                        text,
                        &self.input.text,
                        &self.scroll,
                        px(22.),
                    )),
            )
            .when(lit, |d| d.child(ring(18.)));
        FocusItem::new(FIELD_ID)
            .label(game_notes::label().to_string())
            .primary(open.clone())
            .on_click(open)
            .wrap(panel)
            .into_any_element()
    }
}
