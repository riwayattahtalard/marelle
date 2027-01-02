import { account, base, ok } from "./setup.ts";
import assert from "node:assert/strict";
import { test } from "node:test";
import { cached, keep } from "../src/catalogue/games.ts";

const [ana, bob, eve] = [await account("ana"), await account("bob"), await account("eve")];
async function browser(login: string) {
  const signed = await fetch(`${base}/phone/sign-in`, { method: "POST", redirect: "manual", headers: { origin: base }, body: new URLSearchParams({ login, password: "correct horse" }) });
  const cookie = signed.headers.getSetCookie().map((line) => line.split(";")[0]).join("; ");
  const go = (path: string, init: RequestInit = {}) => fetch(base + path, { redirect: "manual", ...init, headers: { cookie, origin: base, "Accept-Language": "fr", ...init.headers } });
  return { go, text: async (path: string) => (await go(path)).text(), form: (path: string, values: Record<string, string>) => go(path, { method: "POST", body: new URLSearchParams(values) }), send: (path: string, body: object, headers = {}) => go(path, { method: "POST", body: JSON.stringify(body), headers }) };
}
const [anas, bobs, eves] = [await browser("ana"), await browser("bob"), await browser("eve")];

test("a friend asked by their username, then accepted, from the phone", async () => {
  assert.match((await anas.form("/phone/friends/add", { code: "nobody" })).headers.get("location")!, /user%2Fnot-found/);
  assert.match(await anas.text("/phone/friends?said=user%2Fnot-found"), /Personne n&#39;a ce code|Personne n'a ce code/);
  assert.match(await anas.text("/phone/friends?said=%3Cscript%3E"), /La demande n'est pas partie/);
  assert.equal((await anas.form("/phone/friends/add", { code: "bob" })).headers.get("location"), "/phone/friends?said=done");
  assert.match(await bobs.text("/phone/friends"), /Demandes reçues/);
  await bobs.form(`/phone/friends/${ana.id}/request`, { answer: "ACCEPTED" });
  assert.equal((await ok(ana, "GET", "/profile/friends")).totalFriends, 1);
  // Answered twice: nothing breaks
  assert.equal((await bobs.form(`/phone/friends/${ana.id}/request`, { answer: "ACCEPTED" })).status, 303);
});

test("messages go both ways, once, and count until they are read", async () => {
  const at = `/phone/friends/${bob.id}`;
  const message = { body: "<b>Salut</b>", clientNonce: "n1" };
  for (let i = 0; i < 2; i++) assert.equal((await anas.send(`${at}/messages`, message)).status, 200);
  assert.equal((await anas.send(`${at}/messages`, message, { origin: "http://elsewhere.example" })).status, 403);
  const list = await bobs.text("/phone/friends");
  assert.match(list, /Amis \(1\)/);
  assert.match(list, /&#60;b&#62;Salut/);
  const got = await (await bobs.go(`/phone/friends/${ana.id}/messages`)).json();
  assert.deepEqual(got.messages.map((one: any) => one.body), ["<b>Salut</b>"]);
  assert.equal(got.unreadCount, 1);
  await bobs.send(`/phone/friends/${ana.id}/read`, { seq: got.messages[0].seq });
  assert.doesNotMatch(await bobs.text("/phone/friends"), /Amis \(1\)/);
  const page = await bobs.text(`/phone/friends/${ana.id}`);
  assert.match(page, /data-quick>J&#39;arrive<|data-quick>J'arrive</);
  assert.doesNotThrow(() => new Function(/<script nonce="[^"]+">([\s\S]*)<\/script>/.exec(page)![1]!));
});

test("somebody else reads and writes nothing", async () => {
  assert.equal((await eves.go(`/phone/friends/${ana.id}`)).status, 303);
  assert.equal((await eves.go(`/phone/friends/${ana.id}/messages`)).status, 403);
  assert.equal((await eves.send(`/phone/friends/${ana.id}/messages`, { body: "x", clientNonce: "n" })).status, 403);
  assert.equal((await fetch(`${base}/phone/friends/${bob.id}/messages`)).status, 401);
  assert.ok(eve.id);
});

test("the achievements of a game, the secret ones kept secret", async () => {
  await ok(ana, "POST", "/profile/games", { shop: "steam", objectId: "400" });
  keep("achievements:400:fr", cached("achievements:400:en"));
  const { id } = (await ok(ana, "GET", "/profile/games/steam/400"));
  await ok(ana, "PUT", "/profile/games/achievements", { id, achievements: [{ name: "FIRST", unlockTime: 1_700_000_000_000 }] });
  const page = await anas.text("/phone/game/steam/400/achievements");
  assert.match(page, /Obtenus \(1\)<\/h2>[\s\S]*First[\s\S]*À obtenir \(1\)[\s\S]*Succès caché/);
  assert.doesNotMatch(page, /Rare<\/b>/);
  assert.match(await anas.text("/phone/game/steam/400"), /\/achievements">Voir les succès/);
});
