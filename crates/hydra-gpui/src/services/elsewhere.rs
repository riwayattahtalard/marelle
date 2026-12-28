//! Dev-OS fork: what can be done with a game that isn't on this computer:
//! play it from a PC that has it, or install it from its store.

use gpui::App;
use hydra_core::library::LibraryGame;

use hydra_core::library_stores::Store;

use super::{gog, pc_stores, streaming};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Offer {
    /// Moonlight's PC, and the game's name there
    Stream(String, String),
    Gog(String),
    /// Another store, and the game's page there
    Store(Store, String),
}

/// Streaming first: it plays at once.
pub fn offers(game: &LibraryGame) -> Vec<Offer> {
    let mut offers: Vec<Offer> = streaming::offers(game.title())
        .into_iter()
        .map(|(host, app)| Offer::Stream(host, app))
        .collect();
    if !game.is_playable()
        && let Some(id) = gog::id_of(game)
    {
        offers.push(Offer::Gog(id.to_string()));
    }
    if !game.is_playable()
        && let Some((store, page)) = pc_stores::page_of(game)
    {
        offers.push(Offer::Store(store, page));
    }
    offers
}

impl Offer {
    pub fn label(&self) -> String {
        match self {
            Offer::Stream(host, _) => streaming::play_label(host),
            Offer::Gog(_) => gog::install_label().into(),
            Offer::Store(store, _) => pc_stores::install_label(*store),
        }
    }

    /// The main window's icon and Big Picture's.
    pub fn icons(&self) -> (&'static str, &'static str) {
        match self {
            Offer::Stream(..) => ("device-desktop", "monitor"),
            Offer::Gog(_) | Offer::Store(..) => ("download", "download-simple"),
        }
    }

    pub fn take(self, cx: &mut App) {
        match self {
            Offer::Stream(host, app) => streaming::play(host, app, cx),
            Offer::Gog(id) => gog::install(id),
            Offer::Store(_, page) => pc_stores::install(page),
        }
    }
}
