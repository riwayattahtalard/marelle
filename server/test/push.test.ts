import { account, base, call, db, ok } from "./setup.ts";
import assert from "node:assert/strict";
import { createDecipheriv, createECDH, createHmac, createPublicKey, verify } from "node:crypto";
import { test } from "node:test";
import { config } from "../src/config.ts";
import { checkPorts } from "../src/calendar.ts";
import { keep } from "../src/catalogue/games.ts";
import { encrypt, post, publicKey, tellFreeGames } from "../src/push.ts";
import { tellAbsence, tellTroubles } from "../src/watch.ts";

const from = (text: string) => Buffer.from(text, "base64url");
const settle = () => new Promise((done) => setTimeout(done, 60));

/** A phone: its page's cookies, its keys, and what its service was sent. */
async function phone(login: string, id: string) {
  const response = await fetch(`${base}/phone/sign-in`, { method: "POST", redirect: "manual", body: new URLSearchParams({ login, password: "correct horse" }) });
  let cookie = response.headers.get("set-cookie")!.split(";")[0]!;
  const pair = createECDH("prime256v1");
  const key = pair.generateKeys();
  const auth = Buffer.alloc(16, 7);
  const endpoint = `https://web.push.apple.com/${id}`;
  const send = async (path: string, body: object, headers: Record<string, string> = { origin: base }) => {
    const answer = await fetch(`${base}/phone/notifications${path}`, { method: "POST", headers: { cookie, "Content-Type": "application/json", "Accept-Language": "fr", ...headers }, body: JSON.stringify(body) });
    const more = answer.headers.getSetCookie().map((one) => one.split(";")[0]);
    if (more.length) cookie = [cookie, ...more].join("; ");
    return { status: answer.status, body: (await answer.json()) as any };
  };
  const open = (message: Buffer) => {
    const [salt, server, sealed] = [message.subarray(0, 16), message.subarray(21, 86), message.subarray(86)];
    const hmac = (secret: Buffer, ...parts: (Buffer | string)[]) => createHmac("sha256", secret).update(Buffer.concat(parts.map((part) => Buffer.from(part as string)))).digest();
    const one = Buffer.from([1]);
    const secret = hmac(salt, hmac(hmac(auth, pair.computeSecret(server)), "WebPush: info\0", key, server, one));
    const plain = createDecipheriv("aes-128-gcm", hmac(secret, "Content-Encoding: aes128gcm\0", one).subarray(0, 16), hmac(secret, "Content-Encoding: nonce\0", one).subarray(0, 12));
    plain.setAuthTag(sealed.subarray(-16));
    const text = Buffer.concat([plain.update(sealed.subarray(0, -16)), plain.final()]);
    return JSON.parse(text.subarray(0, -1).toString());
  };
  return { endpoint, send, open, page: async () => (await fetch(`${base}/phone/notifications`, { headers: { cookie, "Accept-Language": "fr" } })).text(), keys: { p256dh: key.toString("base64url"), auth: auth.toString("base64url") } };
}

const sent: { url: string; init: RequestInit }[] = [];
let answer = 201;
post.send = async (url, init) => {
  sent.push({ url, init });
  return { status: answer };
};
const ana = await account("ana");
const bob = await account("bob");
const iphone = await phone("ana", "one");
const last = () => iphone.open(Buffer.from(sent.at(-1)!.init.body as Uint8Array));

test("the text is encrypted as RFC 8291 shows", () => {
  const out = encrypt("When I grow up, I want to be a watermelon", from("BCVxsr7N_eNgVRqvHtD0zTZsEc6-VV-JvLexhqUzORcxaOzi6-AYWXvTBHm4bjyPjs7Vd8pZGH6SRpkNtoIAiw4"), from("BTBZMqHH6r4Tts7J_aSIgg"), {
    secret: from("yfWPiYE-n46HLnH0KqZOF1fJJU3MYrct3AELtAQ-oRw"), salt: from("DGv6ra1nlYgDCS1FRnbzlw"),
  });
  assert.equal(out.toString("base64url"), "DGv6ra1nlYgDCS1FRnbzlwAAEABBBP4z9KsN6nGRTbVYI_c7VJSPQTBtkgcy27mlmlMoZIIgDll6e3vCYLocInmYWAmS6TlzAC8wEqKK6PBru3jl7A_yl95bQpu6cVPTpK4Mqgkf1CXztLVBSt2Ks3oZwbuwXPXLWyouBWLVWGNWQexSgSxsj_Qulcy4a-fN");
});

