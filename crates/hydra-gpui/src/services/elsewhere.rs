//! Dev-OS fork: what can be done with a game that isn't on this computer:
//! play it from a PC that has it, or install it from its store.

use gpui::App;
use hydra_core::library::LibraryGame;

use hydra_core::library_stores::Store;

use crate::marelle::say;

use hydra_core::remote_control::{Device, Game};

use super::{gog, pc_copy, pc_stores, remote_control, streaming};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Offer {
    /// Moonlight's PC, and the game's name there
    Stream(String, String),
    Gog(String),
    /// Another store, and the game's page there
    Store(Store, String),
    /// Copied from another PC of the player
    Copy(Device, Game, String),
    /// It is coming: how far it is
    Copying(String, String),
    /// What a stopped copy left can go
    DropCopy(String),
    /// A port, installed on another PC from here
    Install(Device, Game, String),
}

/// What the player's other PCs can do with a game or a port.
pub fn from_pcs(shop: &str, object_id: &str, title: &str, playable: bool) -> Vec<Offer> {
    let game = Game {
        shop: shop.into(),
        object_id: object_id.into(),
    };
    let key = game.key();
    if let Some(label) = pc_copy::progress_label(&key) {
        return vec![Offer::Copying(key, label)];
    }
    let mut offers = Vec::new();
    let pcs: Vec<Device> = remote_control::other_pcs();
    if !playable {
        for pc in pcs.iter().filter(|pc| pc.lent.contains(&key)) {
            offers.push(Offer::Copy(pc.clone(), game.clone(), title.into()));
        }
        if pc_copy::begun(&key) {
            offers.push(Offer::DropCopy(key.clone()));
        }
    }
    if shop == "launchbox" && object_id.starts_with(hydra_recomp::OBJECT_ID_PREFIX) {
        for pc in pcs
            .iter()
            .filter(|pc| pc.pcs && !pc.installed.contains_key(&key))
        {
            offers.push(Offer::Install(pc.clone(), game.clone(), title.into()));
        }
    }
    offers
}

/// Streaming first: it plays at once.
pub fn offers(game: &LibraryGame) -> Vec<Offer> {
    let mut offers: Vec<Offer> = streaming::offers(game.title())
        .into_iter()
        .map(|(host, app)| Offer::Stream(host, app))
        .collect();
    let mut copies = from_pcs(
        game.shop(),
        game.object_id(),
        game.title(),
        game.is_playable(),
    );
    // one that runs is what the button is for
    if matches!(copies.first(), Some(Offer::Copying(..))) {
        copies.append(&mut offers);
        return copies;
    }
    offers.append(&mut copies);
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
            Offer::Copy(pc, game, _) => {
                let words = if pc_copy::begun(&game.key()) {
                    say("Go on copying from", "Reprendre la copie depuis")
                } else {
                    say("Copy from", "Copier depuis")
                };
                format!("{words} {}", pc.name)
            }
            Offer::Copying(_, progress) => format!("{progress} · {}", say("Stop", "Arrêter")),
            Offer::DropCopy(_) => {
                say("Delete the unfinished copy", "Supprimer la copie commencée").into()
            }
            Offer::Install(pc, ..) => format!("{} {}", say("Install on", "Installer sur"), pc.name),
        }
    }

    /// The main window's icon and Big Picture's.
    pub fn icons(&self) -> (&'static str, &'static str) {
        match self {
            Offer::Stream(..) => ("device-desktop", "monitor"),
            Offer::Copying(..) => ("x-circle", "x-circle"),
            Offer::DropCopy(_) => ("trash", "trash"),
            Offer::Gog(_) | Offer::Store(..) | Offer::Copy(..) | Offer::Install(..) => {
                ("download", "download-simple")
            }
        }
    }

    pub fn take(self, cx: &mut App) {
        match self {
            Offer::Stream(host, app) => streaming::play(host, app, cx),
            Offer::Gog(id) => gog::install(id),
            Offer::Store(_, page) => pc_stores::install(page),
            Offer::Copy(pc, game, title) => pc_copy::start(pc, game, title, cx),
            Offer::Copying(key, _) => pc_copy::stop(&key),
            Offer::DropCopy(key) => drop_copy(key, cx),
            Offer::Install(pc, game, title) => pc_copy::install_there(pc, game, title, cx),
        }
    }
}

/// Big Picture has it in a menu; a button of the main window asks first.
fn drop_copy(key: String, cx: &mut App) {
    if crate::big_picture::is_open() {
        return pc_copy::forget(key);
    }
    crate::components::modal::confirm(
        crate::components::modal::Confirm::new(
            say(
                "Delete the unfinished copy?",
                "Supprimer la copie commencée ?",
            )
            .into(),
            say(
                "What was already copied here is deleted. The game stays on your other PC.",
                "Ce qui est déjà copié ici est supprimé. Le jeu reste sur votre autre PC.",
            )
            .into(),
            say("Delete", "Supprimer").into(),
            crate::app::tr("settings.cancel"),
            true,
            move |_, _| pc_copy::forget(key.clone()),
        ),
        cx,
    );
}
