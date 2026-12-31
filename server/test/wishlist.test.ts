import { account, base, call, db, ok } from "./setup.ts";
import assert from "node:assert/strict";
import { test } from "node:test";
import { cached, keep } from "../src/catalogue/games.ts";
import { epicGames, freeGames } from "../src/free-games.ts";
import { checkPrices } from "../src/wishlist.ts";

const ana = await account("ana");
const bob = await account("bob");

// The shops, played here
const real = globalThis.fetch;
let prices: Record<string, unknown> = {};
let down = false;
const euros = (final: number, initial: number, discount_percent: number) => ({ success: true, data: { price_overview: { currency: "EUR", final, initial, discount_percent } } });
const day = 24 * 60 * 60 * 1000;
const offer = (from: number, to: number, discountPercentage = 0) => ({ promotions: { promotionalOffers: [{ promotionalOffers: [{ startDate: new Date(Date.now() + from).toISOString(), endDate: new Date(Date.now() + to).toISOString(), discountSetting: { discountPercentage } }] }] } });
const epic = [
  { id: "1", title: "Crab", productSlug: "crab-643c46/home", keyImages: [{ type: "OfferImageWide", url: "https://cdn1.epicgames.com/crab" }], ...offer(-day, day) },
  { id: "2", title: "Later", productSlug: "later", ...offer(day, 2 * day) },
  { id: "3", title: "Only cheaper", productSlug: "cheaper", ...offer(-day, day, 50) },
  { id: "4", title: "Mystery", productSlug: "[]", ...offer(-day, day) },
];
globalThis.fetch = (async (input: any, init?: RequestInit) => {
  const url = new URL(String(input));
  if (url.origin === base) return real(input, init);
  if (down) throw new Error("no network");
  if (url.host.endsWith("epicgames.com")) return Response.json({ data: { Catalog: { searchStore: { elements: epic } } } });
  if (url.host === "catalog.gog.com") return Response.json({ products: [{ id: "9", title: "Gift", storeLink: "https://www.gog.com/en/game/gift", coverHorizontal: "//images.gog.com/x.jpg" }, { id: "8", title: "Odd", storeLink: "javascript:alert(1)" }] });
  if (url.pathname === "/search/results/") return Response.json({ items: ["11", "12", "13"].map((id) => ({ logo: `https://x/steam/apps/${id}/a.jpg` })) });
  const ids = url.searchParams.get("appids")!.split(",");
  if (url.searchParams.get("filters") === "basic") return Response.json({ [ids[0]!]: { success: true, data: { type: ids[0] === "12" ? "dlc" : "game", name: `Game ${ids[0]}`, header_image: "https://x/h.jpg" } } });
  return Response.json(Object.fromEntries(ids.map((id) => [id, prices[id] ?? { success: false }])));
}) as typeof fetch;

const wishes = () => ok(ana, "GET", "/profile/wishlist?lng=fr");
const told = async () => (await ok(ana, "GET", "/profile/notifications")).notifications;
const later = () => db.run("UPDATE wishes SET checked_at = 0");

test("a wish has its price, and nobody else sees it", async () => {
  prices = { "400": euros(969, 969, 0) };
  await ok(ana, "PUT", "/profile/wishlist/steam/400", { title: "Portal" });
  const [wish] = await wishes();
  assert.deepEqual([wish.title, wish.price, wish.discount, wish.checked], ["Portal", 969, 0, true]);
  assert.match(wish.priceText, /^9,69\s€$/);
  assert.deepEqual(await ok(bob, "GET", "/profile/wishlist"), []);
  for (const path of ["launchbox/7", "steam/abc", "steam/1,2"]) assert.equal((await call(ana, "PUT", `/profile/wishlist/${path}`, {})).status, 400);
  assert.equal((await call(ana, "PUT", "/profile/wishlist/steam/400", { target: -1 })).status, 400);
});

test("a lower price is told once, and again only when lower still", async () => {
  await checkPrices();
  assert.equal((await told()).length, 0);
  prices = { "400": euros(485, 969, 50) };
  // Asked a moment ago: not again
  await checkPrices();
  assert.equal((await told()).length, 0);
  later();
  await checkPrices();
  const [first] = await told();
  assert.deepEqual([first.type, first.variables.gameTitle, first.variables.discount, first.url], ["WISH_PRICE", "Portal", "50", "/game/steam/400"]);
  later();
  await checkPrices();
  assert.equal((await told()).length, 1);
  prices = { "400": euros(193, 969, 80) };
  later();
  await checkPrices();
  assert.equal((await told()).length, 2);
  // Back to full price, then a new sale
  prices = { "400": euros(969, 969, 0) };
  later();
  await checkPrices();
  prices = { "400": euros(485, 969, 50) };
  later();
  await checkPrices();
  assert.equal((await told()).length, 3);
  assert.equal((await wishes())[0].lowest, 193);
});