test("a phone turns them on, for what it chose, and gets a signed test", async () => {
  assert.match(await iphone.page(), /Me prévenir quand/);
  const all = { endpoint: iphone.endpoint, keys: iphone.keys, kinds: ["ready", "free", "messages", "odd"] };
  assert.equal((await iphone.send("", all, { origin: "http://elsewhere" })).status, 403);
  for (const endpoint of ["http://web.push.apple.com/x", "https://127.0.0.1/x", "https://web.push.apple.com.evil.example/x", "https://web.push.apple.com:8443/x"]) {
    assert.equal((await iphone.send("", { ...all, endpoint })).status, 400, endpoint);
  }
  assert.equal((await iphone.send("", { ...all, keys: { p256dh: "AAAA", auth: "AAAA" } })).status, 400);
  assert.equal((await iphone.send("", all)).status, 200);
  assert.deepEqual((await iphone.send("/test", {})).body, { sent: true });
  assert.equal(last().body, "Les notifications marchent.");
  const { Authorization, TTL } = sent.at(-1)!.init.headers as Record<string, string>;
  const [, head, claims, signature, key] = /^vapid t=([\w-]+)\.([\w-]+)\.([\w-]+), k=([\w-]+)$/.exec(Authorization!)!;
  assert.equal(key, publicKey());
  assert.equal(TTL, "86400");
  assert.equal(JSON.parse(from(claims!).toString()).aud, "https://web.push.apple.com");
  const point = from(key!);
  const own = createPublicKey({ key: { kty: "EC", crv: "P-256", x: point.subarray(1, 33).toString("base64url"), y: point.subarray(33).toString("base64url") }, format: "jwk" });
  assert.ok(verify("sha256", Buffer.from(`${head}.${claims}`), { key: own, dsaEncoding: "ieee-p1363" }, from(signature!)));
});

test("a game that is ready on a PC is told, not a first look", async () => {
  const pc = await ok(ana, "POST", "/auth/device", { refreshToken: ana.refresh, kind: "pc", name: "PC GAMER", version: "5.0.24" });
  const it = { ...ana, token: pc.accessToken };
  const before = sent.length;
  await ok(it, "PUT", "/profile/devices/mine", { installed: { "steam:400": 1 } });
  await settle();
  assert.equal(sent.length, before);
  await ok(it, "PUT", "/profile/devices/mine", { installed: { "steam:400": 1, "steam:620": 2 } });
  await settle();
  assert.equal(sent.length, before + 1);
  assert.deepEqual(last(), { title: "Portal 2", body: "Prêt à jouer sur PC GAMER.", to: "/phone/game/steam/620", tag: "ready:steam:620" });
});

test("a friend's message is told, and what wasn't chosen isn't", async () => {
  await ok(bob, "POST", "/profile/friend-requests", { friendCode: ana.id });
  await ok(ana, "PATCH", `/profile/friend-requests/${bob.id}`, { requestState: "ACCEPTED" });
  await ok(bob, "POST", `/profile/chats/${ana.id}/messages`, { body: "On joue ?", clientNonce: "n1" });
  await settle();
  assert.deepEqual([last().title, last().body, last().to], ["bob", "On joue ?", `/phone/friends/${bob.id}`]);
  const game = { store: "epic" as const, id: "a", title: "Celeste", url: "", imageUrl: null, until: null };
  const before = sent.length;
  await tellFreeGames(async () => [game]);
  await settle();
  assert.equal(sent.length, before, "the first look learns");
  await tellFreeGames(async () => [game, { ...game, id: "b", title: "Hades" }]);
  await settle();
  assert.deepEqual([last().title, last().body], ["Un jeu gratuit en ce moment", "Hades"]);
  await iphone.send("", { endpoint: iphone.endpoint, keys: iphone.keys, kinds: ["ready"] });
  await tellFreeGames(async () => [{ ...game, id: "c" }]);
  await settle();
  assert.equal(sent.length, before + 1);
});

