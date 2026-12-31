// "What to play tonight?": the rules of the app (`hydra-core/src/tonight.rs`),
// with the same tests, so that the PC and the phone offer the same games.

export type Reason = "finish" | "oneSitting" | "nearly" | "going" | "begin" | "back" | "again";
export interface Candidate {
  status: string | null;
  /** In hours */
  played: number;
  /** The story still to play, when its length is known */
  left: number | null;
  /** Days since the last time */
  idle: number | null;
  favorite: boolean;
}

const RECENT = 7;
const ASIDE = 30;
/** A story not to be begun with little time. */
const LONG = 40;

/** How well a game suits `hours` of play, and why; null for one that is done with. */
export function judge(game: Candidate, hours: number): { score: number; reason: Reason } | null {
  if (game.status === "finished" || game.status === "abandoned") return null;
  const idle = game.idle ?? Infinity;
  const { left } = game;
  const started = game.played > 0 || game.idle !== null;
  const playing = game.status === "playing";
  let score: number;
  let reason: Reason;
  if (playing || (started && !game.status && idle < ASIDE)) {
    if (left !== null && left < 0.5) [score, reason] = [1, "again"];
    else if (left !== null && left <= hours * 1.1) [score, reason] = [5, "finish"];
    else if (left !== null && left <= hours * 4) [score, reason] = [4, "nearly"];
    else if (idle > 2 * ASIDE) [score, reason] = [2.4, "back"];
    else [score, reason] = [3, "going"];
    if (playing) score += 0.3;
  } else if (started && game.status !== "todo") [score, reason] = [1.2, "back"];
  else {
    if (left !== null && left <= hours * 1.2) [score, reason] = [3.6, "oneSitting"];
    else if (left !== null && left >= LONG && hours < 2) [score, reason] = [0.8, "begin"];
    else [score, reason] = [hours >= 2 ? 2.6 : 1.6, "begin"];
    if (game.status === "todo") score += 0.6;
  }
  if (idle <= RECENT) score += 0.6;
  if (game.favorite) score += 0.4;
  return { score, reason };
}
