import { account, base, ok } from "./setup.ts";
import assert from "node:assert/strict";
import { test } from "node:test";
import { WebSocket } from "ws";
import { startSession } from "../src/auth.ts";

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
const order = { id: "a".repeat(32), action: "launch", shop: "steam", objectId: "400" };
const phone = await browser("ana");

test("an iPhone becomes a phone of the account, once, and the PC decides", async () => {
  assert.match(await phone.text("/phone/game/steam/400"), /<a href="\/phone\/pc">Pour lancer/);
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

  assert.equal((await phone.send(`/phone/pc/${named.id}/ask`, order, { origin: "http://elsewhere.example" })).status, 403);
  assert.equal((await phone.send(`/phone/pc/${named.id}/ask`, { ...order, action: "run" })).status, 400);
  assert.equal((await (await phone.send(`/phone/pc/${named.id}/ask`, order)).json()).state, "waiting");
  assert.equal((await ok(pc, "POST", `/profile/commands/${order.id}/take`)).action, "launch");
  await ok(pc, "PUT", `/profile/commands/${order.id}`, { state: "done" });
  assert.equal((await (await phone.go(`/phone/order/${order.id}`)).json()).state, "done");

  await ok(pc, "PUT", "/profile/devices/mine/state", { running: [], downloads: [] });
  assert.deepEqual(await (await phone.go(`/phone/pc/${named.id}/state`)).json(), { online: true, state: { running: [], downloads: [] } });
  line.close();
});

test("signed out, it is a phone no more", async () => {
  await phone.go("/phone/sign-out", { method: "POST" });
  assert.equal(phone.jar.size, 0);
  assert.equal((await ok(pc, "GET", "/profile/devices")).some((one: any) => one.kind === "phone"), false);
});

test("the scripts of the page can be read by a browser", async () => {
  const again = await browser("ana");
  const script = /<script nonce="[^"]+">([\s\S]*)<\/script>/.exec(await again.text("/phone/pc"))![1]!;
  assert.doesNotThrow(() => new Function(script));
});
