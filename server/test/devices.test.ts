import { account, base, call, db, ok, type Account } from "./setup.ts";
import assert from "node:assert/strict";
import { createSocket } from "node:dgram";
import { mock, test } from "node:test";
import { WebSocket } from "ws";
import { startSession } from "../src/auth.ts";

const ana = await account("ana");
const bob = await account("bob");

interface Device extends Account { device: string }
async function device(who: Account, kind: string, name: string): Promise<Device> {
  const session = startSession(who.id);
  const answer = await ok(null, "POST", "/auth/device", { refreshToken: session.refreshToken, kind, name, version: "1" });
  return { ...who, refresh: session.refreshToken, token: answer.accessToken, device: answer.id };
}
async function listen(who: Account) {
  const { token } = await ok(who, "POST", "/auth/realtime");
  const socket = new WebSocket(`${base.replace("http", "ws")}/realtime`, { headers: { Authorization: `Bearer ${token}` } });
  const heard: any[] = [];
  socket.on("message", (data) => heard.push(JSON.parse(String(data))));
  await new Promise((done, fail) => socket.once("open", done).once("error", fail));
  const wait = async (event: string) => {
    for (let i = 0; i < 100; i++) {
      const at = heard.findIndex((one) => one.event === event);
      if (at >= 0) return heard.splice(at, 1)[0].payload;
      await new Promise((done) => setTimeout(done, 20));
    }
    throw new Error(`no ${event}`);
  };
  return { socket, wait, heard, close: async () => {
    await new Promise((done) => { socket.once("close", done); socket.close(); });
    // The server hears of it a little later
    await new Promise((done) => setTimeout(done, 60));
  } };
}
let number = 0;
const order = (more: object) => ({ id: `order-${String(++number).padStart(20, "0")}`, action: "launch", shop: "steam", objectId: "400", ...more });

const pc = await device(ana, "pc", "Salon");
const phone = await device(ana, "phone", "Pixel");
const commands = `/profile/devices/${pc.device}/commands`;

test("a device is its session: named once, and signed out when taken away", async () => {
  const again = await ok(null, "POST", "/auth/device", { refreshToken: pc.refresh, kind: "pc", name: "Bureau", version: "2" });
  assert.equal(again.id, pc.device);
  const list = await ok(phone, "GET", "/profile/devices");
  assert.deepEqual(list.map((one: any) => [one.name, one.mine]).sort(), [["Bureau", false], ["Pixel", true]]);
  assert.deepEqual(await ok(bob, "GET", "/profile/devices"), []);
  const old = await device(ana, "phone", "Old");
  assert.equal((await call(bob, "DELETE", `/profile/devices/${old.device}`)).status, 404);
  const line = await listen(old);
  const closed = new Promise((done) => line.socket.once("close", done));
  await ok(phone, "DELETE", `/profile/devices/${old.device}`);
  await line.wait("deviceRemoved");
  await closed;
  assert.equal((await call(old, "GET", "/profile/me")).status, 401);
  assert.equal((await call(null, "POST", "/auth/refresh", { refreshToken: old.refresh })).status, 401);
  assert.equal((await call(null, "POST", "/auth/device", { refreshToken: "nope", kind: "pc", name: "x", version: "1" })).status, 401);
});

test("a phone doesn't put anybody online", async () => {
  const { isOnline } = await import("../src/realtime.ts");
  const line = await listen(phone);
  assert.equal(isOnline(ana.id), false);
  const other = await listen(pc);
  assert.equal(isOnline(ana.id), true);
  await other.close();
  await line.close();
});

test("off until the PC says yes, to this phone", async () => {
  const line = await listen(pc);
  const refused = async () => (await call(phone, "POST", commands, order({}))).body.code;
  assert.equal(await refused(), "device/not-allowed");
  await ok(pc, "PUT", "/profile/devices/mine", { remote: true });
  assert.equal(await refused(), "device/not-allowed");
  assert.equal((await call(phone, "GET", `/profile/devices/${pc.device}/state`)).status, 403);
  // A phone can't allow itself
  assert.equal((await call(phone, "PUT", "/profile/devices/mine", { allowed: [phone.device] })).status, 403);
  await ok(pc, "PUT", "/profile/devices/mine", { allowed: [phone.device], games: ["steam:400", "steam:400"] });
  const seen = (await ok(phone, "GET", "/profile/devices")).find((one: any) => one.id === pc.device);
  assert.deepEqual([seen.allowed, seen.online, seen.games], [true, true, ["steam:400"]]);
  await ok(pc, "PUT", "/profile/devices/mine", { remote: false });
  assert.equal(await refused(), "device/not-allowed");
  await ok(pc, "PUT", "/profile/devices/mine", { remote: true });
  await line.close();
});

