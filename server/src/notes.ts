// What a player writes down about a game: where they stopped, a code, a
// build to try. The latest text wins, whichever computer wrote it.

import { db } from "./db.ts";
import { ApiError } from "./http.ts";
import { nowIso } from "./util.ts";

const MAX = 20_000;

export interface Note { shop: string; objectId: string; text: string; updatedAt: string }

/** Every note, the emptied ones too: another computer has to forget them. */
export const notesOf = (userId: string): Note[] =>
  db.all("SELECT shop, object_id, text, updated_at FROM notes WHERE user_id = ? ORDER BY updated_at DESC", userId)
    .map((row) => ({ shop: row.shop, objectId: row.object_id, text: row.text, updatedAt: row.updated_at }));

export function noteOf(userId: string, shop: string, objectId: string): { text: string; updatedAt: string | null } {
  const row = db.get("SELECT text, updated_at FROM notes WHERE user_id = ? AND shop = ? AND object_id = ?", userId, shop, objectId);
  return { text: row?.text ?? "", updatedAt: row?.updated_at ?? null };
}

/** Keeps `text` unless a later one is there. Answers what stands now. */
export function writeNote(userId: string, shop: string, objectId: string, text: unknown, at?: unknown) {
  if (typeof text !== "string" || text.length > MAX || shop.length > 30 || objectId.length > 200) throw new ApiError(400, "game/bad-note");
  const time = typeof at === "string" ? Date.parse(at) : NaN;
  // A clock ahead of time must not win for ever
  const when = Number.isFinite(time) && time > 0 ? new Date(Math.min(time, Date.now())).toISOString() : nowIso();
  db.run(
    `INSERT INTO notes (user_id, shop, object_id, text, updated_at) VALUES (?, ?, ?, ?, ?)
     ON CONFLICT DO UPDATE SET text = excluded.text, updated_at = excluded.updated_at WHERE excluded.updated_at >= updated_at`,
    userId, shop, objectId, text.trim(), when,
  );
  return noteOf(userId, shop, objectId);
}
