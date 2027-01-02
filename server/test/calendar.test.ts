import { account, base, call, db, ok } from "./setup.ts";
import assert from "node:assert/strict";
import { test } from "node:test";
import { checkReleases, releaseOf, when } from "../src/calendar.ts";

const ana = await account("ana");
const real = globalThis.fetch;
const DAY = 24 * 60 * 60;
const now = Math.floor(Date.now() / 1000);
let fable: object = { steam_release_date: now + 40 * DAY, is_coming_soon: true, coming_soon_display: "date_full" };
const item = (appid: number, name: string, release: object, more = {}) => ({ appid, name, success: 1, release, ...more });
globalThis.fetch = (async (input: any, init?: RequestInit) => {
  const url = new URL(String(input));
  if (url.origin === base) return real(input, init);
  if (url.pathname.includes("Query")) return Response.json({ response: { store_items: [
    item(20, "Later", { steam_release_date: now + 90 * DAY, is_coming_soon: true, coming_soon_display: "date_quarter" }),
    item(10001, "Fable", fable), item(30, "Someday", { is_coming_soon: true, coming_soon_display: "text_tba" }),
    item(31, "Grown-ups", { steam_release_date: now + DAY, is_coming_soon: true, coming_soon_display: "date_full" }, { content_descriptorids: [3] }),
  ] } });
  if (url.pathname.includes("GetItems")) return Response.json({ response: { store_items: JSON.parse(url.searchParams.get("input_json")!).ids.map((one: any) => item(one.appid, "Fable", fable)) } });
  if (url.pathname.includes("appdetails")) return Response.json({});
  throw new Error(`asked ${url}`);
}) as typeof fetch;
const calendar = () => ok(ana, "GET", "/profile/calendar?lng=fr");

test("a date is said as well as it is known", () => {
  const march = Date.UTC(2027, 2, 12, 12);
  assert.deepEqual((["day", "month", "quarter", "year", "none"] as const).map((shown) => when("fr", march, shown)), ["12 mars 2027", "mars 2027", "1er trimestre 2027", "2027", "Date à venir"]);
  assert.deepEqual(releaseOf({ release: { is_coming_soon: true, steam_release_date: 5, coming_soon_display: "text_comingsoon" } }), { at: null, shown: "none", soon: true });
});

test("the awaited games, and the day one comes out", async () => {
  assert.deepEqual((await calendar()).popular.map((one: any) => one.title), ["Fable", "Later"]);
  await ok(ana, "PUT", "/profile/wishlist/steam/10001", { title: "Fable" });
  const { mine, popular } = await calendar();
  assert.deepEqual([mine.length, mine[0].followed, mine[0].exact, popular.length], [1, true, true, 1]);
  const news = async () => (await ok(ana, "GET", "/profile/notifications")).notifications.map((one: any) => one.type);
  db.run("UPDATE wishes SET release_checked = 0");
  await checkReleases();
  assert.deepEqual(await news(), []);
  fable = { steam_release_date: now };
  db.run("UPDATE wishes SET release_checked = 0");
  await checkReleases();
  await checkReleases();
  assert.deepEqual(await news(), ["WISH_OUT"]);
  assert.deepEqual((await calendar()).mine, []);
});

test("what is announced isn't among the latest games", async () => {
  const { edges } = await ok(ana, "POST", "/catalogue/search", { shop: "steam", sortBy: "releaseDate", sortOrder: "desc", take: 20, skip: 0 });
  assert.ok(edges.length && !edges.some((one: any) => one.title === "Later"));
});

test("settings advised by a player, for the others", async () => {
  const bob = await account("bob");
  const path = "/games/steam/400/advice";
  await ok(ana, "PUT", path, { machine: "ROG Xbox Ally X", plugged: { watts: 25, fps: 60 }, battery: { watts: 15 }, words: "Ombres en moyen", path: "C:\\" });
  const [one] = (await ok(bob, "GET", path)).advice;
  assert.deepEqual([one.name, one.mine, one.plugged, one.battery, one.words, one.path], ["ana", false, { watts: 25, fps: 60 }, { watts: 15 }, "Ombres en moyen", undefined]);
  for (const body of [{ machine: "x" }, { machine: "x", plugged: { watts: 900 } }, { words: "no machine" }]) assert.equal((await call(bob, "PUT", path, body)).status, 400);
  await ok(bob, "DELETE", path);
  assert.equal((await ok(bob, "GET", path)).advice.length, 1);
  await ok(ana, "DELETE", path);
  assert.deepEqual((await ok(bob, "GET", path)).advice, []);
});
