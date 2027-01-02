// The games a player added by hand, the same on each of their PCs. They are
// rows of the library with the shop "custom": their pictures, their time and
// the phone's pages work as for any other game. The id is the PC's (a UUID).

import { requireUser } from "../auth.ts";
import { giveBadges } from "../badges.ts";
import { db, type Row } from "../db.ts";
import { publicImage, removeFile } from "../files.ts";
import { ApiError, route, str, type Ctx } from "../http.ts";
import { findRow } from "../library.ts";
import { longId, nowIso, parseJson } from "../util.ts";
import { date, later, seconds } from "./library.ts";

const SHOP = "custom";
const PATH = "/profile/custom-games";
const MOST = 2000;
const UUID = /^[0-9a-f]{8}(-[0-9a-f]{4}){3}-[0-9a-f]{12}$/i;

const gone = (userId: string, id: string) => db.get("SELECT 1 FROM custom_removed WHERE user_id = ? AND object_id = ?", userId, id) !== undefined;
const idOf = (ctx: Ctx) => {
  if (!UUID.test(ctx.params.id!)) throw new ApiError(400, "game/bad-object-id");
  return ctx.params.id!;
};

function answer(ctx: Ctx, row: Row) {
  const art = parseJson<Record<string, string>>(row.artwork, {});
  return {
    objectId: row.object_id, title: row.title, addedAt: row.created_at, lastTimePlayed: row.last_played,
    isFavorite: row.favorite === 1, isHiddenFromOthers: row.hidden === 1, isConcealed: row.concealed === 1,
    playTimeInSeconds: row.play_time, hasManuallyUpdatedPlaytime: row.manual_play_time === 1, igdbId: row.igdb_id,
    iconUrl: publicImage(ctx.base, art.icons), logoImageUrl: publicImage(ctx.base, art.logos),
    libraryHeroImageUrl: publicImage(ctx.base, art.heroes), libraryImageUrl: publicImage(ctx.base, art.grids),
  };
}

route("GET", PATH, (ctx) => {
  const userId = requireUser(ctx);
  return {
    games: db.all("SELECT * FROM library WHERE user_id = ? AND shop = ? ORDER BY created_at, id", userId, SHOP).map((row) => answer(ctx, row)),
    removed: db.all("SELECT object_id FROM custom_removed WHERE user_id = ?", userId).map((row) => row.object_id as string),
  };
});

/** Only what changed is sent; a game that isn't there yet comes whole. */
route("PUT", `${PATH}/:id`, async (ctx) => {
  const userId = requireUser(ctx);
  const id = idOf(ctx);
  const body = await ctx.json();
  const title = body.title === undefined ? undefined : str(body.title, "game/bad-title", 200);
  const igdb = body.igdbId === undefined ? undefined : Number(body.igdbId);
  if (igdb !== undefined && !(Number.isSafeInteger(igdb) && igdb >= 0)) throw new ApiError(400, "game/bad-igdb-id");
  // A game deleted on one PC never comes back from another
  if (gone(userId, id)) throw new ApiError(409, "game/custom-game-removed");

  const delta = seconds(body.playTimeDeltaInSeconds);
  const played = date(body.lastTimePlayed);
  const total = body.playTimeInSeconds === undefined ? undefined : seconds(body.playTimeInSeconds);
  db.tx(() => {
    if (!findRow(userId, SHOP, id)) {
      if (title === undefined) throw new ApiError(404, "game/not-found");
      if ((db.get("SELECT COUNT(*) AS n FROM library WHERE user_id = ? AND shop = ?", userId, SHOP)!.n as number) >= MOST) throw new ApiError(400, "game/custom-game-limit-reached");
      db.run(
        "INSERT INTO library (id, user_id, shop, object_id, title, created_at) VALUES (?, ?, ?, ?, ?, ?)",
        longId(), userId, SHOP, id, title, date(body.addedAt) ?? nowIso(),
      );
    }
    const game = findRow(userId, SHOP, id)!;
    const flag = (value: unknown, now: unknown) => (typeof value === "boolean" ? Number(value) : now);
    // A total of 0 sent without a date: the player cleared the game's time
    const last = total === 0 && !played ? null : later(game.last_played, played);
    db.run(
      `UPDATE library SET title = ?, favorite = ?, hidden = ?, concealed = ?, igdb_id = ?, play_time = ?, manual_play_time = ?, last_played = ? WHERE id = ?`,
      title ?? game.title, flag(body.isFavorite, game.favorite), flag(body.isHiddenFromOthers, game.hidden), flag(body.isConcealed, game.concealed),
      igdb ?? game.igdb_id, (total ?? game.play_time) + delta, flag(body.hasManuallyUpdatedPlaytime, game.manual_play_time), last, game.id,
    );
    if (delta) {
      db.run(
        `INSERT INTO play_days (user_id, day, shop, object_id, seconds, sessions) VALUES (?, ?, ?, ?, ?, 1)
         ON CONFLICT DO UPDATE SET seconds = seconds + excluded.seconds, sessions = sessions + 1`,
        // Several sessions of a time offline may come as one
        userId, (played ?? nowIso()).slice(0, 10), SHOP, id, Math.min(delta, 24 * 3600),
      );
    }
  });
  if (delta) giveBadges(userId);
  return answer(ctx, findRow(userId, SHOP, id)!);
});

/** Its pictures and cloud saves go too: nothing else can reach them by this id. */
route("DELETE", `${PATH}/:id`, async (ctx) => {
  const userId = requireUser(ctx);
  const id = idOf(ctx);
  const game = findRow(userId, SHOP, id);
  if (!game) throw new ApiError(404, "game/not-found");
  db.tx(() => {
    db.run("INSERT OR IGNORE INTO custom_removed VALUES (?, ?, ?)", userId, id, Date.now());
    db.run("DELETE FROM library WHERE id = ?", game.id);
    db.run("DELETE FROM snapshots WHERE user_id = ? AND game_key = ?", userId, `${SHOP}:${id}`);
  });
  for (const stored of Object.values(parseJson<Record<string, string>>(game.artwork, {}))) {
    if (stored.startsWith("file:")) await removeFile(stored.slice(5));
  }
  return {};
});
