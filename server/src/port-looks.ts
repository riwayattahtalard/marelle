// The names and covers of the catalog's ports (`ext_…`) for the phone page.
// The app has the whole catalog; here only these are kept, and it is read
// piece by piece: 21 MB at once is a lot for a small Raspberry Pi.

import { cached, keep } from "./catalogue/games.ts";
import { config } from "./config.ts";
import { logError, sleep } from "./util.ts";

const CATALOG = "https://recomplauncher.com/pc-catalog.json";
const KEY = "port-looks";
const HOUR = 60 * 60 * 1000;
/** A page never waits longer than this for the pictures. */
const PATIENCE = 4000;
const MAX_ENTRY = 2_000_000;

type Look = [name: string, cover: string | null];
type Looks = Record<string, Look>;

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

export async function readLooks(chunks: AsyncIterable<string>): Promise<Looks> {
  const looks: Looks = {};
  for await (const text of entries(chunks)) {
    const one = JSON.parse(text);
    // The lists of consoles and banners have neither
    if (typeof one.id !== "string" || typeof one.name !== "string" || typeof one.game !== "string") continue;
    const cover = typeof one.cover === "string" && URL.canParse(one.cover) && one.cover.startsWith("https:") ? one.cover : null;
    looks[one.id.toLowerCase()] ??= [one.name, cover];
  }
  if (!Object.keys(looks).length) throw new Error("The catalog of the ports is empty");
  return looks;
}

let known: Looks | undefined;
let loading: Promise<void> | null = null;

async function load() {
  try {
    const response = await fetch(CATALOG, { headers: { "User-Agent": "marelle-server" }, signal: AbortSignal.timeout(120_000) });
    if (!response.ok || !response.body) throw new Error(`answered ${response.status}`);
    // A port that left the catalog keeps the look it had
    known = { ...known, ...(await readLooks(response.body.pipeThrough(new TextDecoderStream()) as unknown as AsyncIterable<string>)) };
    keep(KEY, known);
  } catch (error) {
    logError("Catalog of the ports", error);
  }
  // Answered or not, it isn't asked again at once
  keep(`${KEY}:asked`, true);
}

/** To call before a page that shows these games: nothing is asked without a port. */
export async function readyFor(ids: string[]) {
  if (!ids.some((id) => id.startsWith("ext_"))) return;
  known ??= cached<Looks>(KEY);
  if (!config.catalogueSync || cached(`${KEY}:asked`, known ? 24 * HOUR : HOUR / 4)) return;
  loading ??= load().finally(() => (loading = null));
  // Yesterday's are good enough while today's come
  if (!known) await Promise.race([loading, sleep(PATIENCE)]);
}

export function lookOf(objectId: string): { name: string; cover: string | null } | null {
  if (!objectId.startsWith("ext_")) return null;
  known ??= cached<Looks>(KEY);
  const id = objectId.slice(4).toLowerCase();
  const look = known && Object.hasOwn(known, id) ? known[id] : undefined;
  return look ? { name: look[0], cover: look[1] } : null;
}
