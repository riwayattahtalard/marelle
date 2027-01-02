// The settings a player advises for a game on a machine (a ROG Ally, say):
// power, refresh rate, frame limit, and a few words on the game's own
// settings. Only what a player chose to share, for the players of this server.

import { requireUser } from "../auth.ts";
import { db, type Row } from "../db.ts";
import { ApiError, rateLimit, route, str } from "../http.ts";
import { hasBlocked } from "../people.ts";
import { nowIso, parseJson } from "../util.ts";

const LIMITS: Record<string, [number, number]> = { watts: [5, 120], hertz: [24, 500], fps: [10, 1000] };

function valuesOf(given: unknown): Row {
  const out: Row = {};
  for (const [name, [least, most]] of Object.entries(LIMITS)) {
    const value = (given as Row | undefined)?.[name];
    if (value === undefined || value === null) continue;
    if (!Number.isInteger(value) || value < least || value > most) throw new ApiError(400, "advice/bad");
    out[name] = value;
  }
  return out;
}

const PATH = "/games/:shop/:objectId/advice";
route("GET", PATH, (ctx) => {
  const me = requireUser(ctx);
  const rows = db.all("SELECT a.*, u.display_name FROM advice a JOIN users u ON u.id = a.user_id WHERE a.shop = ? AND a.object_id = ? ORDER BY a.updated_at DESC LIMIT 100", ctx.params.shop, ctx.params.objectId);
  return {
    advice: rows.filter((row) => row.user_id === me || (!hasBlocked(me, row.user_id) && !hasBlocked(row.user_id, me))).map((row) => ({
      userId: row.user_id, name: row.display_name, mine: row.user_id === me, machine: row.machine, ...parseJson<Row>(row.choices, {}), words: row.words, updatedAt: row.updated_at,
    })),
  };
});
route("PUT", PATH, async (ctx) => {
  const me = requireUser(ctx);
  rateLimit(`advice:${me}`, 30, 60 * 60_000);
  const body = await ctx.json();
  const choices = { plugged: valuesOf(body.plugged), battery: valuesOf(body.battery) };
  const words = typeof body.words === "string" ? body.words.trim().slice(0, 500) : "";
  if (!words && !Object.keys(choices.plugged).length && !Object.keys(choices.battery).length) throw new ApiError(400, "advice/empty");
  db.run(
    "INSERT INTO advice (user_id, shop, object_id, machine, choices, words, updated_at) VALUES (?, ?, ?, ?, ?, ?, ?) ON CONFLICT DO UPDATE SET choices = excluded.choices, words = excluded.words, updated_at = excluded.updated_at",
    me, str(ctx.params.shop, "advice/bad", 30), str(ctx.params.objectId, "advice/bad", 200), str(body.machine, "advice/bad", 60), JSON.stringify(choices), words, nowIso(),
  );
  return {};
});
route("DELETE", PATH, (ctx) => {
  db.run("DELETE FROM advice WHERE user_id = ? AND shop = ? AND object_id = ?", requireUser(ctx), ctx.params.shop, ctx.params.objectId);
  return {};
});
