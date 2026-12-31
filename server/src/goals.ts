// What a player wants to reach in a month or a year: games finished, hours,
// days with a game. The same goal comes back with each period; how far it is
// comes from the look back (`routes/bilan.ts`).

import { db } from "./db.ts";
import { ApiError } from "./http.ts";

const KINDS = ["finished", "hours", "days"] as const;
type Kind = (typeof KINDS)[number];
type Scale = "month" | "year";
/** The most that makes sense: the days and the hours of the period. */
const MOST: Record<Scale, Record<Kind, number>> = {
  month: { finished: 100, hours: 744, days: 31 },
  year: { finished: 1000, hours: 8784, days: 366 },
};

export function goalsFor(userId: string, scale: Scale, reached: Record<Kind, number>) {
  const rows = db.all("SELECT kind, target FROM goals WHERE user_id = ? AND scale = ?", userId, scale);
  return KINDS.flatMap((kind) => {
    const target = rows.find((row) => row.kind === kind)?.target as number | undefined;
    return target ? [{ kind, target, done: Math.floor(reached[kind]) }] : [];
  });
}

/** `target` 0 takes the goal away. */
export function setGoal(userId: string, scale: unknown, kind: unknown, target: unknown) {
  if ((scale !== "month" && scale !== "year") || !KINDS.includes(kind as Kind)) throw new ApiError(400, "goal/unknown");
  if (!Number.isInteger(target) || (target as number) < 0 || (target as number) > MOST[scale][kind as Kind]) throw new ApiError(400, "goal/bad-target");
  if (target === 0) db.run("DELETE FROM goals WHERE user_id = ? AND scale = ? AND kind = ?", userId, scale, kind);
  else db.run("INSERT INTO goals (user_id, scale, kind, target) VALUES (?, ?, ?, ?) ON CONFLICT DO UPDATE SET target = excluded.target", userId, scale, kind, target);
  return {};
}
