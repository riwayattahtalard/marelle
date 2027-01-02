// The games a player waits for, and what Steam asks for them. The prices are
// read a few times a day; a lower one makes a notification, once.

import { db, type Row } from "./db.ts";
import { checkReleases } from "./calendar.ts";
import { ApiError } from "./http.ts";
import { ensureGames, gameAssets } from "./library.ts";
import { tell as tellPhones } from "./push.ts";
import { notify } from "./routes/notifications.ts";
import { money, steamPrices, type Price } from "./shop-prices.ts";
import { logError, nowIso } from "./util.ts";

const EVERY_MS = 6 * 60 * 60 * 1000;
const MOST = 500;

export async function wishesOf(userId: string, locale: string) {
  const rows = db.all("SELECT * FROM wishes WHERE user_id = ? ORDER BY discount > 0 DESC, added_at DESC", userId);
  await ensureGames(rows.map((row) => ({ shop: row.shop, objectId: row.object_id })));
  const text = (row: Row, cents: number | null) => (cents === null ? null : money(locale, cents, row.currency));
  return rows.map((row) => {
    const { title, coverImageUrl } = gameAssets(row.shop, row.object_id, row.title);
    return {
      shop: row.shop, objectId: row.object_id, title, coverImageUrl, addedAt: row.added_at,
      price: row.price, priceText: text(row, row.price), initial: row.initial, initialText: text(row, row.initial), discount: row.discount,
      lowest: row.lowest, lowestText: text(row, row.lowest), target: row.target, targetText: text(row, row.target), checked: row.checked_at !== null,
    };
  });
}

/** What the player hopes for: their own price, else any discount. */
const isGood = (wish: Row, now: Price) => (wish.target !== null ? now.price <= wish.target : now.discount > 0);

function learn(wish: Row, now: Price | null, tell: boolean) {
  const set = (told: number | null) =>
    db.run(
      "UPDATE wishes SET price = ?, initial = ?, discount = ?, currency = COALESCE(?, currency), lowest = MIN(COALESCE(lowest, ?), COALESCE(?, lowest)), told = ?, checked_at = ? WHERE user_id = ? AND shop = ? AND object_id = ?",
      now?.price ?? null, now?.initial ?? null, now?.discount ?? 0, now?.currency ?? null, now?.price ?? null, now?.price ?? null, told, Date.now(), wish.user_id, wish.shop, wish.object_id,
    );
  if (!now || !isGood(wish, now)) return set(null);
  const news = wish.told === null || now.price < wish.told;
  set(news ? now.price : wish.told);
  if (news && tell) {
    const { title } = gameAssets(wish.shop, wish.object_id, wish.title);
    notify(wish.user_id, "WISH_PRICE", { gameTitle: title, price: money("fr", now.price, now.currency), discount: String(now.discount) }, null, `/game/${wish.shop}/${encodeURIComponent(wish.object_id)}`);
    const note = { title, to: "/phone/wishes", tag: `price:${wish.object_id}` };
    const price = (locale: string) => `${money(locale, now.price, now.currency)}${now.discount ? ` (-${now.discount} %)` : ""}`;
    tellPhones(wish.user_id, "prices", { fr: { ...note, body: `Son prix a baissé : ${price("fr")}.` }, en: { ...note, body: `Its price dropped: ${price("en")}.` } });
  }
}

export async function addWish(userId: string, shop: string, objectId: string, body: Row) {
  // Only Steam tells its prices for a game this server can name
  if (shop !== "steam" || !/^\d{1,10}$/.test(objectId)) throw new ApiError(400, "wish/bad-game");
  const title = typeof body.title === "string" ? body.title.trim().slice(0, 300) : "";
  const known = db.get("SELECT * FROM wishes WHERE user_id = ? AND shop = ? AND object_id = ?", userId, shop, objectId);
  let target = known?.target ?? null;
  if (body.target !== undefined) {
    target = body.target;
    if (target !== null && (!Number.isInteger(target) || target < 0 || target > 100_000_00)) throw new ApiError(400, "wish/bad-target");
  }
  if (!known && db.get("SELECT COUNT(*) AS n FROM wishes WHERE user_id = ?", userId)!.n >= MOST) throw new ApiError(409, "wish/too-many");
  db.run(
    "INSERT INTO wishes (user_id, shop, object_id, title, added_at, target) VALUES (?, ?, ?, ?, ?, ?) ON CONFLICT DO UPDATE SET target = excluded.target, told = NULL",
    userId, shop, objectId, title || objectId, nowIso(), target,
  );
  try {
    const now = (await steamPrices([objectId])).get(objectId);
    const wish = db.get("SELECT * FROM wishes WHERE user_id = ? AND shop = ? AND object_id = ?", userId, shop, objectId);
    // The player is looking at it: nothing to tell
    if (wish && now !== undefined) learn(wish, now, false);
  } catch (error) {
    logError("Prices", error);
  }
  await checkReleases(objectId).catch((error) => logError("Releases", error));
  return {};
}

export function removeWish(userId: string, shop: string, objectId: string) {
  db.run("DELETE FROM wishes WHERE user_id = ? AND shop = ? AND object_id = ?", userId, shop, objectId);
  return {};
}

export async function checkPrices() {
  const ids = db.all("SELECT DISTINCT object_id FROM wishes WHERE shop = 'steam' AND COALESCE(checked_at, 0) < ?", Date.now() - EVERY_MS).map((row) => String(row.object_id));
  if (!ids.length) return;
  const prices = await steamPrices(ids);
  for (const [id, now] of prices) {
    for (const wish of db.all("SELECT * FROM wishes WHERE shop = 'steam' AND object_id = ?", id)) learn(wish, now, true);
  }
}

/** Looked at often, asked rarely: a PC is seldom on for six hours in a row. */
export function startPrices() {
  const look = () => void checkPrices().catch((error) => logError("Prices", error));
  setTimeout(look, 60_000).unref();
  setInterval(look, 30 * 60 * 1000).unref();
}
