//! Dev-OS fork: "What to play tonight?": the installed games weighed for the
//! time the player has. What is under way comes first, all the more when its
//! story can be finished; a long game isn't started for half an hour.

use crate::play_status::PlayStatus;

/// What is known of a game, in hours and days.
#[derive(Clone, Debug, Default)]
pub struct Candidate {
    pub status: Option<PlayStatus>,
    pub played: f64,
    /// The story still to play, when its length is known
    pub left: Option<f64>,
    /// Since the last time
    pub idle_days: Option<f64>,
    pub favorite: bool,
    /// How long the battery holds with it, off the plug
    pub battery: Option<f64>,
}

/// Why a game is offered.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reason {
    /// Its story ends within the time there is
    Finish,
    /// Short enough to be started and finished
    OneSitting,
    /// Almost over
    Nearly,
    /// Being played
    Going,
    Begin,
    /// Left aside for long
    Back,
    /// Its story is over, for the fun of it
    Again,
}

const RECENT_DAYS: f64 = 7.;
const ASIDE_DAYS: f64 = 30.;
/// A story not to be begun with little time.
const LONG_STORY: f64 = 40.;

/// How well a game suits `hours` of play, and why; `None` for one that is
/// done with.
pub fn judge(game: &Candidate, hours: f64) -> Option<(f64, Reason)> {
    use PlayStatus::{Abandoned, Finished, Playing, Todo};
    if matches!(game.status, Some(Finished | Abandoned)) {
        return None;
    }
    let idle = game.idle_days.unwrap_or(f64::MAX);
    let started = game.played > 0. || game.idle_days.is_some();
    let playing = game.status == Some(Playing);
    let (mut score, reason) = if playing || (started && game.status.is_none() && idle < ASIDE_DAYS)
    {
        let (score, reason) = match game.left {
            Some(left) if left < 0.5 => (1., Reason::Again),
            Some(left) if left <= hours * 1.1 => (5., Reason::Finish),
            Some(left) if left <= hours * 4. => (4., Reason::Nearly),
            _ if idle > 2. * ASIDE_DAYS => (2.4, Reason::Back),
            _ => (3., Reason::Going),
        };
        (score + if playing { 0.3 } else { 0. }, reason)
    } else if started && game.status != Some(Todo) {
        (1.2, Reason::Back)
    } else {
        let (score, reason) = match game.left {
            Some(left) if left <= hours * 1.2 => (3.6, Reason::OneSitting),
            Some(left) if left >= LONG_STORY && hours < 2. => (0.8, Reason::Begin),
            _ if hours >= 2. => (2.6, Reason::Begin),
            _ => (1.6, Reason::Begin),
        };
        let wanted = game.status == Some(Todo);
        (score + if wanted { 0.6 } else { 0. }, reason)
    };
    if idle <= RECENT_DAYS {
        score += 0.6;
    }
    if game.favorite {
        score += 0.4;
    }
    if game.battery.is_some_and(|battery| battery < hours) {
        score -= 1.5;
    }
    Some((score, reason))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn game(status: Option<PlayStatus>, played: f64, left: Option<f64>, idle: f64) -> Candidate {
        Candidate {
            status,
            played,
            left,
            idle_days: (idle >= 0.).then_some(idle),
            ..Candidate::default()
        }
    }

    fn best(games: &[Candidate], hours: f64) -> (usize, Reason) {
        games
            .iter()
            .enumerate()
            .filter_map(|(i, g)| judge(g, hours).map(|(score, reason)| (i, score, reason)))
            .max_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(i, _, reason)| (i, reason))
            .unwrap()
    }

    #[test]
    fn the_end_of_a_story_comes_first() {
        let games = [
            game(Some(PlayStatus::Playing), 20., Some(40.), 1.),
            game(Some(PlayStatus::Playing), 9., Some(1.5), 12.),
            game(Some(PlayStatus::Todo), 0., Some(3.), -1.),
        ];
        assert_eq!(best(&games, 2.), (1, Reason::Finish));
        // in half an hour it doesn't end, but it comes close
        assert_eq!(best(&games, 0.5), (1, Reason::Nearly));
    }

    #[test]
    fn what_is_done_with_is_never_offered() {
        for status in [PlayStatus::Finished, PlayStatus::Abandoned] {
            assert_eq!(judge(&game(Some(status), 9., None, 1.), 4.), None);
        }
    }

    #[test]
    fn a_long_game_is_begun_with_time_ahead() {
        let long = game(Some(PlayStatus::Todo), 0., Some(90.), -1.);
        let short = game(Some(PlayStatus::Todo), 0., Some(3.), -1.);
        assert!(judge(&long, 4.).unwrap().0 > judge(&long, 0.5).unwrap().0);
        assert_eq!(judge(&short, 4.).unwrap().1, Reason::OneSitting);
        assert_eq!(best(&[long, short], 4.).0, 1);
    }

    #[test]
    fn an_empty_battery_counts_against_a_game() {
        let mut heavy = game(Some(PlayStatus::Playing), 5., None, 1.);
        let light = game(Some(PlayStatus::Playing), 5., None, 12.);
        heavy.battery = Some(0.7);
        assert_eq!(best(&[heavy.clone(), light.clone()], 2.).0, 1);
        assert_eq!(best(&[heavy, light], 0.5).0, 0);
    }

    #[test]
    fn a_game_left_aside_can_come_back() {
        let (_, reason) = judge(&game(None, 12., None, 200.), 1.).unwrap();
        assert_eq!(reason, Reason::Back);
        let (_, reason) = judge(&game(None, 12., None, 3.), 1.).unwrap();
        assert_eq!(reason, Reason::Going);
        let (_, reason) = judge(&game(Some(PlayStatus::Playing), 60., Some(0.), 1.), 1.).unwrap();
        assert_eq!(reason, Reason::Again);
    }
}
