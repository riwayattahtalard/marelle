//! Dev-OS fork: one search for everything (`/find`): the library's games, the
//! ports, the pages and the settings, then the catalogue. Ctrl+K in the main
//! window, the View button in Big Picture; both draw it with find_face.rs.

use gpui::SharedString;
use hydra_core::achievement_list::{SearchNormalization, normalize_search_text};

use crate::marelle::{self, say};

/// Games, then ports, that a search shows.
const GAMES: usize = 8;
const PORTS: usize = 4;
/// The games shown before anything is typed.
const RECENT: usize = 4;

#[derive(Clone, Debug, PartialEq)]
pub struct Found {
    pub id: String,
    pub title: SharedString,
    pub line: SharedString,
    pub icon: &'static str,
    pub path: String,
}

/// A page or a settings tab, with the words that lead to it.
struct Place {
    path: [&'static str; 2],
    icon: &'static str,
    name: (&'static str, &'static str),
    words: &'static str,
}

/// `path`: the main window's, then Big Picture's ("" where there is none).
const PAGES: &[Place] = &[
    Place {
        path: ["/library", "/library"],
        icon: "stack",
        name: ("Library", "Bibliothèque"),
        words: "library bibliotheque mes jeux my games collection",
    },
    Place {
        path: ["/catalogue", "/catalogue"],
        icon: "apps",
        name: ("Catalogue", "Catalogue"),
        words: "catalogue jeux games",
    },
    Place {
        path: ["/recomp-catalog", "/recompilations"],
        icon: "package-24",
        name: ("Recompilations", "Recompilations"),
        words: "recompilations ports recomp portages",
    },
    Place {
        path: ["/emulators", "/emulators"],
        icon: "gamepad-2",
        name: ("Emulators", "Émulateurs"),
        words: "emulators emulateurs consoles bios",
    },
    Place {
        path: ["/downloads", "/downloads"],
        icon: "download",
        name: ("Downloads", "Téléchargements"),
        words: "downloads telechargements installer torrent",
    },
    Place {
        path: ["/tonight", "/tonight"],
        icon: "light-bulb",
        name: ("What to play tonight?", "Que jouer ce soir ?"),
        words: "tonight ce soir que jouer idee what to play",
    },
    Place {
        path: ["/wishlist", "/wishlist"],
        icon: "gift-24",
        name: ("Your wishlist", "Vos envies"),
        words: "wishlist envies souhaits promotions soldes prix gratuits free deals price discount",
    },
    Place {
        path: ["/wishlist", "/wishlist"],
        icon: "calendar",
        name: ("Release calendar", "Calendrier des sorties"),
        words: "calendar calendrier sorties dates bientot prochains jeux annonces release upcoming coming soon",
    },
    Place {
        path: ["/voice", "/voice"],
        icon: "bp-fe-headphones",
        name: ("Voice: talk with friends", "Vocal : parler avec vos amis"),
        words: "voice vocal chat parler talk micro microphone salon amis friends appeler call discord groupe group",
    },
    Place {
        path: ["/bilan", "/bilan"],
        icon: "calendar",
        name: ("Look back and goals", "Bilan et objectifs"),
        words: "bilan look back statistiques stats objectifs goals temps de jeu playtime",
    },
    Place {
        path: ["/cleanup", "/cleanup"],
        icon: "trash",
        name: ("Free up space", "Libérer de la place"),
        words: "cleanup nettoyage espace disque space disk desinstaller uninstall",
    },
    Place {
        path: ["/organize", "/organize"],
        icon: "check-circle",
        name: ("Sort my games", "Trier mes jeux"),
        words: "organize trier ranger plusieurs jeux cocher statut collection etagere masquer favoris many games hide status",
    },
    Place {
        path: ["/captures", "/captures"],
        icon: "image",
        name: ("Captures and clips", "Captures et extraits"),
        words: "captures screenshots extraits clips videos images photos galerie gallery",
    },
    Place {
        path: ["/health", "/health"],
        icon: "gear",
        name: ("Health check", "Bilan de santé"),
        words: "health sante bilan probleme panne serveur sauvegardes disque pilote driver batterie autonomie battery server",
    },
    Place {
        path: ["/notifications", ""],
        icon: "bell",
        name: ("Notifications", "Notifications"),
        words: "notifications messages",
    },
];

const SETTINGS: &[Place] = &[
    Place {
        path: ["general", "general"],
        icon: "gear",
        name: ("General", "Général"),
        words: "general langue language demarrage startup serveur server telephone phone iphone sauvegarde backup mise a jour update fps oled pause break diagnostic administrateur administrator",
    },
    Place {
        path: ["downloads", "downloads"],
        icon: "download",
        name: ("Downloads", "Téléchargements"),
        words: "downloads telechargements vitesse speed debrid dossier folder",
    },
    Place {
        path: ["download_sources", ""],
        icon: "link",
        name: ("Download sources", "Sources de téléchargement"),
        words: "sources download telechargement",
    },
    Place {
        path: ["notifications", "notifications"],
        icon: "bell",
        name: ("Notifications", "Notifications"),
        words: "notifications sons sounds succes achievements",
    },
    Place {
        path: ["content_gameplay", "content"],
        icon: "play",
        name: ("Content", "Contenu"),
        words: "content contenu jeu gameplay nsfw",
    },
    Place {
        path: ["screenshots", "screenshots"],
        icon: "camera",
        name: ("Screenshots and clips", "Captures et extraits"),
        words: "screenshots captures clips extraits video raccourci",
    },
    Place {
        path: ["big_picture", "big-picture"],
        icon: "video",
        name: ("Big Picture", "Big Picture"),
        words: "big picture manette controller clavier keyboard batterie battery taille size xbox pause break",
    },
    Place {
        path: ["integrations", "integrations"],
        icon: "cloud",
        name: ("Integrations", "Intégrations"),
        words: "integrations steam epic gog retroachievements compte account xbox ubisoft ea battlenet amazon prime gaming itch itchio",
    },
    Place {
        path: ["compatibility", "compatibility"],
        icon: "wrench",
        name: ("Compatibility", "Compatibilité"),
        words: "compatibility compatibilite proton wine redistribuables",
    },
    Place {
        path: ["account_privacy", "account-privacy"],
        icon: "shield-check",
        name: ("Account and privacy", "Compte et confidentialité"),
        words: "account compte confidentialite privacy mot de passe password",
    },
    Place {
        path: ["emulation", "emulation"],
        icon: "gamepad-2",
        name: ("Emulation", "Émulation"),
        words: "emulation emulateurs emulators roms bios",
    },
];

fn plain(text: &str) -> String {
    normalize_search_text(text, SearchNormalization::Nfd)
        .trim()
        .to_string()
}

/// How well `text` answers `query` (both plain): lower is better.
fn score(text: &str, query: &str) -> Option<u8> {
    if text.starts_with(query) {
        return Some(0);
    }
    let word = |c: char| !c.is_alphanumeric();
    if text
        .match_indices(query)
        .any(|(at, _)| text[..at].ends_with(word))
    {
        return Some(1);
    }
    if text.contains(query) {
        return Some(2);
    }
    let mut parts = query.split(word).filter(|w| !w.is_empty()).peekable();
    (parts.peek().is_some() && parts.all(|part| text.contains(part))).then_some(3)
}

fn page(place: &Place, big: bool) -> Option<Found> {
    let path = place.path[usize::from(big)];
    (!path.is_empty()).then(|| Found {
        id: format!("page-{}", path.trim_start_matches('/')),
        title: say(place.name.0, place.name.1).into(),
        line: say("Page", "Page").into(),
        icon: place.icon,
        path: path.into(),
    })
}

fn setting(place: &Place, big: bool) -> Option<Found> {
    let tab = place.path[usize::from(big)];
    (!tab.is_empty()).then(|| Found {
        id: format!("settings-{tab}"),
        title: say(place.name.0, place.name.1).into(),
        line: say("Settings", "Réglages").into(),
        icon: place.icon,
        path: format!("/settings?tab={tab}"),
    })
}

fn places(query: &str, big: bool) -> Vec<Found> {
    let mut found: Vec<(u8, Found)> = Vec::new();
    for (list, make) in [
        (PAGES, page as fn(&Place, bool) -> Option<Found>),
        (SETTINGS, setting),
    ] {
        for place in list {
            let named = score(&plain(say(place.name.0, place.name.1)), query);
            // its other words count less than its name
            let rank = named.or_else(|| {
                // the middle of a hidden word would surprise
                score(place.words, query).filter(|s| *s < 2).map(|_| 4)
            });
            if let (Some(rank), Some(row)) = (rank, make(place, big)) {
                found.push((rank, row));
            }
        }
    }
    found.sort_by_key(|(rank, _)| *rank);
    found.into_iter().map(|(_, row)| row).collect()
}

fn game_row(group: &hydra_core::library::Presentation) -> Found {
    let game = &group.game;
    let kind = marelle::kind_of(game).label();
    let played = game.displayed_play_time();
    let line = if played >= 60_000. {
        format!("{kind} · {}", marelle::hours(played))
    } else {
        kind.to_string()
    };
    Found {
        id: format!("game-{}", game.id()),
        title: game.title().to_string().into(),
        line: line.into(),
        icon: "play",
        path: format!(
            "/game/{}/{}?title={}",
            group.catalogue_shop,
            group.catalogue_object_id,
            crate::nav::encode(game.title())
        ),
    }
}

/// What `query` finds, best first; `big`: in Big Picture.
pub fn find(query: &str, big: bool) -> Vec<Found> {
    let library = crate::app::library();
    let shown = || library.iter().filter(|g| !g.game.flag("isDeleted"));
    let asked = plain(query);
    if asked.is_empty() {
        let mut recent: Vec<_> = shown()
            .filter_map(|g| Some((marelle::last_played_ms(&g.game)?, g)))
            .collect();
        recent.sort_by_key(|(at, _)| std::cmp::Reverse(*at));
        return recent
            .into_iter()
            .take(RECENT)
            .map(|(_, g)| game_row(g))
            .chain(PAGES.iter().filter_map(|place| page(place, big)))
            .collect();
    }
    let mut games: Vec<(u8, String, Found)> = shown()
        .filter_map(|g| {
            let title = plain(g.game.title());
            Some((score(&title, &asked)?, title, game_row(g)))
        })
        .collect();
    games.sort_by(|a, b| (a.0, &a.1).cmp(&(b.0, &b.1)));
    let mut ports: Vec<(u8, Found)> = hydra_recomp::fetch::shared()
        .map(|(catalog, _)| {
            catalog
                .items
                .iter()
                .filter(|item| {
                    !shown().any(|g| g.members.iter().any(|m| m.object_id() == item.object_id))
                })
                .filter_map(|item| {
                    let rank = score(&plain(&item.name), &asked)
                        .or_else(|| score(&plain(&item.game_title), &asked))?;
                    Some((
                        rank,
                        Found {
                            id: format!("port-{}", item.slug),
                            title: item.name.clone().into(),
                            line: say("PC port, not installed", "Port PC, pas installé").into(),
                            icon: "package-24",
                            path: format!("/recompilation/{}/{}", item.object_id, item.slug),
                        },
                    ))
                })
                .collect()
        })
        .unwrap_or_default();
    ports.sort_by_key(|(rank, _)| *rank);
    let query = query.trim();
    games
        .into_iter()
        .take(GAMES)
        .map(|(_, _, row)| row)
        .chain(places(&asked, big))
        .chain(ports.into_iter().take(PORTS).map(|(_, row)| row))
        .chain([Found {
            id: "catalogue-search".into(),
            title: if marelle::french() {
                format!("Chercher « {query} » dans le catalogue")
            } else {
                format!("Look for \"{query}\" in the catalogue")
            }
            .into(),
            line: say("All the games", "Tous les jeux").into(),
            icon: "search",
            path: format!("/catalogue?title={}", crate::nav::encode(query)),
        }])
        .collect()
}

pub fn placeholder() -> &'static str {
    say(
        "A game, a page, a setting…",
        "Un jeu, une page, un réglage…",
    )
}

