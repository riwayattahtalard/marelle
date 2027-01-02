// What the server notices about itself and tells the phones that asked: it
// was off for a while, its daily copies stopped, its disk is nearly full.
// While it is off it can tell nothing: that is said when it is back.

import { statfsSync } from "node:fs";
import { BACKUPS, backupsIn } from "./backup.ts";
import { config } from "./config.ts";
import { db } from "./db.ts";
import { tell } from "./push.ts";
import { logError, parseJson } from "./util.ts";

const MINUTE = 60_000;
const DAY = 24 * 60 * MINUTE;
const ALIVE = "alive-at";
/** An update or a restart is shorter. */
const LONG = 20 * MINUTE;

const read = (key: string) => db.get("SELECT value FROM meta WHERE key = ?", key)?.value as string | undefined;
const write = (key: string, value: string) => db.run("INSERT INTO meta (key, value) VALUES (?, ?) ON CONFLICT DO UPDATE SET value = excluded.value", key, value);

function everyone(tag: string, title: Record<"fr" | "en", string>, body: (locale: "fr" | "en") => string) {
  const note = (locale: "fr" | "en") => ({ title: title[locale], body: body(locale), to: "/phone/saves", tag });
  for (const { user_id } of db.all("SELECT DISTINCT user_id FROM push_phones WHERE kinds LIKE '%\"server\"%'")) tell(user_id, "server", { fr: note("fr"), en: note("en") });
}

/** To call once, at the start. */
export function tellAbsence(now = Date.now()) {
  const before = Number(read(ALIVE));
  write(ALIVE, String(now));
  if (!before || now - before < LONG) return;
  const time = (locale: string, at: number) => new Date(at).toLocaleString(locale, { dateStyle: "short", timeStyle: "short" });
  everyone("server", { fr: "Le serveur remarche", en: "The server is back" }, (locale) =>
    locale === "fr" ? `Il était arrêté du ${time("fr", before)} au ${time("fr", now)}.` : `It was off from ${time("en", before)} to ${time("en", now)}.`);
}

/** Each trouble is told once, and again only after it went away. */
export function tellTroubles(now = Date.now(), free = freeShare()) {
  const last = backupsIn(BACKUPS).at(-1)?.slice(5, 15);
  const troubles = [
    ...(last && now - Date.parse(last) > 3 * DAY ? ["copies"] : []),
    ...(free < 0.05 ? ["disk"] : []),
  ];
  const told = parseJson<string[]>(read("troubles-told") ?? "[]", []);
  write("troubles-told", JSON.stringify(troubles));
  const title = { fr: "Le serveur a besoin de vous", en: "The server needs you" };
  if (troubles.includes("copies") && !told.includes("copies")) everyone("copies", title, (locale) => (locale === "fr" ? `Sa dernière copie date du ${last}.` : `Its last copy is from ${last}.`));
  if (troubles.includes("disk") && !told.includes("disk")) everyone("disk", title, (locale) => (locale === "fr" ? "Sa carte est presque pleine." : "Its disk is nearly full."));
}
function freeShare() {
  const disk = statfsSync(config.dataDir);
  return disk.bavail / disk.blocks;
}

export function startWatch() {
  // The server of a PC is off each night: that is no trouble
  if (config.local) return;
  const safely = (work: () => void) => () => {
    try {
      work();
    } catch (error) {
      logError("Watch", error);
    }
  };
  safely(tellAbsence)();
  setInterval(safely(() => write(ALIVE, String(Date.now()))), 5 * MINUTE).unref();
  setTimeout(safely(tellTroubles), 2 * MINUTE).unref();
  setInterval(safely(tellTroubles), 6 * 60 * MINUTE).unref();
}
