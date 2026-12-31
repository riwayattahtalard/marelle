// The prices of Steam's shop, from the address its own pages use. No account
// and no key; a few games per question.

import { config } from "./config.ts";
import { sleep } from "./util.ts";

const AT_ONCE = 50;

export interface Price { price: number; initial: number; discount: number; currency: string }

export async function getJson(url: string): Promise<any> {
  const response = await fetch(url, { headers: { "User-Agent": "Mozilla/5.0 marelle-server", Accept: "application/json" }, signal: AbortSignal.timeout(20_000) });
  if (!response.ok) throw new Error(`${new URL(url).host} answered ${response.status}`);
  return response.json();
}

/** In cents. A game without a price (free, not out yet) is `null`; one Steam said nothing of is absent. */
export async function steamPrices(ids: string[]): Promise<Map<string, Price | null>> {
  const found = new Map<string, Price | null>();
  for (let at = 0; at < ids.length; at += AT_ONCE) {
    if (at) await sleep(2000);
    const answer = await getJson(`https://store.steampowered.com/api/appdetails?appids=${ids.slice(at, at + AT_ONCE).join(",")}&cc=${config.country}&filters=price_overview`);
    for (const [id, one] of Object.entries<any>(answer ?? {})) {
      if (one?.success !== true) continue;
      const price = one.data?.price_overview;
      if (!Number.isInteger(price?.final) || !Number.isInteger(price.initial)) found.set(id, null);
      // Given away, Steam says "-100 %" but leaves the full price
      else found.set(id, { price: price.discount_percent === 100 ? 0 : price.final, initial: price.initial, discount: price.discount_percent || 0, currency: String(price.currency) });
    }
  }
  return found;
}

export const money = (locale: string, cents: number, currency: string) => (cents / 100).toLocaleString(locale, { style: "currency", currency });
