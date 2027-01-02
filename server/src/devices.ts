// The devices of an account: PCs that say what is installed, phones that ask
// them to do something. A device is one session, so taking it away signs it
// out. What a PC is doing and what it is asked stay in memory: nothing is
// written to the card, and nothing waits for a PC that was off.

import { ACCESS_SECONDS, deviceOf, endSession, requireUser, signToken, startSession } from "./auth.ts";
import { db, type Row } from "./db.ts";
import { ApiError, rateLimit, str, type Ctx } from "./http.ts";
import { isDeviceOnline, publish, publishTo } from "./realtime.ts";
import { tellReady } from "./push.ts";
import { tellStories } from "./stories.ts";
import { logError, longId, parseJson, sha256, shortId } from "./util.ts";
import { MAC, wake } from "./wake.ts";

const COMMAND_MS = 60_000;
const KEPT_MS = 10 * 60_000;
const PAIR_MS = 2 * 60_000;
/** A PC goes on telling what it does this long after a phone looked. */
const WATCH_MS = 10_000;
const MAX_GAMES = 5000;

/** All a phone can ask for. The value says whether a game or a port goes with it. */
const ACTIONS: Record<string, boolean> = {
  launch: true,
  close: true,
  // Puts the running game to sleep and wakes it
  hold: true,
  unhold: true,
  // Of whatever game is in front on the PC
  screenshot: false,
  clip: false,
  stream: true,
  "download-pause": true,
  "download-resume": true,
  "download-first": true,
  "download-cancel": true,
  versions: true,
  download: true,
  install: true,
  update: true,
  "update-all": false,
  share: true,
  suspend: false,
  "power-off": false,
};
/** What a PC can ask of another one: to lend a game, and to install a port. */
const BETWEEN_PCS = ["share", "install"];
/** These ask for a second yes from the PC. */
const POWER = ["suspend", "power-off"];
const ENDS = ["done", "refused", "failed"];

interface Command {
  id: string; userId: string; from: string; to: string; action: string; shop?: string; objectId?: string;
  /** Of a download: the id the PC gave one of its versions */
  version?: string;
  versions?: object[];
  at: number; state: "waiting" | "taken" | "done" | "refused" | "failed"; reason: string | null;
}
const commands = new Map<string, Command>();
const states = new Map<string, { at: number; state: object }>();
const watched = new Map<string, number>();
const pairs = new Map<string, { userId: string; from: string; until: number }>();

setInterval(() => {
  const now = Date.now();
  for (const [id, command] of commands) if (now - command.at > KEPT_MS) commands.delete(id);
  for (const [code, pair] of pairs) if (now > pair.until) pairs.delete(code);
  for (const [id, seen] of watched) if (now - seen > KEPT_MS) {
    watched.delete(id);
    states.delete(id);
  }
}, 60_000).unref();

const kindOf = (value: unknown) => {
  if (value !== "pc" && value !== "phone") throw new ApiError(400, "device/bad-kind");
  return value;
};
export const changed = (userId: string) => publish(userId, "devicesChanged", {});

/** Names the device of a session. Again: the same one, up to date. */
export const register = (refreshToken: string, body: Row) => registerSession(sha256(refreshToken), body);
export function registerSession(hash: string, body: Row) {
  const session = db.get("SELECT user_id FROM sessions WHERE token_hash = ?", hash);
  if (!session) throw new ApiError(401, "auth/invalid-refresh-token");
  const kind = kindOf(body.kind);
  const name = str(body.name, "device/bad-name", 60);
  const version = str(body.version, "device/bad-version", 40);
  const known = db.get("SELECT id FROM devices WHERE token_hash = ?", hash);
  const id: string = known?.id ?? shortId(16);
  if (known) db.run("UPDATE devices SET kind = ?, name = ?, version = ?, seen_at = ? WHERE id = ?", kind, name, version, Date.now(), id);
  else {
    db.run("INSERT INTO devices (id, user_id, token_hash, kind, name, version, seen_at) VALUES (?, ?, ?, ?, ?, ?, ?)", id, session.user_id, hash, kind, name, version, Date.now());
    changed(session.user_id);
  }
  return { id, accessToken: signToken(session.user_id, ACCESS_SECONDS, "access", id), expiresIn: ACCESS_SECONDS };
}

