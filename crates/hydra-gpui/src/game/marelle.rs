//! Dev-OS fork: Marelle's game page: the art in a rounded panel with what
//! the game is, its name and its actions at the bottom left, and the
//! player's own figures at the top of the side column.

use gpui::{
    AnyElement, FontWeight, IntoElement, ParentElement, SharedString, Styled, div, prelude::*, px,
    relative,
};

use super::GamePage;
use crate::marelle::{self, Kind};
use crate::theme::hex;

/// Whether the page wears Marelle's layout (a custom CSS theme keeps
/// upstream's).
pub(super) fn on() -> bool {
    crate::custom_theme::current().is_none()
}

/// The hero panel's corners.
pub(super) const RADIUS: f32 = 22.;

/// What the game is and where it comes from.
pub(super) fn tags(shop: &str, object_id: &str, store: Option<&'static str>) -> gpui::Div {
    let kind = Kind::of(shop, object_id);
    let from = match shop {
        _ if store.is_some() => store,
        "steam" => Some("Steam"),
        "epic" => Some("Epic Games"),
        _ => None,
    };
    div()
        .flex()
        .gap(px(6.))
        .child(marelle::tag(
            kind.label(),
            kind.color(),
            hex(marelle::ON_ACCENT),
            12.,
        ))
        .children(from.map(|from| marelle::tag(from, hex(marelle::SINK), hex(marelle::INK), 12.)))
}

/// A card of the side column: label and value rows.
fn card(rows: Vec<(SharedString, SharedString)>) -> AnyElement {
    let last = rows.len().saturating_sub(1);
    div()
        .flex()
        .flex_col()
        .px(px(20.))
        .py(px(8.))
        .rounded(px(18.))
        .bg(hex(marelle::PANEL))
        .text_size(px(14.))
        .line_height(relative(1.3))
        .children(rows.into_iter().enumerate().map(|(i, (label, value))| {
            div()
                .flex()
                .items_start()
                .justify_between()
                .gap(px(16.))
                .py(px(10.))
                .when(i < last, |d| {
                    d.border_b_1().border_color(hex(marelle::RAISED))
                })
                .child(
                    div()
                        .flex_none()
                        .text_color(hex(marelle::MUTE))
                        .child(label),
                )
                .child(
                    div()
                        .min_w_0()
                        .text_right()
                        .font_weight(FontWeight::BOLD)
                        .text_color(hex(marelle::INK))
                        .child(value),
                )
        }))
        .into_any_element()
}

impl GamePage {
    /// "Follow the price" (services/wishes.rs), for a game of Steam.
    pub(super) fn wish_button(&self, border: gpui::Rgba) -> Option<AnyElement> {
        use crate::services::wishes;
        use gpui::StatefulInteractiveElement;
        let (shop, id) = (self.route.shop.clone(), self.route.object_id.clone());
        if !wishes::offered(&shop, &id) {
            return None;
        }
        let title = self.route.title.clone();
        Some(
            super::widgets::outline_button_in(
                crate::custom_theme::slot::HERO_PANEL_ACTION,
                "hero-wish",
                Some("bell"),
                Some(wishes::button_label(&shop, &id).into()),
                border,
                true,
            )
            .on_click(move |_, _, cx| wishes::toggle(&shop, &id, &title, cx))
            .into_any_element(),
        )
    }

    /// The player's figures, then who made the game and when.
    pub(super) fn marelle_facts(&self, running: bool) -> Option<AnyElement> {
        let mut rows: Vec<(SharedString, SharedString)> = Vec::new();
        if let Some(wish) = crate::services::wishes::of(&self.route.shop, &self.route.object_id) {
            rows.push((
                marelle::say("Price", "Prix").into(),
                wish.price_words().into(),
            ));
        }
        if let Some(entry) = &self.entry {
            let played = entry.game.displayed_play_time();
            rows.push((
                marelle::say("Playtime", "Temps de jeu").into(),
                if played > 0. {
                    marelle::hours(played).into()
                } else {
                    marelle::say("Not played yet", "Pas encore joué").into()
                },
            ));
            if let Some(status) = hydra_core::play_status::of(&entry.game) {
                rows.push((
                    marelle::say("Status", "Statut").into(),
                    crate::services::play_status::label(status).into(),
                ));
            }
            if let Some(note) =
                crate::services::game_notes::short(&crate::services::game_notes::of(&entry.game))
            {
                rows.push((crate::services::game_notes::label().into(), note.into()));
            }
            if let Some((label, pcs)) = crate::services::remote_control::elsewhere_row(&entry.game)
            {
                rows.push((label.into(), pcs.into()));
            }
            if let Some((label, time)) = crate::services::battery::row(&entry.game) {
                rows.push((label.into(), time.into()));
            }
            if running {
                rows.push((
                    marelle::say("Right now", "En ce moment").into(),
                    crate::services::game_pause::now_words(&entry.game).into(),
                ));
            } else if let Some(at) = marelle::last_played_ms(&entry.game) {
                rows.push((
                    marelle::say("Last played", "Dernière partie").into(),
                    marelle::when_played(at).into(),
                ));
            }
        }
        if let Some(list) = self.achievements.as_ref().filter(|list| !list.is_empty()) {
            let done = list.iter().filter(|a| a.unlocked).count();
            rows.push((
                marelle::say("Achievements", "Succès").into(),
                format!("{done} {} {}", marelle::say("of", "sur"), list.len()).into(),
            ));
        }
        let story = self
            .hltb
            .as_ref()
            .and_then(|list| list.first())
            .and_then(|first| first.duration.split(' ').next())
            .filter(|n| !n.is_empty() && *n != "--")
            .map(|n| format!("{n} h"));
        if let Some(story) = story {
            rows.push((
                marelle::say("Main story", "Histoire principale").into(),
                story.into(),
            ));
        }
        if !self.release_date.is_empty() {
            rows.push((
                marelle::say("Released", "Sortie").into(),
                self.release_date.clone(),
            ));
        }
        if !self.publisher.is_empty() {
            rows.push((
                marelle::say("Publisher", "Éditeur").into(),
                self.publisher.clone(),
            ));
        }
        (!rows.is_empty()).then(|| card(rows))
    }
}
