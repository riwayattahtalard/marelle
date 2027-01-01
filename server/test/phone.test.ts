import { account, base, call, db, ok } from "./setup.ts";
import assert from "node:assert/strict";
import { mkdirSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import { test } from "node:test";
import { BACKUPS } from "../src/backup.ts";
const { moreLink } = await import("../src/routes/phone.ts");

const ana = await account("ana");
const bob = await account("bob");
await ok(ana, "POST", "/profile/games", { shop: "steam", objectId: "400", playTimeInMilliseconds: 5_400_000, lastTimePlayed: "2026-03-05T20:00:00.000Z" });
await ok(ana, "POST", "/profile/games", { shop: "launchbox", objectId: "ext_ship-of-harkinian" });

const signIn = async (login: string, password = "correct horse") => {
  const response = await fetch(`${base}/phone/sign-in`, { method: "POST", redirect: "manual", body: new URLSearchParams({ login, password }) });
  return { status: response.status, cookie: response.headers.get("set-cookie")?.split(";")[0] ?? "", set: response.headers.get("set-cookie") ?? "" };
};
const { cookie } = await signIn("ana");
const get = async (path: string, as = cookie) => (await fetch(base + path, { headers: { cookie: as, "Accept-Language": "fr" } })).text();
const post = (path: string, body: Record<string, string>, origin = base, as = cookie) =>
  fetch(base + path, { method: "POST", redirect: "manual", headers: { cookie: as, origin }, body: new URLSearchParams(body) });

test("the phone page asks who you are", async () => {
  assert.match(await get("/phone", ""), /action="\/phone\/sign-in/);
  assert.match(await get("/phone/bilan", ""), /action="\/phone\/sign-in/);
  assert.equal((await signIn("ana", "wrong")).status, 401);
  assert.match((await signIn("ana")).set, /Path=\/phone; HttpOnly; SameSite=Strict/);
  // The support inbox has its own sign-in
  assert.match(await get("/inbox", cookie), /action="\/inbox\/sign-in/);
});

test("the library, a port by its name, and nothing of the others", async () => {
  const page = await get("/phone");
  assert.match(page, /title="Portal"/);
  assert.match(page, /1 h 30/);
  assert.match(page, /Ship Of Harkinian/);
  assert.match(await get("/phone", (await signIn("bob")).cookie), /Aucun jeu ici/);
  assert.match(await get("/phone?status=finished"), /Aucun jeu ici/);
});

test("a note and a status from the phone reach the app", async () => {
  const path = "/phone/game/steam/400";
  assert.equal((await post(path, { status: "playing", text: "Salle 14\r\n<b>" })).status, 303);
  assert.match(await get(path), /Salle 14\n&#60;b&#62;<\/textarea>/);
  assert.match(await get("/phone?status=playing"), /Portal/);
  assert.equal((await ok(ana, "GET", "/profile/games/steam/400")).playStatus, "playing");
  const [note] = await ok(ana, "GET", "/profile/notes");
  assert.deepEqual([note.shop, note.objectId, note.text], ["steam", "400", "Salle 14\n<b>"]);
  assert.equal((await post(path, { status: "nope", text: "" })).status, 400);
  assert.equal((await post(path, { status: "playing", text: "x" }, "http://elsewhere.example")).status, 403);
  assert.equal((await post(path, { status: "playing", text: "x" }, base, "")).status, 401);
  assert.deepEqual(await ok(bob, "GET", "/profile/notes"), []);
});

test("the latest note wins, and a clock ahead of time doesn't", async () => {
  const path = "/profile/notes/steam/620";
  const put = (text: unknown, updatedAt?: string) => call(ana, "PUT", path, { text, updatedAt });
  await put("new", "2026-05-02T10:00:00.000Z");
  assert.equal((await put("old", "2026-05-01T10:00:00.000Z")).body.text, "new");
  assert.ok((await put("future", "2999-01-01T00:00:00.000Z")).body.updatedAt <= new Date().toISOString());
  assert.equal((await put("")).body.text, "");
  assert.equal((await put(4)).status, 400);
  assert.equal((await put("x".repeat(20_001))).status, 400);
});

test("the look back, and what is kept safe", async () => {
  db.run("INSERT INTO play_days (user_id, day, shop, object_id, seconds) VALUES (?, '2026-03-05', 'steam', '400', 5400)", ana.id);
  const page = await get("/phone/bilan?year=2026&month=3");
  assert.match(page, /Bilan · mars 2026/);
  assert.match(page, /<strong>1 h 30<\/strong>/);
  assert.equal(page.match(/<rect/g)!.length, 31);
  assert.match(await get("/phone/bilan?year=2026&month=2"), /Rien sur cette période/);
  mkdirSync(BACKUPS, { recursive: true });
  writeFileSync(join(BACKUPS, "main-2026-03-06.db"), "x".repeat(2048));
  assert.match(await get("/phone/saves"), /6 mars 2026[\s\S]*2 Ko[\s\S]*Aucune sauvegarde/);
});

test("it goes on the home screen", async () => {
  const manifest = await (await fetch(`${base}/phone/app.webmanifest`)).json();
  assert.equal(manifest.start_url, "/phone");
  const icon = Buffer.from(await (await fetch(base + manifest.icons[0].src)).arrayBuffer());
  assert.equal(icon.subarray(1, 4).toString(), "PNG");
  assert.equal(icon.readUInt32BE(16), 192);
});

test("another page of this machine learns who is signed in, and gets its place in the menu", async () => {
  const who = await fetch(`${base}/phone/who`, { headers: { cookie } });
  const said = (await who.json()) as { id: string; admin: boolean };
  assert.equal(who.status, 200);
  assert.ok(said.id);
  assert.equal(typeof said.admin, "boolean");
  assert.equal((await fetch(`${base}/phone/who`)).status, 401);
  assert.deepEqual(moreLink("Photos | :8080/phone/photos", "http://marelle.local:3000"), { name: "Photos", to: "http://marelle.local:8080/phone/photos" });
  assert.deepEqual(moreLink("Site|https://example.org/a", base), { name: "Site", to: "https://example.org/a" });
  for (const bad of ["", "Photos", "|:80/", "x|javascript:alert(1)", "x|/phone", "x|:99999999/"]) assert.equal(moreLink(bad, base), null, bad);
});
