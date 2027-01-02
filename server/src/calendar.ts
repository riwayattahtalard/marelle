// What comes out soon: the games of the wishlist, those Steam's players wait
// for most, and the ports the catalog announces. On the day, a notification.

import { cached, keep, saveGames } from "./catalogue/games.ts";
import { fetchItems, fetchUpcoming, toGame } from "./catalogue/steam.ts";
import { db, type Row } from "./db.ts";
import { ensureGames, gameAssets } from "./library.ts";
import { portOf, portsReady, soonPorts } from "./ports.ts";
import { tell } from "./push.ts";
import { notify } from "./routes/notifications.ts";
import { logError, parseJson } from "./util.ts";

const HOUR = 60 * 60 * 1000;
const DAY = 24 * HOUR;
const SOON = "ports-announced";

/** How well a date is known. */
type Shown = "day" | "month" | "quarter" | "year" | "none";
interface Release { at: number | null; shown: Shown; soon: boolean }
const SHOWN: Record<string, Shown> = { date_full: "day", date_month: "month", date_quarter: "quarter", date_year: "year" };

export function releaseOf(item: any): Release {
  const release = item?.release ?? {};
  const soon = release.is_coming_soon === true;
  const at = Number.isInteger(release.steam_release_date) && release.steam_release_date > 0 ? release.steam_release_date * 1000 : null;
  const shown = at === null ? "none" : soon ? SHOWN[release.coming_soon_display] ?? "none" : "day";
  return { at: shown === "none" ? null : at, shown, soon };
}

export function when(locale: string, at: number | null, shown: Shown): string {
  const french = locale === "fr";
  if (at === null || shown === "none") return french ? "Date à venir" : "Date to come";
  const date = new Date(at);
  if (shown === "day") return date.toLocaleDateString(locale, { day: "numeric", month: "long", year: "numeric" });
  if (shown === "month") return date.toLocaleDateString(locale, { month: "long", year: "numeric" });
  if (shown === "year") return String(date.getUTCFullYear());
  const quarter = Math.floor(date.getUTCMonth() / 3) + 1;
  return french ? `${quarter}${quarter === 1 ? "er" : "e"} trimestre ${date.getUTCFullYear()}` : `Q${quarter} ${date.getUTCFullYear()}`;
}

interface Awaited { id: string; at: number | null; shown: Shown }
let asking: Promise<Awaited[]> | null = null;
/** Those most waited for, the soonest first. */
async function awaited(): Promise<Awaited[]> {
  const key = "upcoming";
  const fresh = cached<Awaited[]>(key, 12 * HOUR);
  if (fresh) return fresh;
  if (cached(`${key}:failed`, HOUR / 4)) return cached<Awaited[]>(key) ?? [];
  asking ??= (async () => {
    try {
      const items = (await fetchUpcoming()).filter((item) => toGame(item) && !(item.content_descriptorids ?? []).includes(3));
      // Their names and covers, for these pages and the game's own
      saveGames(items.map((item) => toGame(item)!), 0);
      const all = items.map((item) => ({ id: String(item.appid), ...releaseOf(item) })).map(({ id, at, shown }) => ({ id, at, shown }));
      keep(key, all);
      return all;
    } catch (error) {
      logError("Games to come", error);
      keep(`${key}:failed`, true);
      return cached<Awaited[]>(key) ?? [];
    }
  })().finally(() => (asking = null));
  return asking;
}

const bySoonest = (a: { at: string | null }, b: { at: string | null }) => (a.at ?? "9").localeCompare(b.at ?? "9");

