//! Dev-OS fork: ready-made answers over the composer, the same as on the
//! phone's page (`server/src/routes/phone-friends.ts`): one click sends. They
//! step aside as soon as something is being written.

use std::time::Instant;

use gpui::{AnyElement, Context, IntoElement, ParentElement, Styled, div, px};
use hydra_core::chat;

use super::ChatWindow;
use super::composer::now_iso;
use crate::components::{ButtonTheme, button};
use crate::marelle::french;

pub const fn answers(french: bool) -> [&'static str; 4] {
    if french {
        ["J'arrive", "Dans 10 min", "Pas ce soir", "On joue ?"]
    } else {
        ["On my way", "In 10 min", "Not tonight", "Shall we play?"]
    }
}

impl ChatWindow {
    pub(super) fn quick_replies(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let c = self.active_conversation()?;
        if !c.can_send
            || !c.draft.is_empty()
            || !c.draft_images.is_empty()
            || c.reply_to_seq.is_some()
            || self
                .active
                .as_deref()
                .is_none_or(chat::is_support_friend_id)
        {
            return None;
        }
        let words = answers(french()).into_iter().enumerate();
        Some(
            div()
                .flex()
                .flex_wrap()
                .gap(px(8.))
                .px(px(16.))
                .pt(px(8.))
                .children(words.map(|(at, text)| {
                    button(("quick-reply", at), ButtonTheme::Outline)
                        .label(text)
                        .on_click(cx.listener(move |w, _, _, cx| w.send_quick(text, cx)))
                }))
                .into_any_element(),
        )
    }

    fn send_quick(&mut self, text: &str, cx: &mut Context<Self>) {
        if self.is_cooling_down() {
            self.reject_send(cx);
            return;
        }
        let Some(friend_id) = self.active.clone() else {
            return;
        };
        let nonce = uuid::Uuid::new_v4().to_string();
        let pending = chat::create_pending_message(text, &nonce, Some(now_iso()), None, Vec::new());
        self.entering.insert(pending.id.clone(), Instant::now());
        self.update_conversation(&friend_id, |c| c.messages.push(pending));
        self.new_since = None;
        self.stick_bottom = true;
        cx.notify();
        self.deliver(&friend_id, text, &nonce, None, cx);
    }
}