function mine(ctx: Ctx, kind?: "pc" | "phone"): Row {
  const userId = requireUser(ctx);
  const id = deviceOf(ctx.req);
  const device = id ? db.get("SELECT * FROM devices WHERE id = ? AND user_id = ?", id, userId) : undefined;
  if (!device || (kind && device.kind !== kind)) throw new ApiError(403, "device/unknown");
  return device;
}
function other(userId: string, id: string): Row {
  const device = db.get("SELECT * FROM devices WHERE id = ? AND user_id = ?", id, userId);
  if (!device) throw new ApiError(404, "device/not-found");
  return device;
}
export const allows = (pc: Row, phone: string) => !!pc.remote && parseJson<string[]>(pc.allowed, []).includes(phone);
/** Whether this phone may put the PC to sleep, turn it off and wake it. */
export const allowsPower = (pc: Row, phone: string) => allows(pc, phone) && !!pc.power;
export const canWake = (pc: Row, phone: string) => allowsPower(pc, phone) && parseJson<string[]>(pc.macs, []).length > 0;

export function devices(ctx: Ctx) {
  const userId = requireUser(ctx);
  const me = deviceOf(ctx.req);
  return db.all("SELECT * FROM devices WHERE user_id = ? ORDER BY seen_at DESC", userId).map((device) => ({
    id: device.id,
    kind: device.kind,
    name: device.name,
    version: device.version,
    online: isDeviceOnline(device.id),
    seenAt: new Date(device.seen_at).toISOString(),
    mine: device.id === me,
    remote: !!device.remote,
    allowed: !!me && allows(device, me),
    power: !!me && allowsPower(device, me),
    wake: !!me && canWake(device, me),
    games: parseJson<string[]>(device.games, []),
    installed: parseJson<Record<string, number>>(device.installed, {}),
    pcs: !!device.pcs,
    lent: device.pcs ? parseJson<string[]>(device.lent, []) : [],
    last: parseJson<object | null>(device.last, null),
  }));
}

export function remove(ctx: Ctx, id: string) {
  const userId = requireUser(ctx);
  const device = other(userId, id);
  // The device goes with its session
  db.run("DELETE FROM sessions WHERE token_hash = ?", device.token_hash);
  states.delete(id);
  publishTo(id, "deviceRemoved", {}, true);
  changed(userId);
  return {};
}

const words = (value: unknown, max: number, length: number, code: string): string[] => {
  if (!Array.isArray(value) || value.length > max || value.some((one) => typeof one !== "string" || one.length > length)) throw new ApiError(400, code);
  return [...new Set(value as string[])];
};

/** The games of a PC and their bytes, 0 when it doesn't know. */
function sizes(value: unknown): Record<string, number> {
  const all = Object.entries(value && typeof value === "object" && !Array.isArray(value) ? value : { "": 0 });
  if (all.length > MAX_GAMES || all.some(([key, bytes]) => !key || key.length > 300 || !Number.isSafeInteger(bytes) || bytes < 0)) throw new ApiError(400, "device/bad-installed");
  return Object.fromEntries(all);
}

/** The last game played on a PC, for the others to go on with it. */
function lastOf(value: unknown): string {
  if (value === null) return "null";
  const { game, at, playing } = (value ?? {}) as Row;
  if (typeof game !== "string" || !game || game.length > 300 || !Number.isSafeInteger(at) || at < 0 || typeof playing !== "boolean") throw new ApiError(400, "device/bad-last");
  return JSON.stringify({ game, at, playing });
}