test("an order is taken once, and answered", async () => {
  assert.equal((await call(phone, "POST", commands, order({}))).body.code, "device/away");
  const line = await listen(pc);
  const sent = order({});
  assert.equal((await ok(phone, "POST", commands, sent)).state, "waiting");
  // The same one again: no second order
  await ok(phone, "POST", commands, sent);
  assert.deepEqual(await line.wait("deviceCommand"), { id: sent.id });
  assert.equal(line.heard.filter((one) => one.event === "deviceCommand").length, 0);
  assert.equal((await call(phone, "POST", `/profile/commands/${sent.id}/take`)).status, 403);
  const taken = await ok(pc, "POST", `/profile/commands/${sent.id}/take`);
  assert.deepEqual([taken.action, taken.shop, taken.objectId, taken.from], ["launch", "steam", "400", phone.device]);
  assert.equal((await call(pc, "POST", `/profile/commands/${sent.id}/take`)).status, 409);
  await ok(pc, "PUT", `/profile/commands/${sent.id}`, { state: "refused", reason: "not-installed" });
  const end = await ok(phone, "GET", `/profile/commands/${sent.id}`);
  assert.deepEqual([end.state, end.reason], ["refused", "not-installed"]);
  await line.close();
});

test("only what is on the list, and only one's own PC", async () => {
  const line = await listen(pc);
  for (const bad of [{ action: "run" }, { action: "constructor" }, { shop: 4 }, { objectId: "" }, { id: "short" }]) {
    assert.equal((await call(phone, "POST", commands, order(bad))).status, 400, JSON.stringify(bad));
  }
  const his = await device(bob, "phone", "His");
  assert.equal((await call(his, "POST", commands, order({}))).status, 404);
  // Signed in, but no device
  assert.equal((await call(ana, "POST", commands, order({}))).status, 403);
  await line.close();
});

test("an order too old is not followed", async () => {
  const line = await listen(pc);
  const sent = order({});
  await ok(phone, "POST", commands, sent);
  mock.timers.enable({ apis: ["Date"], now: Date.now() + 61_000 });
  try {
    assert.equal((await call(pc, "POST", `/profile/commands/${sent.id}/take`)).status, 410);
    assert.equal((await ok(phone, "GET", `/profile/commands/${sent.id}`)).state, "expired");
  } finally {
    mock.timers.reset();
  }
  await line.close();
});

test("off, asleep and on again only with a second yes", async () => {
  const wakes = `/profile/devices/${pc.device}/wake`;
  const line = await listen(pc);
  assert.equal((await call(phone, "POST", commands, order({ action: "power-off" }))).body.code, "device/no-power");
  await ok(pc, "PUT", "/profile/devices/mine", { power: true });
  const sent = order({ action: "suspend", shop: undefined, objectId: undefined });
  await ok(phone, "POST", commands, sent);
  assert.deepEqual((({ action, shop }) => [action, shop])(await ok(pc, "POST", `/profile/commands/${sent.id}/take`)), ["suspend", null]);
  assert.equal((await call(phone, "POST", wakes)).body.code, "device/on");
  await line.close();
  assert.equal((await call(phone, "POST", wakes)).body.code, "device/no-card");
  for (const macs of [["192.168.1.20"], ["AA:BB:CC:DD:EE:FF"], "aa:bb:cc:dd:ee:ff"]) assert.equal((await call(pc, "PUT", "/profile/devices/mine", { macs })).status, 400);
  await ok(pc, "PUT", "/profile/devices/mine", { macs: ["02:00:00:00:00:01"] });
  const seen = (await ok(phone, "GET", "/profile/devices")).find((one: any) => one.id === pc.device);
  assert.deepEqual([seen.power, seen.wake, seen.macs], [true, true, undefined]);
  const his = await device(bob, "phone", "Hers");
  assert.equal((await call(his, "POST", wakes)).status, 404);
  assert.equal((await call(pc, "POST", wakes)).status, 403);
  await ok(pc, "PUT", "/profile/devices/mine", { power: false });
  assert.equal((await call(phone, "POST", wakes)).body.code, "device/no-power");
});

test("the packet that wakes a PC", async () => {
  const { broadcastOf, wake } = await import("../src/wake.ts");
  assert.equal(broadcastOf("192.168.1.20", "255.255.255.0"), "192.168.1.255");
  assert.equal(broadcastOf("10.1.2.3", "255.255.0.0"), "10.1.255.255");
  const socket = createSocket("udp4");
  await new Promise<void>((done) => socket.bind(0, "127.0.0.1", done));
  const heard = new Promise<Buffer>((done) => socket.once("message", done));
  await wake(["02:00:00:00:00:01"], ["127.0.0.1"], socket.address().port);
  const packet = (await heard).toString("hex");
  socket.close();
  assert.equal(packet, "ff".repeat(6) + "020000000001".repeat(16));
});

