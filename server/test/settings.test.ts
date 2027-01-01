import { account, call, ok } from "./setup.ts";
import assert from "node:assert/strict";
import { test } from "node:test";

const ana = await account("ana");
const bob = await account("bob");
const put = (settings: unknown) => ok(ana, "PUT", "/profile/app-settings", { settings });
const at = (s: number) => new Date(Date.UTC(2026, 0, 1, 0, 0, s)).toISOString();

test("the latest choice wins, and stays the account's own", async () => {
  assert.deepEqual(await ok(ana, "GET", "/profile/app-settings"), {});
  await put({ breakReminderMinutes: { value: 60, updatedAt: at(5) }, "library-hidden-stores": { value: "[\"gog\"]", updatedAt: at(5) } });
  const now = await put({ breakReminderMinutes: { value: 30, updatedAt: at(1) } });
  assert.equal(now.breakReminderMinutes.value, 60);
  assert.equal((await put({ breakReminderMinutes: { value: null, updatedAt: at(9) } })).breakReminderMinutes.value, null);
  assert.deepEqual(await ok(bob, "GET", "/profile/app-settings"), {});
});

test("a PC that joins doesn't change what is there", async () => {
  const start = "1970-01-02T00:00:00.000Z";
  await put({ first: { value: 1, updatedAt: start } });
  assert.equal((await put({ first: { value: 2, updatedAt: start } })).first.value, 1);
});

test("a clock ahead doesn't win for ever, and odd ones are refused", async () => {
  const far = await put({ clock: { value: 1, updatedAt: "2099-01-01T00:00:00.000Z" } });
  assert.ok(Date.parse(far.clock.updatedAt) <= Date.now());
  for (const settings of [null, [], { "a b": { value: 1, updatedAt: at(1) } }, { a: { value: 1 } }, { a: { value: "x".repeat(100_001), updatedAt: at(1) } },
    Object.fromEntries(Array.from({ length: 101 }, (_, i) => [`n${i}`, { value: 1, updatedAt: at(1) }]))]) {
    assert.equal((await call(ana, "PUT", "/profile/app-settings", { settings })).status, 400);
  }
});

test("only who looks after the server sees how it is doing", async () => {
  // the first account runs the server
  const seen = await ok(ana, "GET", "/profile/server-health");
  assert.ok(seen.disk.total > 0 && seen.disk.free <= seen.disk.total);
  assert.ok(seen.lastBackup === null || /^\d{4}-\d\d-\d\d$/.test(seen.lastBackup));
  assert.equal((await call(bob, "GET", "/profile/server-health")).status, 403);
});
