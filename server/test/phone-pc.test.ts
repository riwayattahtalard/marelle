import { account, base, ok } from "./setup.ts";
import assert from "node:assert/strict";
import { createServer } from "node:http";
import type { AddressInfo } from "node:net";
import { test } from "node:test";
import { WebSocket } from "ws";
import { startSession } from "../src/auth.ts";
import { keep, saveGames } from "../src/catalogue/games.ts";
import { config } from "../src/config.ts";
import { besideAt } from "../src/routes/phone-now.ts";

const ana = await account("ana");
const bob = await account("bob");
await ok(ana, "POST", "/profile/games", { shop: "steam", objectId: "400" });
const session = startSession(ana.id);
const named = await ok(null, "POST", "/auth/device", { refreshToken: session.refreshToken, kind: "pc", name: "Salon <1>", version: "1" });
const pc = { ...ana, token: named.accessToken };

/** A browser that keeps its cookies. */
async function browser(login: string, agent = "Mozilla/5.0 (iPhone; CPU iPhone OS 19_0 like Mac OS X)") {
  const jar = new Map<string, string>();
  const go = async (path: string, init: RequestInit = {}) => {
    const response = await fetch(base + path, { redirect: "manual", ...init, headers: { cookie: [...jar].map(([k, v]) => `${k}=${v}`).join("; "), "User-Agent": agent, "Accept-Language": "fr", origin: base, ...init.headers } });
    for (const line of response.headers.getSetCookie()) {
      const [, name, value] = /^([^=]+)=([^;]*)/.exec(line)!;
      if (value) jar.set(name!, value);
      else jar.delete(name!);
    }
    return response;
  };
  await go("/phone/sign-in", { method: "POST", body: new URLSearchParams({ login, password: "correct horse" }) });
  const send = (path: string, body: object, headers = {}) => go(path, { method: "POST", body: JSON.stringify(body), headers });
  return { jar, go, send, text: async (path: string) => (await go(path)).text() };
}
keep("ports", { dusk: { name: "Dusk", cover: null, game: "Twilight", origin: "GameCube", blurb: "", version: "1", size: "", needs: "", released: "2026-01-01", pc: true } });
const order = { id: "a".repeat(32), action: "launch", shop: "steam", objectId: "400" };
const phone = await browser("ana");

