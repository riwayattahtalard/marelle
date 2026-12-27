//! Dev-OS fork: the games played while the server was away. Their saves only
//! exist on this PC, and nothing compared them again before the game's page
//! was opened. They are written down here, and compared once the server is
//! back: what only changed on one side is copied to the other, and when both
//! changed the player chooses.

use serde_json::Value;

use crate::automatic::{self, OutcomeStatus};
use crate::ctx::{Ctx, Event};
use crate::error::{Error, Result};
use crate::model::{GameId, SyncAction, SyncResult, SyncTrigger};

const SUBLEVEL: &str = "cloud-save-waiting";

fn key(ctx: &Ctx, game: &GameId) -> Result<String> {
    Ok(serde_json::to_string(&[&ctx.user_id()?, &game.shop, &game.object_id]).unwrap_or_default())
}

fn parse(key: &str, user: &str) -> Option<GameId> {
    let [owner, shop, object_id]: [String; 3] = serde_json::from_str(key).ok()?;
    (owner == user).then(|| GameId::new(&shop, &object_id))
}

/// The signed-in user's games to compare.
pub fn list(ctx: &Ctx) -> Vec<GameId> {
    let Ok(user) = ctx.user_id() else {
        return Vec::new();
    };
    ctx.db
        .entries::<Value>(SUBLEVEL)
        .unwrap_or_default()
        .iter()
        .filter_map(|(key, _)| parse(key, &user))
        .collect()
}

pub fn is_waiting(ctx: &Ctx, game: &GameId) -> bool {
    key(ctx, game).is_ok_and(|key| ctx.db.get_in::<Value>(SUBLEVEL, &key).is_some())
}

fn add(ctx: &Ctx, game: &GameId) {
    let stored = key(ctx, game).and_then(|key| {
        ctx.db
            .put_in(SUBLEVEL, &key, &crate::util::now_iso())
            .map_err(Error::from)
    });
    match stored {
        Ok(()) => log::info!(
            "[Cloud Save] {}:{} will be compared once the server answers",
            game.shop,
            game.object_id
        ),
        Err(error) => log::error!("[Cloud Save] Could not write down a waiting save: {error}"),
    }
}

fn remove(ctx: &Ctx, game: &GameId) {
    if let Ok(key) = key(ctx, game) {
        let _ = ctx.db.delete_in(SUBLEVEL, &key);
    }
}

/// A session's sync got no answer: the game is played, or was, on its own.
pub(crate) fn after_failure(ctx: &Ctx, game: &GameId, trigger: SyncTrigger, error: &Error) {
    let session = matches!(trigger, SyncTrigger::PreLaunch | SyncTrigger::PostExit);
    if session && (error.transport || ctx.api.is_away()) {
        add(ctx, game);
    }
}

/// Both sides agree again. A sync before a launch only looks at what the
/// server has: the one after the session settles it.
pub(crate) fn after_sync(ctx: &Ctx, game: &GameId, result: &SyncResult) {
    if result.trigger != SyncTrigger::PreLaunch
        && result.action != SyncAction::Conflict
        && is_waiting(ctx, game)
    {
        remove(ctx, game);
    }
}

/// The session ended without its upload. When the server was away at the
/// start and may be back by now, the app compares the save.
pub(crate) fn after_session(ctx: &Ctx, game: &GameId) {
    if is_waiting(ctx, game) {
        (ctx.emit)(Event::SavesWaiting);
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Compared {
    /// Nothing left to do for it.
    Settled,
    /// Both sides changed.
    Conflict,
    /// The game runs, or the server left again.
    Later,
}

/// Compares one waiting game's save. Worker thread.
pub fn compare(ctx: &Ctx, game: &GameId) -> Compared {
    if ctx.game_running(game) {
        return Compared::Later;
    }
    if !ctx.can_access() || ctx.cloud_save_game(game).is_none() || !automatic::is_enabled(ctx, game)
    {
        // gone from the library, or its saves are no longer kept there
        remove(ctx, game);
        return Compared::Settled;
    }
    let outcome = automatic::run_detailed(ctx, game, SyncTrigger::EnvironmentChanged, None, None);
    match (outcome.status, outcome.result) {
        (OutcomeStatus::Completed, Some(result)) if result.action == SyncAction::Conflict => {
            Compared::Conflict
        }
        (OutcomeStatus::Completed, _) => Compared::Settled,
        _ => Compared::Later,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_game_waits_for_its_own_user() {
        let key = serde_json::to_string(&["me", "steam", "1687950"]).unwrap();
        let game = parse(&key, "me").unwrap();
        assert_eq!(
            (game.shop.as_str(), game.object_id.as_str()),
            ("steam", "1687950")
        );
        assert!(parse(&key, "someone").is_none());
        assert!(parse("broken", "me").is_none());
    }
}