test("what is installed shows on the other PCs", async () => {
  await ok(pc, "PUT", "/profile/devices/mine", { installed: { "steam:400": 5_000_000_000, "steam:620": 0 } });
  const here = await device(ana, "pc", "Portable");
  const seen = (await ok(here, "GET", "/profile/devices")).find((one: any) => one.id === pc.device);
  assert.deepEqual(seen.installed, { "steam:400": 5_000_000_000, "steam:620": 0 });
  for (const installed of [[], { "steam:400": -1 }, { "steam:400": "5" }, { "": 1 }]) assert.equal((await call(pc, "PUT", "/profile/devices/mine", { installed })).status, 400);
  await ok(here, "DELETE", `/profile/devices/${here.device}`);
});

test("the PC tells what it does while a phone looks", async () => {
  const line = await listen(pc);
  const path = `/profile/devices/${pc.device}/state`;
  assert.deepEqual(await ok(phone, "GET", path), { online: true, state: null });
  await line.wait("deviceWatch");
  await ok(pc, "PUT", "/profile/devices/mine/state", { downloads: [{ title: "Portal", progress: 0.5 }] });
  assert.equal((await ok(phone, "GET", path)).state.downloads[0].progress, 0.5);
  await line.close();
  await new Promise((done) => setTimeout(done, 50));
  assert.deepEqual(await ok(phone, "GET", path), { online: false, state: null });
});

test("a code brings one phone in", async () => {
  assert.equal((await call(phone, "POST", "/auth/pair")).status, 403);
  const line = await listen(pc);
  const { code } = await ok(pc, "POST", "/auth/pair");
  assert.equal((await call(null, "POST", "/auth/pair/claim", { code, name: "", version: "1" })).status, 400);
  const first = await ok(null, "POST", "/auth/pair/claim", { code, name: "New", version: "1" });
  assert.deepEqual(await line.wait("devicePaired"), { id: first.id, name: "New" });
  assert.equal((await ok({ ...ana, token: first.accessToken }, "GET", "/profile/me")).id, ana.id);
  assert.equal((await call(null, "POST", "/auth/pair/claim", { code, name: "New", version: "1" })).status, 401);
  assert.ok(await ok(null, "POST", "/auth/refresh", { refreshToken: first.refreshToken }));
  assert.equal(db.get("SELECT count(*) AS n FROM devices WHERE name = 'New'")!.n, 1);
  const { code: late } = await ok(pc, "POST", "/auth/pair");
  mock.timers.enable({ apis: ["Date"], now: Date.now() + 121_000 });
  try {
    assert.equal((await call(null, "POST", "/auth/pair/claim", { code: late, name: "Late", version: "1" })).status, 401);
  } finally {
    mock.timers.reset();
  }
  await line.close();
});

test("a PC asks another one for a game or a port, once it says yes, and for nothing else", async () => {
  const rog = await device(ana, "pc", "ROG");
  const tower = await device(ana, "pc", "Tour");
  const line = await listen(tower);
  const there = `/profile/devices/${tower.device}/commands`;
  const code = async (from: Account, more: object, to = there) => (await call(from, "POST", to, order(more))).body.code;
  assert.equal(await code(rog, { action: "share" }), "device/not-allowed");
  const last = { game: "steam:400", at: 1000, playing: false };
  await ok(tower, "PUT", "/profile/devices/mine", { lent: ["steam:400"], last });
  const seen = async () => (await ok(rog, "GET", "/profile/devices")).find((one: any) => one.id === tower.device);
  assert.deepEqual([(await seen()).lent, (await seen()).last], [[], last]);
  await ok(tower, "PUT", "/profile/devices/mine", { pcs: true, remote: true, allowed: [rog.device] });
  assert.deepEqual((await seen()).lent, ["steam:400"]);
  for (const action of ["launch", "close", "update-all", "power-off"]) assert.equal(await code(rog, { action }), "device/not-allowed", action);
  assert.equal(await code(tower, { action: "share" }), "device/not-allowed");
  await ok(tower, "PUT", "/profile/devices/mine", { allowed: [phone.device] });
  assert.equal(await code(phone, { action: "share" }), "device/not-allowed");
  assert.equal(await code(bob, { action: "share" }), "device/unknown");

  const asked = await ok(rog, "POST", there, order({ action: "share" }));
  const { id } = await line.wait("deviceCommand");
  const taken = await ok(tower, "POST", `/profile/commands/${id}/take`, {});
  assert.deepEqual([taken.action, taken.from, taken.pc], ["share", rog.device, true]);
  const door = `47660 ${"0".repeat(32)} 192.168.1.20`;
  await ok(tower, "PUT", `/profile/commands/${id}`, { state: "done", reason: door });
  assert.equal((await ok(rog, "GET", `/profile/commands/${asked.id}`)).reason, door);
  // The secret is for the one that asked
  assert.equal((await call(phone, "GET", `/profile/commands/${asked.id}`)).status, 404);
  for (const bad of [{ last: { game: "", at: 1, playing: false } }, { last: "x" }, { lent: [4] }]) assert.equal((await call(tower, "PUT", "/profile/devices/mine", bad)).status, 400);
  await line.close();
});