export async function calendarOf(userId: string, locale: string) {
  const waited = db.all("SELECT * FROM wishes WHERE user_id = ? AND waited = 1", userId);
  const [popular] = await Promise.all([awaited(), portsReady(), ensureGames(waited.map((row) => ({ shop: row.shop, objectId: row.object_id })))]);
  const mine = new Set(waited.map((row) => row.object_id as string));
  const one = (id: string, title: string | null, at: number | null, shown: Shown, followed: boolean) => {
    const assets = gameAssets("steam", id, title);
    return { shop: "steam", objectId: id, title: assets.title, coverImageUrl: assets.coverImageUrl, at: at === null ? null : new Date(at).toISOString(), exact: shown === "day", when: when(locale, at, shown), followed };
  };
  return {
    mine: waited.map((row) => one(row.object_id, row.title, row.release_at, row.release_shown ?? "none", true)).sort(bySoonest),
    // What came out since the list was read isn't to come any more
    popular: popular.filter((game) => !mine.has(game.id) && game.at !== null && game.at > Date.now() - DAY).map((game) => one(game.id, null, game.at, game.shown, false)).sort(bySoonest),
    ports: soonPorts().map(({ objectId, port }) => ({ shop: "launchbox", objectId, title: port.name, coverImageUrl: port.cover, game: port.game, origin: port.origin })),
  };
}

/** Learns when a wish comes out, and tells the day it does. */
function learn(wish: Row, release: Release) {
  // A date that has come, even when Steam still says "soon"
  const out = !release.soon;
  db.run(
    "UPDATE wishes SET release_at = ?, release_shown = ?, waited = ?, release_checked = ? WHERE user_id = ? AND shop = ? AND object_id = ?",
    release.at, release.shown, out ? 0 : 1, Date.now(), wish.user_id, wish.shop, wish.object_id,
  );
  if (!out || !wish.waited) return;
  const { title } = gameAssets(wish.shop, wish.object_id, wish.title);
  notify(wish.user_id, "WISH_OUT", { gameTitle: title }, null, `/game/${wish.shop}/${encodeURIComponent(wish.object_id)}`);
  const note = { title, to: "/phone/calendar", tag: `out:${wish.object_id}` };
  tell(wish.user_id, "releases", { fr: { ...note, body: "Le jeu est sorti." }, en: { ...note, body: "The game is out." } });
}

/** `only`: a wish just made. */
export async function checkReleases(only?: string, now = Date.now()) {
  // A game about to come out is looked at often, the others once a day
  const ids = only ? [only] : db.all(
    "SELECT DISTINCT object_id FROM wishes WHERE shop = 'steam' AND release_checked < CASE WHEN waited = 1 AND release_at < ? THEN ? ELSE ? END AND (waited = 1 OR release_checked = 0)",
    now + DAY, now - HOUR, now - DAY,
  ).map((row) => String(row.object_id));
  for (let at = 0; at < ids.length; at += 50) {
    for (const item of await fetchItems(ids.slice(at, at + 50))) {
      if (item?.success !== 1) continue;
      for (const wish of db.all("SELECT * FROM wishes WHERE shop = 'steam' AND object_id = ?", String(item.appid))) learn(wish, releaseOf(item));
    }
  }
}

/** An announced port that can now be installed. */
export async function checkPorts() {
  await portsReady();
  const soon = soonPorts().map((one) => one.objectId);
  const row = db.get("SELECT value FROM meta WHERE key = ?", SOON);
  const before = parseJson<string[]>(row?.value ?? "[]", []);
  if (!row || JSON.stringify(before) !== JSON.stringify(soon)) db.run("INSERT INTO meta (key, value) VALUES (?, ?) ON CONFLICT DO UPDATE SET value = excluded.value", SOON, JSON.stringify(soon));
  for (const objectId of before.filter((id) => !soon.includes(id))) {
    const port = portOf(objectId);
    if (!port?.pc) continue;
    const note = { title: port.name, to: `/phone/recomps/${encodeURIComponent(objectId)}`, tag: `out:${objectId}` };
    for (const { user_id } of db.all("SELECT DISTINCT user_id FROM push_phones WHERE kinds LIKE '%\"releases\"%'")) {
      tell(user_id, "releases", { fr: { ...note, body: "Ce port peut maintenant être installé." }, en: { ...note, body: "This port can now be installed." } });
    }
  }
}

export function startCalendar() {
  const look = () => void (async () => {
    await checkReleases().catch((error) => logError("Releases", error));
    await checkPorts().catch((error) => logError("Announced ports", error));
  })();
  setTimeout(look, 90_000).unref();
  setInterval(look, HOUR).unref();
}
