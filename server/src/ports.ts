// The catalog's ports (`ext_…`) for the phone page: their names, covers and
// the little a list shows. The app has the whole catalog; here only this is
// kept, and it is read piece by piece: 21 MB at once is a lot for a small
// Raspberry Pi.

import { cached, keep } from "./catalogue/games.ts";
import { config } from "./config.ts";
import { logError, normalizeTitle, sleep } from "./util.ts";

const CATALOG = "https://recomplauncher.com/pc-catalog.json";
const KEY = "ports";
const PREFIX = "ext_";
const HOUR = 60 * 60 * 1000;
/** A page never waits longer than this for the pictures. */
const PATIENCE = 4000;
const MAX_ENTRY = 2_000_000;

export interface Port {
  name: string; cover: string | null; game: string; origin: string; /** "n64", as people type it */ short: string; blurb: string; version: string; size: string; needs: string;
  /** When its last version came out */
  released: string;
  /** Runs on a PC with Windows, and can be downloaded */
  pc: boolean;
  /** Announced, nothing to download yet */
  soon?: boolean;
  /** The day the catalog took it in */
  added?: string;
}
type Ports = Record<string, Port>;

/** Every `{…}` held by a list of the document, one at a time. */
export async function* entries(chunks: AsyncIterable<string>): AsyncGenerator<string> {
  let depth = 0, quoted = false, escaped = false, open = false, held = "";
  for await (const chunk of chunks) {
    let from = 0;
    for (let i = 0; i < chunk.length; i++) {
      const c = chunk.charCodeAt(i);
      if (escaped) escaped = false;
      else if (quoted) {
        if (c === 92) escaped = true;
        else if (c === 34) quoted = false;
      } else if (c === 34) quoted = true;
      else if (c === 123 || c === 91) {
        if (++depth === 3 && c === 123) [open, from, held] = [true, i, ""];
      } else if (c === 125 || c === 93) {
        if (depth-- === 3 && open) {
          open = false;
          yield held + chunk.slice(from, i + 1);
        }
      }
    }
    if (open) held += chunk.slice(from);
    if (held.length > MAX_ENTRY) throw new Error("The catalog of the ports is not what it was");
  }
}

const text = (value: unknown, max = 300) => (typeof value === "string" ? value.trim().slice(0, max) : "");

export async function readPorts(chunks: AsyncIterable<string>): Promise<Ports> {
  const ports: Ports = {};
  const consoles = new Map<string, string>();
  for await (const entry of entries(chunks)) {
    const one = JSON.parse(entry);
    if (typeof one.id !== "string" || typeof one.name !== "string") continue;
    // The lists of consoles and banners name no game
    if (typeof one.game !== "string") {
      if (!consoles.has(one.id)) consoles.set(one.id, one.name);
      continue;
    }
    ports[one.id.toLowerCase()] ??= {
      name: text(one.name, 120), cover: typeof one.cover === "string" && URL.canParse(one.cover) && one.cover.startsWith("https:") ? one.cover : null,
      game: text(one.game, 120), origin: text(one.origin, 40), short: text(one.origin, 40), blurb: text(one.blurb), version: text(one.version, 40), size: text(one.size, 20), needs: text(one.needs, 200),
      released: text(one.released_at, 30) || text(one.released, 30), pc: Array.isArray(one.systems) && one.systems.includes("windows") && !one.soon,
      ...(one.soon ? { soon: true, added: text(one.added, 30) } : {}),
    };
  }
  if (!Object.keys(ports).length) throw new Error("The catalog of the ports is empty");
  for (const port of Object.values(ports)) port.origin = consoles.get(port.origin) ?? port.origin;
  return ports;
}

let known: Ports | undefined;
let loading: Promise<void> | null = null;

async function load() {
  try {
    const response = await fetch(CATALOG, { headers: { "User-Agent": "marelle-server" }, signal: AbortSignal.timeout(120_000) });
    if (!response.ok || !response.body) throw new Error(`answered ${response.status}`);
    // A port that left the catalog keeps its name and cover, but isn't offered
    const now = await readPorts(response.body.pipeThrough(new TextDecoderStream()) as unknown as AsyncIterable<string>);
    const gone = Object.entries(known ?? {}).filter(([id]) => !Object.hasOwn(now, id)).map(([id, port]) => [id, { ...port, pc: false, soon: false }]);
    known = { ...Object.fromEntries(gone), ...now };
    keep(KEY, known);
  } catch (error) {
    logError("Catalog of the ports", error);
  }
  // Answered or not, it isn't asked again at once
  keep(`${KEY}:asked`, true);
}

/** To call before a page that shows the catalog. */
export async function portsReady() {
  known ??= cached<Ports>(KEY);
  if (!config.catalogueSync || cached(`${KEY}:asked`, known ? 24 * HOUR : HOUR / 4)) return;
  loading ??= load().finally(() => (loading = null));
  // Yesterday's are good enough while today's come
  if (!known) await Promise.race([loading, sleep(PATIENCE)]);
}
/** To call before a page that shows these games: nothing is asked without a port. */
export const readyFor = async (ids: string[]) => {
  if (ids.some((id) => id.startsWith(PREFIX))) await portsReady();
};

/** The port of a game's id (`ext_…`). */
export function portOf(objectId: string): Port | null {
  if (!objectId.startsWith(PREFIX)) return null;
  known ??= cached<Ports>(KEY);
  const id = objectId.slice(PREFIX.length).toLowerCase();
  return known && Object.hasOwn(known, id) ? known[id]! : null;
}

/** Those that are announced, the latest first. */
export function soonPorts(): { objectId: string; port: Port }[] {
  known ??= cached<Ports>(KEY);
  return Object.entries(known ?? {}).filter(([, port]) => port.soon)
    .sort(([, a], [, b]) => (b.added ?? "").localeCompare(a.added ?? ""))
    .map(([id, port]) => ({ objectId: PREFIX + id, port }));
}

/** Those a PC can install, the latest first; every word asked is in the name, the game or the console. */
export function searchPorts(query: string): { objectId: string; port: Port }[] {
  known ??= cached<Ports>(KEY);
  const words = normalizeTitle(query).split(" ").filter(Boolean);
  return Object.entries(known ?? {})
    .filter(([, port]) => port.pc && (!words.length || ((all) => words.every((word) => all.includes(word)))(normalizeTitle(`${port.name} ${port.game} ${port.origin} ${port.short}`))))
    .sort(([, a], [, b]) => (a.released < b.released ? 1 : a.released > b.released ? -1 : 0))
    .map(([id, port]) => ({ objectId: PREFIX + id, port }));
}