test("with a price of one's own, only that price counts", async () => {
  await ok(ana, "PUT", "/profile/wishlist/steam/400", { target: 200 });
  later();
  await checkPrices();
  assert.equal((await told()).length, 3);
  prices = { "400": euros(193, 969, 80) };
  later();
  await checkPrices();
  assert.equal((await told()).length, 4);
});

test("a shop that says nothing changes nothing", async () => {
  prices = {};
  later();
  await checkPrices();
  assert.equal((await wishes())[0].price, 193);
  down = true;
  await ok(ana, "PUT", "/profile/wishlist/steam/620", { title: "Portal 2" });
  down = false;
  assert.equal((await wishes()).find((one: any) => one.objectId === "620").checked, false);
  prices = { "620": { success: true, data: [] } };
  await checkPrices();
  assert.equal((await wishes()).find((one: any) => one.objectId === "620").priceText, null);
  await ok(ana, "DELETE", "/profile/wishlist/steam/620");
  assert.equal((await wishes()).length, 1);
});

test("only what is given away now, and only games", async () => {
  // "-100 %", with the full price left as it was
  prices = { "11": euros(699, 699, 100), "12": euros(599, 599, 100), "13": euros(599, 2999, 80) };
  const { games } = await ok(null, "GET", "/free-games");
  assert.deepEqual(games.map((game: any) => [game.store, game.title, game.url]), [
    ["epic", "Crab", "https://store.epicgames.com/p/crab-643c46"],
    ["steam", "Game 11", "https://store.steampowered.com/app/11/"],
    ["gog", "Gift", "https://www.gog.com/en/game/gift"],
  ]);
  assert.equal(games[2].imageUrl, "https://images.gog.com/x.jpg");
  assert.equal((await epicGames(Date.now() + 1.5 * day)).map((game) => game.title).join(), "Later");
});

test("an offer that ended isn't shown from what was kept", async () => {
  const kept = cached<any[]>("free-games:epic")!;
  keep("free-games:epic", kept.map((game) => ({ ...game, until: new Date(Date.now() - 1000).toISOString() })));
  assert.equal((await freeGames()).some((game) => game.store === "epic"), false);
});

test("goals: how far the month is", async () => {
  const now = new Date().toISOString();
  db.run("INSERT INTO play_days (user_id, day, shop, object_id, seconds) VALUES (?, ?, 'steam', '400', 5400)", ana.id, now.slice(0, 10));
  await ok(ana, "PUT", "/profile/goals", { scale: "month", kind: "hours", target: 20 });
  await ok(ana, "PUT", "/profile/goals", { scale: "year", kind: "finished", target: 12 });
  const look = (month: number) => ok(ana, "GET", `/profile/bilan?year=${now.slice(0, 4)}&month=${month}`);
  const month = Number(now.slice(5, 7));
  assert.deepEqual((await look(month)).goals, [{ kind: "hours", target: 20, done: 1 }]);
  assert.deepEqual((await look(0)).goals, [{ kind: "finished", target: 12, done: 0 }]);
  for (const bad of [{ scale: "week" }, { kind: "money" }, { target: 1.5 }, { target: 9999 }]) {
    assert.equal((await call(ana, "PUT", "/profile/goals", { scale: "month", kind: "hours", target: 2, ...bad })).status, 400);
  }
  await ok(ana, "PUT", "/profile/goals", { scale: "month", kind: "hours", target: 0 });
  assert.deepEqual((await look(month)).goals, []);
});

test("both are on the phone page", async () => {
  const signed = await real(`${base}/phone/sign-in`, { method: "POST", redirect: "manual", body: new URLSearchParams({ login: "ana", password: "correct horse" }) });
  const cookie = signed.headers.get("set-cookie")!.split(";")[0]!;
  const page = await (await real(`${base}/phone/wishes`, { headers: { cookie, "Accept-Language": "fr" } })).text();
  assert.match(page, /Game 11[\s\S]*Portal[\s\S]*-80 %/);
  assert.match(await (await real(`${base}/phone/bilan`, { headers: { cookie, "Accept-Language": "fr" } })).text(), /Objectifs[\s\S]*0 sur 12/);
  await real(`${base}/phone/wishes/400/remove`, { method: "POST", redirect: "manual", headers: { cookie, origin: base } });
  assert.deepEqual(await wishes(), []);
});
