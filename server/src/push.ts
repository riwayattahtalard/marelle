// Notifications of the phone page: Web Push (RFC 8030), its text encrypted for
// that phone alone (RFC 8291) and signed with this server's own key (RFC 8292).
// Apple's, Google's, Mozilla's or Microsoft's service carries them, and can
// read nothing of them.

import { createCipheriv, createECDH, createHmac, createPrivateKey, generateKeyPairSync, randomBytes, sign } from "node:crypto";
import { db, type Row } from "./db.ts";
import { freeGames } from "./free-games.ts";
import { ApiError } from "./http.ts";
import { achievementsOf, findRow, gameAssets } from "./library.ts";
import { portOf, readyFor } from "./ports.ts";
import { logError, nowIso, parseJson } from "./util.ts";

/** What a phone can be told; each one is its player's choice. */
export const KINDS = ["ready", "achievements", "prices", "free", "releases", "messages", "voice", "battery", "saves", "console", "server"] as const;
export type Kind = (typeof KINDS)[number];
export interface Note { title: string; body: string; /** The page it opens. */ to: string; /** A newer one takes the place of the one with the same tag. */ tag: string }
type Words = Record<"fr" | "en", Note>;

const DAY = 24 * 60 * 60;
const LONGEST_WAIT = 15_000;
/** Nobody reads this address: the services ask for one to write to. */
const CONTACT = "https://github.com/riwayattahtalard/marelle";
/** The only services a browser can name: this server sends nowhere else. */
const SERVICES = /^(web\.push\.apple\.com|[\w-]+\.push\.apple\.com|fcm\.googleapis\.com|updates\.push\.services\.mozilla\.com|[\w-]+\.notify\.windows\.com)$/;

const b64 = (bytes: Buffer) => bytes.toString("base64url");
const bytesOf = (text: unknown) => Buffer.from(typeof text === "string" ? text : "", "base64url");

// ---- this server's key

interface Key { x: string; y: string; d: string }
function key(): Key {
  const row = db.get("SELECT value FROM meta WHERE key = 'push-key'");
  if (row) return JSON.parse(row.value) as Key;
  const { x, y, d } = generateKeyPairSync("ec", { namedCurve: "P-256" }).privateKey.export({ format: "jwk" });
  const made = { x: x!, y: y!, d: d! };
  db.run("INSERT INTO meta (key, value) VALUES ('push-key', ?)", JSON.stringify(made));
  return made;
}
const publicKeyOf = ({ x, y }: Key) => b64(Buffer.concat([Buffer.from([4]), bytesOf(x), bytesOf(y)]));
/** What a browser subscribes with. */
export const publicKey = () => publicKeyOf(key());

export function authorization(endpoint: string, now = Date.now()) {
  const own = key();
  const part = (value: object) => b64(Buffer.from(JSON.stringify(value)));
  const text = `${part({ typ: "JWT", alg: "ES256" })}.${part({ aud: new URL(endpoint).origin, exp: Math.floor(now / 1000) + DAY / 2, sub: CONTACT })}`;
  const privateKey = createPrivateKey({ key: { kty: "EC", crv: "P-256", ...own }, format: "jwk" });
  return `vapid t=${text}.${b64(sign("sha256", Buffer.from(text), { key: privateKey, dsaEncoding: "ieee-p1363" }))}, k=${publicKeyOf(own)}`;
}

// ---- the text

const hmac = (secret: Buffer, ...parts: Buffer[]) => createHmac("sha256", secret).update(Buffer.concat(parts)).digest();

/** `once`: the pair of keys and the salt of this message; the tests give theirs. */
export function encrypt(text: string, phoneKey: Buffer, auth: Buffer, once: { secret?: Buffer; salt?: Buffer } = {}): Buffer {
  const pair = createECDH("prime256v1");
  if (once.secret) pair.setPrivateKey(once.secret);
  else pair.generateKeys();
  const mine = pair.getPublicKey();
  const salt = once.salt ?? randomBytes(16);
  const one = Buffer.from([1]);
  const shared = hmac(hmac(auth, pair.computeSecret(phoneKey)), Buffer.from("WebPush: info\0"), phoneKey, mine, one);
  const secret = hmac(salt, shared);
  const cipher = createCipheriv("aes-128-gcm", hmac(secret, Buffer.from("Content-Encoding: aes128gcm\0"), one).subarray(0, 16), hmac(secret, Buffer.from("Content-Encoding: nonce\0"), one).subarray(0, 12));
  const size = Buffer.alloc(5);
  size.writeUInt32BE(4096);
  size[4] = mine.length;
  // 2: the last record, with nothing to fill it up
  return Buffer.concat([salt, size, mine, cipher.update(Buffer.concat([Buffer.from(text), Buffer.from([2])])), cipher.final(), cipher.getAuthTag()]);
}

