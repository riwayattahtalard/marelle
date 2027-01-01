// The app's settings that follow the account from one PC to the next. The app
// says which ones may (never a path, a key or what belongs to one screen); the
// latest choice wins, whichever computer made it.

import { db } from "./db.ts";
import { ApiError } from "./http.ts";

const NAME = /^[A-Za-z][A-Za-z0-9-]{0,59}$/;
const LONGEST = 100_000;
const MOST = 100;

export interface Setting { value: unknown; updatedAt: string }

export const settingsOf = (userId: string): Record<string, Setting> =>
  Object.fromEntries(db.all("SELECT name, value, updated_at FROM settings WHERE user_id = ?", userId)
    .map((row) => [row.name, { value: JSON.parse(row.value), updatedAt: row.updated_at }]));

/** Keeps those that are later than what is here. Answers what stands now. */
export function writeSettings(userId: string, sent: unknown): Record<string, Setting> {
  const bad = () => new ApiError(400, "settings/bad");
  if (!sent || typeof sent !== "object" || Array.isArray(sent)) throw bad();
  const rows = Object.entries(sent as Record<string, any>).map(([name, setting]) => {
    const value = JSON.stringify(setting?.value ?? null);
    const time = Date.parse(setting?.updatedAt);
    if (!NAME.test(name) || value.length > LONGEST || !Number.isFinite(time)) throw bad();
    // A clock ahead of time must not win for ever
    return { name, value, at: new Date(Math.min(time, Date.now())).toISOString() };
  });
  const names = new Set([...Object.keys(settingsOf(userId)), ...rows.map((row) => row.name)]);
  if (names.size > MOST) throw bad();
  for (const { name, value, at } of rows) {
    db.run(
      `INSERT INTO settings (user_id, name, value, updated_at) VALUES (?, ?, ?, ?)
       ON CONFLICT DO UPDATE SET value = excluded.value, updated_at = excluded.updated_at WHERE excluded.updated_at > updated_at`,
      userId, name, value, at,
    );
  }
  return settingsOf(userId);
}