/** What the PC says of itself; only what it gives changes. */
export async function describe(ctx: Ctx) {
  const pc = mine(ctx, "pc");
  const body = await ctx.json();
  if (body.remote !== undefined) db.run("UPDATE devices SET remote = ? WHERE id = ?", body.remote === true ? 1 : 0, pc.id);
  if (body.allowed !== undefined) db.run("UPDATE devices SET allowed = ? WHERE id = ?", JSON.stringify(words(body.allowed, 100, 40, "device/bad-allowed")), pc.id);
  if (body.games !== undefined) db.run("UPDATE devices SET games = ? WHERE id = ?", JSON.stringify(words(body.games, MAX_GAMES, 300, "device/bad-games")), pc.id);
  if (body.installed !== undefined) {
    const now = sizes(body.installed);
    db.run("UPDATE devices SET installed = ? WHERE id = ?", JSON.stringify(now), pc.id);
    void tellReady(pc, parseJson(pc.installed, {}), now).catch((error) => logError("Notification of a phone", error));
  }
  if (body.pcs !== undefined) db.run("UPDATE devices SET pcs = ? WHERE id = ?", body.pcs === true ? 1 : 0, pc.id);
  if (body.lent !== undefined) db.run("UPDATE devices SET lent = ? WHERE id = ?", JSON.stringify(words(body.lent, MAX_GAMES, 300, "device/bad-lent")), pc.id);
  if (body.last !== undefined) db.run("UPDATE devices SET last = ? WHERE id = ?", lastOf(body.last), pc.id);
  if (body.power !== undefined) db.run("UPDATE devices SET power = ? WHERE id = ?", body.power === true ? 1 : 0, pc.id);
  if (body.macs !== undefined) {
    const macs = words(body.macs, 8, 17, "device/bad-macs");
    if (!macs.every((mac) => MAC.test(mac))) throw new ApiError(400, "device/bad-macs");
    db.run("UPDATE devices SET macs = ? WHERE id = ?", JSON.stringify(macs), pc.id);
  }
  if (body.stories !== undefined) tellStories(pc.user_id, body.stories);
  changed(pc.user_id);
  return {};
}

export async function tellState(ctx: Ctx) {
  const pc = mine(ctx, "pc");
  const state = await ctx.json();
  if (typeof state !== "object" || Array.isArray(state) || JSON.stringify(state).length > 100_000) throw new ApiError(400, "device/bad-state");
  states.set(pc.id, { at: Date.now(), state });
  return {};
}

export const stateOf = (ctx: Ctx, id: string) => stateFor(mine(ctx), id);
export function stateFor(phone: Row, id: string) {
  const pc = other(phone.user_id, id);
  if (!allows(pc, phone.id)) throw new ApiError(403, "device/not-allowed");
  const online = isDeviceOnline(id);
  const now = Date.now();
  if (online && now - (watched.get(id) ?? 0) > WATCH_MS) {
    watched.set(id, now);
    publishTo(id, "deviceWatch", {});
  }
  const last = online ? states.get(id) : undefined;
  // A state from before this look says nothing of now
  const fresh = last && now - last.at < 60_000;
  return { online, state: fresh ? last.state : null };
}

const shown = (command: Command) => {
  const late = command.state === "waiting" && Date.now() - command.at > COMMAND_MS;
  return { id: command.id, action: command.action, state: late ? "expired" : command.state, reason: command.reason, ...(command.versions ? { versions: command.versions } : {}) };
};

export async function ask(ctx: Ctx, to: string) {
  return order(mine(ctx), to, await ctx.json());
}
export function order(phone: Row, to: string, body: Row) {
  const id = str(body.id, "command/bad-id", 64, 16);
  const known = commands.get(id);
  // Sent twice because the answer was lost: one order all the same
  if (known) {
    if (known.from !== phone.id) throw new ApiError(409, "command/used");
    return shown(known);
  }
  rateLimit(`command:${phone.id}`, 60, 60_000);
  const action = typeof body.action === "string" && Object.hasOwn(ACTIONS, body.action) ? body.action : null;
  if (!action) throw new ApiError(400, "command/unknown");
  const pc = other(phone.user_id, to);
  if (pc.kind !== "pc") throw new ApiError(400, "command/not-a-pc");
  if (phone.kind === "pc") {
    if (!BETWEEN_PCS.includes(action) || !pc.pcs || pc.id === phone.id) throw new ApiError(403, "device/not-allowed");
  } else if (action === "share" || !allows(pc, phone.id)) throw new ApiError(403, "device/not-allowed");
  if (POWER.includes(action) && !allowsPower(pc, phone.id)) throw new ApiError(403, "device/no-power");
  if (!isDeviceOnline(to)) throw new ApiError(409, "device/away");
  const command: Command = { id, userId: phone.user_id, from: phone.id, to, action, at: Date.now(), state: "waiting", reason: null };
  if (ACTIONS[action]) {
    command.shop = str(body.shop, "command/bad-game", 20);
    command.objectId = str(body.objectId, "command/bad-game", 250);
  }
  if (action === "download") {
    command.version = str(body.version, "command/bad-version", 64);
    if (!/^[0-9a-f]+$/.test(command.version)) throw new ApiError(400, "command/bad-version");
  }
  commands.set(id, command);
  publishTo(to, "deviceCommand", { id });
  return shown(command);
}

