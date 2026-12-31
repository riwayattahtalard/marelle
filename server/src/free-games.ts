// The games the shops give away right now: Epic's weekly ones, those Steam
// and GOG sell for nothing for a while. Never the games that are always free.

import { cached, keep } from "./catalogue/games.ts";
import { config } from "./config.ts";
import { getJson, steamPrices } from "./shop-prices.ts";
import { logError } from "./util.ts";

const HOUR = 60 * 60 * 1000;
const MOST = 12;

export interface FreeGame { store: "epic" | "steam" | "gog"; id: string; title: string; url: string; imageUrl: string | null; until: string | null }

const picture = (url: unknown) => {
  const full = typeof url === "string" && url.startsWith("//") ? `https:${url}` : url;
  return typeof full === "string" && URL.canParse(full) && full.startsWith("https:") ? full : null;
};

export async function epicGames(now = Date.now()): Promise<FreeGame[]> {
  const answer = await getJson(`https://store-site-backend-static.ak.epicgames.com/freeGamesPromotions?locale=fr&country=${config.country}&allowCountries=${config.country}`);
  const all: any[] = answer?.data?.Catalog?.searchStore?.elements ?? [];
  return all.flatMap((game) => {
    const offers: any[] = (game.promotions?.promotionalOffers ?? []).flatMap((one: any) => one.promotionalOffers ?? []);
    // "0": what is left to pay
    const offer = offers.find((one) => one.discountSetting?.discountPercentage === 0 && Date.parse(one.startDate) <= now && Date.parse(one.endDate) > now);
    const slug = [game.offerMappings?.[0]?.pageSlug, game.catalogNs?.mappings?.[0]?.pageSlug, game.productSlug].find((one) => typeof one === "string" && /^[\w-]+(\/[\w-]+)*$/.test(one));
    if (!offer || !slug || typeof game.title !== "string") return [];
    const images: any[] = game.keyImages ?? [];
    const image = ["OfferImageWide", "DieselStoreFrontWide", "Thumbnail"].map((type) => images.find((one) => one.type === type)?.url).find(Boolean);
    return [{ store: "epic" as const, id: String(game.id), title: game.title, url: `https://store.epicgames.com/p/${slug.replace(/\/home$/, "")}`, imageUrl: picture(image), until: new Date(offer.endDate).toISOString() }];
  });
}

export async function steamGames(): Promise<FreeGame[]> {
  const answer = await getJson(`https://store.steampowered.com/search/results/?maxprice=free&specials=1&json=1&cc=${config.country}`);
  const ids = [...new Set((answer?.items ?? []).map((one: any) => /\/apps\/(\d+)\//.exec(String(one.logo))?.[1]).filter(Boolean))].slice(0, 50) as string[];
  if (!ids.length) return [];
  const prices = await steamPrices(ids);
  const games: FreeGame[] = [];
  // The search holds packs and add-ons too
  for (const id of ids.filter((id) => prices.get(id)?.price === 0).slice(0, MOST)) {
    const one = (await getJson(`https://store.steampowered.com/api/appdetails?appids=${id}&cc=${config.country}&filters=basic`))?.[id];
    if (one?.data?.type !== "game" || typeof one.data.name !== "string") continue;
    games.push({ store: "steam", id, title: one.data.name, url: `https://store.steampowered.com/app/${id}/`, imageUrl: picture(one.data.header_image), until: null });
  }
  return games;
}

export async function gogGames(): Promise<FreeGame[]> {
  const answer = await getJson(`https://catalog.gog.com/v1/catalog?limit=${MOST}&price=between:0,0&discounted=eq:true&order=desc:trending&productType=in:game,pack&countryCode=${config.country}&locale=en-US&currencyCode=EUR`);
  return (answer?.products ?? []).flatMap((game: any) => {
    const url = picture(game.storeLink);
    if (!url || new URL(url).hostname !== "www.gog.com" || typeof game.title !== "string") return [];
    return [{ store: "gog" as const, id: String(game.id), title: game.title, url, imageUrl: picture(game.coverHorizontal), until: null }];
  });
}

const STORES = { epic: epicGames, steam: steamGames, gog: gogGames };
let asking: Promise<FreeGame[]> | null = null;

async function ask(): Promise<FreeGame[]> {
  const lists = await Promise.all(Object.entries(STORES).map(async ([store, load]) => {
    const key = `free-games:${store}`;
    const fresh = cached<FreeGame[]>(key, 3 * HOUR);
    if (fresh) return fresh;
    // A shop that doesn't answer: what it said today, and not asked again at once
    if (!cached(`${key}:failed`, HOUR / 4)) {
      try {
        const games = await load();
        keep(key, games);
        return games;
      } catch (error) {
        logError(`Free games of ${store}`, error);
        keep(`${key}:failed`, true);
      }
    }
    return cached<FreeGame[]>(key, 24 * HOUR) ?? [];
  }));
  return lists.flat();
}

export async function freeGames(): Promise<FreeGame[]> {
  asking ??= ask().finally(() => (asking = null));
  return (await asking).filter((game) => !game.until || Date.parse(game.until) > Date.now()).slice(0, 2 * MOST);
}
