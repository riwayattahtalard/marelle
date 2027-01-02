import "./env.ts";
import assert from "node:assert/strict";
import { test } from "node:test";
import { account, call, db, ok } from "./setup.ts";

const ID = "0d6f6f0e-6c0b-4d0c-9d55-2f6f0f6b8c11";
const OTHER = "1e7a7a1f-7d1c-4e1d-8e66-3a7a1a7c9d22";
const PATH = `/profile/custom-games/${ID}`;
const list = (who: any) => ok(who, "GET", "/profile/custom-games");

test("a game added by hand: made once, then only its changes", async () => {
  const user = await account("handy");
  assert.deepEqual(await list(user), { games: [], removed: [] });
  assert.equal((await call(user, "PUT", PATH, { isFavorite: true })).status, 404);
  assert.equal((await call(user, "PUT", "/profile/custom-games/12", { title: "No" })).status, 400);
  const made = await ok(user, "PUT", PATH, {
    title: "My game", isFavorite: false, isHiddenFromOthers: false, isConcealed: false, playTimeInSeconds: 3600,
    hasManuallyUpdatedPlaytime: false, lastTimePlayed: "2026-12-20T10:00:00.000Z", addedAt: "2026-11-01T10:00:00.000Z",
  });
  assert.deepEqual(made, {
    objectId: ID, title: "My game", addedAt: "2026-11-01T10:00:00.000Z", lastTimePlayed: "2026-12-20T10:00:00.000Z",
    isFavorite: false, isHiddenFromOthers: false, isConcealed: false, playTimeInSeconds: 3600, hasManuallyUpdatedPlaytime: false,
    igdbId: null, iconUrl: null, logoImageUrl: null, libraryHeroImageUrl: null, libraryImageUrl: null,
  });
  // Two PCs add their sessions; the newest end stays
  await ok(user, "PUT", PATH, { playTimeDeltaInSeconds: 60, lastTimePlayed: "2026-12-27T10:00:00.000Z" });
  const both = await ok(user, "PUT", PATH, { playTimeDeltaInSeconds: 30, lastTimePlayed: "2026-12-26T10:00:00.000Z", igdbId: 52189, isFavorite: true });
  assert.deepEqual([both.playTimeInSeconds, both.lastTimePlayed, both.igdbId, both.isFavorite], [3690, "2026-12-27T10:00:00.000Z", 52189, true]);
  assert.equal(db.get("SELECT SUM(seconds) AS n FROM play_days WHERE user_id = ?", user.id)!.n, 90);
  const cleared = await ok(user, "PUT", PATH, { playTimeInSeconds: 0, hasManuallyUpdatedPlaytime: false });
  assert.deepEqual([cleared.playTimeInSeconds, cleared.lastTimePlayed], [0, null]);
  assert.equal((await call(user, "PUT", PATH, { igdbId: -1 })).status, 400);
});

test("it stays out of the lists that know nothing of it", async () => {
  const user = await account("handier");
  await ok(user, "POST", "/profile/games", { objectId: "400", shop: "steam" });
  await ok(user, "PUT", PATH, { title: "My game", playTimeInSeconds: 50 });
  await ok(user, "PUT", `/profile/custom-games/${OTHER}`, { title: "Secret", isConcealed: true });
  const ids = (games: any[]) => games.map((game) => game.objectId);
  assert.deepEqual(ids(await ok(user, "GET", "/profile/games")), ["400"]);
  assert.deepEqual(ids(await ok(user, "GET", "/profile/games/hidden")), []);
  assert.deepEqual(ids((await ok(user, "GET", `/users/${user.id}`)).libraryGames), ["400"]);
  assert.equal((await ok(user, "GET", `/users/${user.id}/stats`)).libraryCount, 1);
  const plain = await ok(user, "GET", `/users/${user.id}/library`);
  assert.deepEqual([ids(plain.library), plain.totalCount, plain.customGamesCount], [["400"], 1, 1]);
  const asked = await ok(user, "GET", `/users/${user.id}/library?shop=steam&shop=custom`);
  assert.deepEqual([asked.library.map((game: any) => game.title), asked.totalCount], [["My game", "Portal"], 2]);
  assert.deepEqual((await list(await account("stranger"))).games, []);
});

test("its pictures, and deleting it for good", async () => {
  const user = await account("handiest");
  await ok(user, "PUT", PATH, { title: "My game" });
  const art = `/profile/games/custom/${ID}/artwork`;
  await ok(user, "PUT", `${art}/heroes`, { source: "steamgriddb", url: "https://cdn2.steamgriddb.com/hero/a.png" });
  const bytes = Buffer.from("89504e470d0a1a0a00", "hex");
  const slot = await ok(user, "POST", `${art}/grids/upload-url`, { imageExt: "png", imageLength: bytes.length });
  assert.equal((await fetch(slot.presignedUrl, { method: "PUT", body: bytes })).status, 200);
  await ok(user, "PUT", `${art}/grids`, { source: "upload", url: slot.imageUrl });
  const [game] = (await list(user)).games;
  assert.deepEqual([game.libraryHeroImageUrl, game.libraryImageUrl, game.iconUrl], ["https://cdn2.steamgriddb.com/hero/a.png", slot.imageUrl, null]);
  assert.equal((await fetch(slot.imageUrl)).status, 200);

  await ok(user, "DELETE", PATH);
  assert.deepEqual(await list(user), { games: [], removed: [ID] });
  assert.equal((await fetch(slot.imageUrl)).status, 404);
  assert.equal((await call(user, "DELETE", PATH)).status, 404);
  // Another PC that still has it can't bring it back
  assert.equal((await call(user, "PUT", PATH, { title: "My game" })).status, 409);
});