/** Not an order: a PC that is off can't take one. */
export const wakeOf = (ctx: Ctx, id: string) => wakeFor(mine(ctx, "phone"), id);
export async function wakeFor(phone: Row, id: string) {
  const pc = other(phone.user_id, id);
  if (!allowsPower(pc, phone.id)) throw new ApiError(403, "device/no-power");
  if (isDeviceOnline(id)) throw new ApiError(409, "device/on");
  if (!canWake(pc, phone.id)) throw new ApiError(409, "device/no-card");
  rateLimit(`wake:${phone.id}`, 10, 60_000);
  await wake(parseJson<string[]>(pc.macs, []));
  return {};
}

export const answerOf = (ctx: Ctx, id: string) => answerFor(mine(ctx), id);
export function answerFor(device: Row, id: string) {
  const command = commands.get(id);
  if (!command || command.from !== device.id) throw new ApiError(404, "command/not-found");
  return shown(command);
}

/** The PC takes an order before it follows it: once, and in time. */
export function takeOrder(ctx: Ctx, id: string) {
  const pc = mine(ctx, "pc");
  const command = commands.get(id);
  if (!command || command.to !== pc.id) throw new ApiError(404, "command/not-found");
  if (command.state !== "waiting") throw new ApiError(409, "command/taken");
  if (Date.now() - command.at > COMMAND_MS) throw new ApiError(410, "command/expired");
  command.state = "taken";
  return { id, action: command.action, shop: command.shop ?? null, objectId: command.objectId ?? null, version: command.version ?? null, from: command.from, pc: db.get("SELECT kind FROM devices WHERE id = ?", command.from)?.kind === "pc" };
}

/** What a PC can download of a game, for the phone to choose: never a link. */
function versionsOf(value: unknown) {
  const text = (one: unknown, length: number) => (typeof one === "string" ? one.slice(0, length) : "");
  return (Array.isArray(value) ? value : []).slice(0, 60).flatMap((one) => {
    const { id, title, source, size, date, way, fits } = (one ?? {}) as Row;
    return typeof id === "string" && /^[0-9a-f]{1,64}$/.test(id) ? [{ id, title: text(title, 300), source: text(source, 100), size: text(size, 40), date: text(date, 40), way: text(way, 40), fits: fits === true }] : [];
  });
}

export async function settle(ctx: Ctx, id: string) {
  const pc = mine(ctx, "pc");
  const command = commands.get(id);
  if (!command || command.to !== pc.id || command.state !== "taken") throw new ApiError(404, "command/not-found");
  const { state, reason, versions } = await ctx.json();
  if (!ENDS.includes(state)) throw new ApiError(400, "command/bad-answer");
  command.state = state;
  command.reason = typeof reason === "string" ? reason.slice(0, 300) : null;
  if (command.action === "versions" && state === "done") command.versions = versionsOf(versions);
  return {};
}

/** A code a PC shows to bring a phone in: once, for two minutes. */
export function startPairing(ctx: Ctx) {
  const pc = mine(ctx, "pc");
  rateLimit(`pair:${pc.id}`, 20, 10 * 60_000);
  for (const [code, pair] of pairs) if (pair.from === pc.id) pairs.delete(code);
  const code = longId();
  pairs.set(sha256(code), { userId: pc.user_id, from: pc.id, until: Date.now() + PAIR_MS });
  return { code, expiresIn: PAIR_MS / 1000 };
}

export async function finishPairing(ctx: Ctx) {
  rateLimit(`pair-claim:${ctx.ip}`, 10, 5 * 60_000);
  const body = await ctx.json();
  const key = sha256(str(body.code, "pair/bad-code", 64));
  const pair = pairs.get(key);
  if (!pair || Date.now() > pair.until) throw new ApiError(401, "pair/bad-code");
  // Checked first: a refused name must not use the code up
  const name = str(body.name, "device/bad-name", 60);
  const version = str(body.version, "device/bad-version", 40);
  pairs.delete(key);
  const session = startSession(pair.userId);
  try {
    const device = register(session.refreshToken, { kind: "phone", name, version });
    publishTo(pair.from, "devicePaired", { id: device.id, name });
    return { ...device, refreshToken: session.refreshToken };
  } catch (error) {
    endSession(session.refreshToken);
    throw error;
  }
}