// ---- the phones

const kindsOf = (value: unknown) => KINDS.filter((kind) => Array.isArray(value) && value.includes(kind));

/** `phone`: a device of the account, whose going takes this away. */
export function subscribe(phone: Row, locale: string, body: any) {
  const endpoint = String(body?.endpoint ?? "");
  const url = endpoint.length <= 1000 && URL.canParse(endpoint) ? new URL(endpoint) : null;
  if (!url || url.protocol !== "https:" || url.port || url.username || !SERVICES.test(url.hostname)) throw new ApiError(400, "push/bad-endpoint");
  const [phoneKey, auth] = [bytesOf(body.keys?.p256dh), bytesOf(body.keys?.auth)];
  if (phoneKey.length !== 65 || phoneKey[0] !== 4 || auth.length !== 16) throw new ApiError(400, "push/bad-keys");
  try {
    encrypt("", phoneKey, auth);
  } catch {
    throw new ApiError(400, "push/bad-keys");
  }
  // One phone, one subscription: its browser gives another address at times
  db.tx(() => {
    db.run("DELETE FROM push_phones WHERE token_hash = ? OR endpoint = ?", phone.token_hash, endpoint);
    db.run("INSERT INTO push_phones (token_hash, user_id, endpoint, phone_key, auth, kinds, locale) VALUES (?, ?, ?, ?, ?, ?, ?)", phone.token_hash, phone.user_id, endpoint, b64(phoneKey), b64(auth), JSON.stringify(kindsOf(body.kinds)), locale === "fr" ? "fr" : "en");
  });
}
export const unsubscribe = (phone: Row) => void db.run("DELETE FROM push_phones WHERE token_hash = ?", phone.token_hash);
export function subscriptionOf(phone: Row | undefined): Kind[] | null {
  const row = phone && db.get("SELECT kinds FROM push_phones WHERE token_hash = ?", phone.token_hash);
  return row ? kindsOf(parseJson(row.kinds, [])) : null;
}

/** How a message leaves; the tests put theirs. */
export const post = { send: (url: string, init: RequestInit): Promise<{ status: number }> => fetch(url, init) };

async function send(row: Row, note: Note) {
  const text = JSON.stringify({ ...note, title: note.title.slice(0, 120), body: note.body.slice(0, 400) });
  const answer = await post.send(row.endpoint, {
    method: "POST",
    // A service that sends elsewhere isn't followed there
    redirect: "error",
    signal: AbortSignal.timeout(LONGEST_WAIT),
    headers: { Authorization: authorization(row.endpoint), "Content-Encoding": "aes128gcm", "Content-Type": "application/octet-stream", TTL: String(DAY), Urgency: "normal" },
    body: new Uint8Array(encrypt(text, bytesOf(row.phone_key), bytesOf(row.auth))),
  });
  // The page was taken off the phone, or its notifications turned off there
  if (answer.status === 404 || answer.status === 410) db.run("DELETE FROM push_phones WHERE endpoint = ?", row.endpoint);
  else if (answer.status >= 300) throw new Error(`the service answered ${answer.status}`);
}

/** Tells the phones of a player that asked for this kind. Never in the way of what called it. */
export async function push(userId: string, kind: Kind | null, words: Words, only?: string): Promise<number> {
  const rows = db.all("SELECT * FROM push_phones WHERE user_id = ?", userId).filter((row) => (!only || row.token_hash === only) && (!kind || kindsOf(parseJson(row.kinds, [])).includes(kind)));
  const sent = await Promise.all(rows.map((row) => send(row, words[row.locale as "fr" | "en"]).then(() => true, (error) => {
    logError("Notification of a phone", error);
    return false;
  })));
  return sent.filter(Boolean).length;
}
export const tell = (userId: string, kind: Kind, words: Words) => void push(userId, kind, words).catch((error) => logError("Notification of a phone", error));

// ---- what is told