test("what the PC and the server have to say, each once", async () => {
  await iphone.send("", { endpoint: iphone.endpoint, keys: iphone.keys, kinds: ["achievements", "battery", "saves", "server", "releases"] });
  const pc = { ...ana, token: (await ok(ana, "POST", "/auth/device", { refreshToken: ana.refresh, kind: "pc", name: "ROG", version: "1" })).accessToken };
  const alert = (body: object, who = pc) => call(who, "POST", "/profile/devices/mine/alerts", body);
  const told = async (work: () => unknown) => {
    const before = sent.length;
    await work();
    await settle();
    return sent.slice(before).map((one) => iphone.open(Buffer.from(one.init.body as Uint8Array)).body);
  };
  assert.deepEqual(await told(() => alert({ kind: "battery", percent: 14 })), ["Plus que 14 % de batterie."]);
  assert.deepEqual(await told(() => alert({ kind: "save", shop: "steam", objectId: "400" })), ["Sa sauvegarde n'a pas pu être copiée depuis ROG."]);
  const cup = { kind: "console", name: "Console", what: "trophies", title: "Astro", won: 2, earned: 5, total: 63 };
  await iphone.send("", { endpoint: iphone.endpoint, keys: iphone.keys, kinds: ["achievements", "battery", "saves", "console", "server", "releases"] });
  assert.deepEqual(await told(() => alert(cup)), ["2 trophées gagnés, 5 sur 63."]);
  assert.deepEqual(await told(() => alert(cup)), [], "another PC saw it too");
  assert.deepEqual(await told(() => alert({ kind: "console", name: "Console", what: "room", free: 41 })), ["Presque pleine : il reste 41 Go."]);
  for (const body of [{ ...cup, won: "2" }, { ...cup, what: "text" }, { kind: "console", what: "heat", degrees: 80 }]) assert.equal((await alert(body)).status, 400);
  for (const body of [{ kind: "text", body: "x" }, { kind: "battery", percent: 400 }, {}]) assert.equal((await alert(body)).status, 400);
  assert.equal((await alert({ kind: "battery", percent: 5 }, ana)).status, 403, "no device");

  await ok(ana, "POST", "/profile/games", { shop: "steam", objectId: "400" });
  const { id } = await ok(ana, "GET", "/profile/games/steam/400");
  const put = (achievements: object[]) => ok(ana, "PUT", "/profile/games/achievements", { id, achievements });
  keep("achievements:400:fr", [{ name: "FIRST", displayName: "Premier", points: 1 }]);
  assert.deepEqual(await told(() => put([{ name: "RARE", unlockTime: 1_700_000_000_000 }])), [], "an old one");
  assert.deepEqual(await told(() => put([{ name: "first", unlockTime: Date.now() }])), ["Succès obtenu : Premier"]);
  assert.deepEqual(await told(() => put([{ name: "FIRST", unlockTime: Date.now() }])), [], "had already");

  const hour = 60 * 60_000;
  const start = Date.now();
  assert.deepEqual(await told(() => tellAbsence(start)), [], "the first start");
  assert.deepEqual(await told(() => tellAbsence(start + hour / 10)), [], "an update");
  assert.match((await told(() => tellAbsence(start + 3 * hour)))[0]!, /^Il était arrêté du /);
  assert.deepEqual(await told(() => tellTroubles(start, 0.01)), ["Sa carte est presque pleine."]);
  assert.deepEqual(await told(() => tellTroubles(start, 0.01)), []);

  const port = { name: "Dusk", cover: null, game: "Twilight", origin: "GameCube", short: "", blurb: "", version: "", size: "", needs: "", released: "", pc: false };
  const ports = { dusk: { ...port, soon: true }, dawn: { ...port, name: "Dawn", soon: true } } as Record<string, object>;
  keep("ports", ports);
  assert.deepEqual(await told(checkPorts), []);
  assert.deepEqual((await ok(ana, "GET", "/profile/calendar")).ports.map((one: any) => one.title), ["Dusk", "Dawn"]);
});

test("it stops: turned off, gone from the phone, signed out", async () => {
  const count = () => db.get("SELECT COUNT(*) AS n FROM push_phones")!.n;
  const on = () => iphone.send("", { endpoint: iphone.endpoint, keys: iphone.keys, kinds: ["ready"] });
  await iphone.send("/off", {});
  assert.equal(count(), 0);
  await on();
  answer = 410;
  assert.deepEqual((await iphone.send("/test", {})).body, { sent: true });
  answer = 201;
  assert.equal(count(), 0);
  await on();
  db.run("DELETE FROM sessions WHERE token_hash IN (SELECT token_hash FROM push_phones)");
  assert.equal(count(), 0);
});

test("only this machine's proxy is believed", async () => {
  const link = async () => (await call(ana, "GET", "/")).status;
  assert.equal(await link(), 200);
  const setCookie = async () => (await fetch(`${base}/phone/sign-in`, { method: "POST", redirect: "manual", headers: { "X-Forwarded-Proto": "https" }, body: new URLSearchParams({ login: "ana", password: "correct horse" }) })).headers.get("set-cookie")!;
  assert.doesNotMatch(await setCookie(), /Secure/);
  config.trustProxy = "local";
  assert.match(await setCookie(), /Secure/);
  config.trustProxy = false;
});