test("an iPhone becomes a phone of the account, once, and the PC decides", async () => {
  assert.match(await phone.text("/phone/game/steam/400"), /<a href="\/phone\/pc">Pour piloter/);
  const page = await phone.text("/phone/pc");
  assert.match(page, /Salon &#60;1&#62;/);
  assert.match(page, /cochez « iPhone »/);
  await phone.text("/phone/pc");
  const phones = (await ok(pc, "GET", "/profile/devices")).filter((one: any) => one.kind === "phone");
  assert.deepEqual(phones.map((one: any) => one.name), ["iPhone"]);
  assert.equal((await phone.go(`/phone/pc/${named.id}/state`)).status, 403);
  assert.equal((await phone.send(`/phone/pc/${named.id}/ask`, order)).status, 403);
});

test("its cookie opens nothing but this page", async () => {
  const value = phone.jar.get("marelle_phone_device")!;
  for (const refreshToken of [value, `page:${value}`]) {
    assert.equal((await fetch(`${base}/auth/refresh`, { method: "POST", body: JSON.stringify({ refreshToken }) })).status, 401);
  }
  // Another account signed in with the same browser is another phone
  const his = await browser("bob");
  his.jar.set("marelle_phone_device", value);
  assert.equal((await his.go(`/phone/pc/${named.id}/state`)).status, 401);
});

test("a game started from the phone page", async () => {
  const [{ id }] = (await ok(pc, "GET", "/profile/devices")).filter((one: any) => one.kind === "phone");
  await ok(pc, "PUT", "/profile/devices/mine", { remote: true, allowed: [id], games: ["steam:400", "steam:999"] });
  const off = await phone.text("/phone/game/steam/400");
  assert.doesNotMatch(off, /Lancer sur/);
  assert.match(off, /Salon &#60;1&#62; est éteint, ou Marelle/);
  await ok(ana, "POST", "/profile/games", { shop: "steam", objectId: "620" });
  assert.match(await phone.text("/phone/game/steam/620"), /Pas installé sur Salon &#60;1&#62;/);
  const { token } = await ok(pc, "POST", "/auth/realtime");
  const line = new WebSocket(`${base.replace("http", "ws")}/realtime`, { headers: { Authorization: `Bearer ${token}` } });
  await new Promise((done) => line.once("open", done));
  assert.match(await phone.text("/phone/game/steam/400"), /data-ask="[^"]*launch[^"]*">Lancer sur Salon &#60;1&#62;/);
  const itsPage = await phone.text("/phone/game/steam/400");
  assert.match(itsPage, /data-game="steam:400" data-close="Fermer le jeu"/);
  assert.doesNotThrow(() => new Function(/<script nonce="[^"]+">([\s\S]*)<\/script>/.exec(itsPage)![1]!));
  const page = await phone.text("/phone/pc");
  assert.match(page, new RegExp(`data-live="${named.id}"`));
  assert.match(page, /title="Portal"/);

  // A game that is on no PC: found, its versions asked, one of them chosen
  saveGames([{ shop: "steam", objectId: "620", title: "Portal 2" }], 1);
  assert.match(await phone.text("/phone/find?q=portal"), /href="\/phone\/find\/steam\/620"/);
  assert.match(await phone.text("/phone/game/steam/620"), /<a href="\/phone\/find\/steam\/620">Le télécharger/);
  const getPage = await phone.text("/phone/find/steam/620");
  assert.match(getPage, /data-versions="[^"]*620[^"]*">Voir les versions sur Salon &#60;1&#62;/);
  assert.match(await phone.text("/phone/find/steam/400"), /Déjà installé sur Salon/);
  assert.equal((await phone.go("/phone/find/launchbox/ext_dusk")).status, 303);
  const put = async (body: object) => phone.send(`/phone/pc/${named.id}/ask`, { shop: "steam", objectId: "620", ...body });
  const [asked, chosen] = ["b".repeat(32), "c".repeat(32)];
  assert.equal((await put({ id: asked, action: "versions" })).status, 200);
  assert.equal((await ok(pc, "POST", `/profile/commands/${asked}/take`)).action, "versions");
  const version = { id: "0a1b2c", title: "Portal 2 <v1>", source: "Mine", size: "8 GB", date: "2026-01-01", way: "Torrent", fits: true };
  await ok(pc, "PUT", `/profile/commands/${asked}`, { state: "done", versions: [{ ...version, uris: ["magnet:?x"] }, { ...version, id: "magnet:?x" }] });
  const heard = await (await phone.go(`/phone/order/${asked}`)).json();
  assert.deepEqual(heard.versions, [version]);
  for (const wrong of [undefined, "", "magnet:?x", "https://elsewhere.example/a"]) assert.equal((await put({ id: "d".repeat(32), action: "download", version: wrong })).status, 400);
  assert.equal((await put({ id: chosen, action: "download", version: version.id, title: "Other", path: "C:\\" })).status, 200);
  const taken = await ok(pc, "POST", `/profile/commands/${chosen}/take`);
  assert.deepEqual([taken.action, taken.objectId, taken.version, taken.title, taken.path], ["download", "620", "0a1b2c", undefined, undefined]);

  // The catalog of the ports, and a port to install on the PC
  const recomp = await phone.text("/phone/recomps/ext_dusk");
  assert.match(recomp, /data-ask="[^"]*install[^"]*ext_dusk[^"]*">Installer sur Salon/);
  await ok(pc, "PUT", "/profile/devices/mine", { games: ["steam:400", "launchbox:ext_dusk"], stories: { "steam:400": 4, "steam:620": 9 } });
  assert.match(await phone.text("/phone/recomps/ext_dusk"), /Déjà installé sur Salon/);
  assert.equal((await fetch(`${base}/profile/devices/mine`, { method: "PUT", headers: { Authorization: `Bearer ${pc.token}` }, body: JSON.stringify({ stories: { a: "9" } }) })).status, 400);

  // What to play tonight: only what is on the PC, with its button and why
  const tonight = await phone.text("/phone/tonight?hours=4");
  assert.match(tonight, /<b>Portal<\/b><\/a><span class="meta">Se finit d&#39;une traite<\/span><div class="acts"><button[^>]*data-ask="[^"]*launch/);
  assert.doesNotMatch(tonight, /Portal 2/);
  await ok(ana, "PUT", "/profile/games/steam/620/status", { status: "todo" });
  assert.match(await phone.text("/phone/tonight"), /À finir<\/h2>[\s\S]*Portal 2<\/b><\/a><span class="meta">Environ 9 h/);

  assert.equal((await phone.send(`/phone/pc/${named.id}/ask`, order, { origin: "http://elsewhere.example" })).status, 403);
  assert.equal((await phone.send(`/phone/pc/${named.id}/ask`, { ...order, action: "run" })).status, 400);
  assert.equal((await (await phone.send(`/phone/pc/${named.id}/ask`, order)).json()).state, "waiting");
  assert.equal((await ok(pc, "POST", `/profile/commands/${order.id}/take`)).action, "launch");
  await ok(pc, "PUT", `/profile/commands/${order.id}`, { state: "done" });
  assert.equal((await (await phone.go(`/phone/order/${order.id}`)).json()).state, "done");

  // The game's pause, and what has no game: a screenshot, a clip
  for (const [n, action] of ["hold", "screenshot", "clip", "unhold"].entries()) {
    const id = String(n).repeat(32);
    assert.equal((await phone.send(`/phone/pc/${named.id}/ask`, { ...order, id, action })).status, 200);
    const given = await ok(pc, "POST", `/profile/commands/${id}/take`);
    assert.deepEqual([given.action, given.objectId], [action, action.endsWith("hold") ? "400" : null]);
    await ok(pc, "PUT", `/profile/commands/${id}`, { state: "refused", reason: "online" });
  }
  assert.match(await phone.text("/phone/now"), /id="idle"/);
  const followed = await phone.text("/phone/now?game=steam:400");
  assert.match(followed, /id="note"/);
  assert.match(followed, /Les plus proches/);
  for (const text of [followed, await phone.text("/phone/pc")]) assert.doesNotThrow(() => new Function(/<script nonce="[^"]+">([\s\S]*)<\/script>/.exec(text)![1]!));
  assert.deepEqual(await (await phone.go("/phone/now/unlocked?game=steam:400")).json(), { count: 0 });
  assert.deepEqual(await (await phone.send("/phone/now/note", { game: "steam:400", text: "Au pont" })).json(), { saved: true });
  assert.match(await phone.text("/phone/now?game=steam:400"), /Au pont/);
  assert.equal((await phone.send("/phone/now/note", { game: "steam:999999", text: "x" })).status, 404);

  // Turned off and on from the page, once the PC said yes to that too
  assert.doesNotMatch(page, /power-off/);
  await ok(pc, "PUT", "/profile/devices/mine", { power: true, macs: ["02:00:00:00:00:01"] });
  assert.match(await phone.text("/phone/pc"), /data-sure="Éteindre le PC \?" data-ask="[^"]*power-off[^"]*">Éteindre</);
  assert.equal((await phone.send(`/phone/pc/${named.id}/wake`, {})).status, 409);
  assert.equal((await phone.send(`/phone/pc/${named.id}/wake`, {}, { origin: "http://elsewhere.example" })).status, 403);

  await ok(pc, "PUT", "/profile/devices/mine/state", { running: [], downloads: [] });
  assert.deepEqual(await (await phone.go(`/phone/pc/${named.id}/state`)).json(), { online: true, state: { running: [], downloads: [] } });
  await new Promise((done) => { line.once("close", done); line.close(); });
  await new Promise((done) => setTimeout(done, 60));
  assert.match(await phone.text("/phone/pc"), new RegExp(`data-wake="${named.id}">Allumer<`));
});

test("signed out, it is a phone no more", async () => {
  await phone.go("/phone/sign-out", { method: "POST" });
  assert.equal(phone.jar.size, 0);
  assert.equal((await ok(pc, "GET", "/profile/devices")).some((one: any) => one.kind === "phone"), false);
});

test("the scripts of the page can be read by a browser", async () => {
  const again = await browser("ana");
  for (const path of ["/phone/pc", "/phone/tonight", "/phone/recomps/ext_dusk", "/phone/find/steam/620"]) {
    const script = /<script nonce="[^"]+">([\s\S]*)<\/script>/.exec(await again.text(path))![1]!;
    assert.doesNotThrow(() => new Function(script), path);
  }
});

test("a game that runs beside the PCs is told by the page of this machine", async () => {
  assert.equal(besideAt("Salon|:47633/phone/console")?.at, "http://127.0.0.1:47633/phone/console/now");
  for (const bad of ["", "Salon", "Salon|https://example.com/phone/x", "Salon|:1@example.com/phone/x", "Salon|:47633/other"]) assert.equal(besideAt(bad), null, bad);
  const phone = await browser("ana");
  const heard: string[] = [];
  const beside = createServer((request, answer) => {
    heard.push(`${request.url} ${request.headers.cookie}`);
    answer.end(JSON.stringify({ title: "Astro", facts: "60 FPS", more: "no" }));
  });
  await new Promise<void>((done) => beside.listen(0, "127.0.0.1", done));
  const before = config.phoneLink;
  try {
    assert.deepEqual(await (await phone.go("/phone/now/beside")).json(), {});
    config.phoneLink = `Salon|:${(beside.address() as AddressInfo).port}/phone/console`;
    assert.match(await phone.text("/phone/now"), /id="beside"[^>]*data-name="Salon"/);
    assert.deepEqual(await (await phone.go("/phone/now/beside")).json(), { title: "Astro", facts: "60 FPS" });
    assert.deepEqual(heard, [`/phone/console/now marelle_phone=${phone.jar.get("marelle_phone")}`]);
    assert.equal((await fetch(`${base}/phone/now/beside`)).status, 401);
  } finally {
    config.phoneLink = before;
    await new Promise((done) => beside.close(done));
  }
  assert.deepEqual(await (await phone.go("/phone/now/beside")).json(), {});
});