export async function nameOf(userId: string, shop: string, objectId: string): Promise<string> {
  await readyFor([objectId]);
  return portOf(objectId)?.name ?? gameAssets(shop, objectId, findRow(userId, shop, objectId)?.title ?? null).title;
}
const pageOf = (shop: string, objectId: string) => `/phone/game/${encodeURIComponent(shop)}/${encodeURIComponent(objectId)}`;

const JUST_NOW = 10 * 60_000;
/** Those of `names` unlocked a moment ago: what an account brings in is old. */
export async function tellAchievements(userId: string, shop: string, objectId: string, fresh: { name: string; at: number }[]) {
  const names = fresh.filter((one) => Math.abs(Date.now() - one.at) < JUST_NOW).map((one) => one.name.toUpperCase());
  if (!names.length || !db.get("SELECT 1 FROM push_phones WHERE user_id = ? AND kinds LIKE '%\"achievements\"%'", userId)) return;
  const title = await nameOf(userId, shop, objectId);
  const words = async (locale: string) => {
    const known = new Map((await achievementsOf(shop, objectId, locale).catch(() => [])).map((one) => [one.name.toUpperCase(), one.displayName]));
    return names.slice(0, 3).map((name) => known.get(name) ?? name).join(", ") + (names.length > 3 ? "…" : "");
  };
  const note = { title, to: `${pageOf(shop, objectId)}/achievements`, tag: `achievement:${shop}:${objectId}:${names[0]}` };
  const many = names.length > 1;
  tell(userId, "achievements", {
    fr: { ...note, body: `${many ? `${names.length} succès obtenus` : "Succès obtenu"} : ${await words("fr")}` },
    en: { ...note, body: `${many ? `${names.length} achievements unlocked` : "Achievement unlocked"}: ${await words("en")}` },
  });
}

/** A game that a PC has and hadn't. Many at once: a new disk, or a first look. */
export async function tellReady(pc: Row, before: Record<string, number>, after: Record<string, number>) {
  const fresh = Object.keys(after).filter((game) => !Object.hasOwn(before, game));
  if (!Object.keys(before).length || !fresh.length || fresh.length > 3) return;
  for (const game of fresh) {
    const [shop, ...rest] = game.split(":");
    const title = await nameOf(pc.user_id, shop!, rest.join(":"));
    const note = { title, to: pageOf(shop!, rest.join(":")), tag: `ready:${game}` };
    tell(pc.user_id, "ready", { fr: { ...note, body: `Prêt à jouer sur ${pc.name}.` }, en: { ...note, body: `Ready to play on ${pc.name}.` } });
  }
}

const TOLD = "push-free";
/** The games given away that no phone was told of yet. */
export async function tellFreeGames(ask = freeGames) {
  const players = db.all("SELECT DISTINCT user_id FROM push_phones WHERE kinds LIKE '%\"free\"%'");
  if (!players.length) return;
  const games = await ask();
  if (!games.length) return;
  const row = db.get("SELECT value FROM meta WHERE key = ?", TOLD);
  const told = new Set(parseJson<string[]>(row?.value ?? "[]", []));
  const idOf = (game: { store: string; id: string }) => `${game.store}:${game.id}`;
  const fresh = games.filter((game) => !told.has(idOf(game)));
  if (!fresh.length) return;
  db.run("INSERT INTO meta (key, value) VALUES (?, ?) ON CONFLICT DO UPDATE SET value = excluded.value", TOLD, JSON.stringify([...told, ...fresh.map(idOf)].slice(-300)));
  // The first look only learns what is there: it is no news
  if (!row) return;
  const titles = fresh.slice(0, 4).map((game) => game.title).join(", ") + (fresh.length > 4 ? "…" : "");
  const note = { body: titles, to: "/phone/wishes", tag: "free" };
  const words: Words = fresh.length === 1
    ? { fr: { ...note, title: "Un jeu gratuit en ce moment" }, en: { ...note, title: "A game is free right now" } }
    : { fr: { ...note, title: `${fresh.length} jeux gratuits en ce moment` }, en: { ...note, title: `${fresh.length} games are free right now` } };
  for (const player of players) tell(player.user_id, "free", words);
}

export function startPush() {
  const look = () => void tellFreeGames().catch((error) => logError(`Free games at ${nowIso()}`, error));
  setTimeout(look, 5 * 60_000).unref();
  setInterval(look, 3 * 60 * 60_000).unref();
}