pub fn name() -> &'static str {
    say("Search everything", "Rechercher partout")
}

#[cfg(test)]
mod tests {
    use super::{PAGES, SETTINGS, plain, score};

    #[test]
    fn the_start_comes_before_the_middle() {
        assert_eq!(score("elden ring", "eld"), Some(0));
        assert_eq!(score("elden ring", "ring"), Some(1));
        assert_eq!(score("elden ring", "den"), Some(2));
        assert_eq!(score("elden ring", "ring elden"), Some(3));
        assert_eq!(score("elden ring", "zelda"), None);
        assert_eq!(score("elden ring", "?"), None);
    }

    #[test]
    fn accents_and_capitals_do_not_matter() {
        assert_eq!(
            score(&plain("Pokémon Émeraude"), &plain("emeraude")),
            Some(1)
        );
        assert_eq!(score(&plain("Téléchargements"), &plain("TELE")), Some(0));
    }

    #[test]
    fn every_icon_is_in_the_app() {
        for place in PAGES.iter().chain(SETTINGS) {
            let path = crate::assets::icon(place.icon);
            assert!(crate::assets::bytes(&path).is_some(), "{path}");
        }
    }

    #[test]
    fn the_other_words_are_written_plain() {
        for place in PAGES.iter().chain(SETTINGS) {
            assert_eq!(plain(place.words), place.words);
        }
    }
}
