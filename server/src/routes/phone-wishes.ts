// The wishlist and the games given away, on the phone page.

import { freeGames } from "../free-games.ts";
import { route } from "../http.ts";
import { escape, localeOf, redirect } from "../page.ts";
import { removeWish, wishesOf } from "../wishlist.ts";
import { acting, cover, day, mine, show } from "./phone.ts";

const TEXTS = {
  fr: { free: "Gratuits en ce moment", none: "Aucun jeu offert en ce moment.", until: "jusqu'au", mine: "Vos envies", soon: "Ce qui sort bientôt", see: "Voir", empty: "Ajoutez un jeu Steam depuis sa page dans Marelle : vous serez prévenu quand son prix baisse.", lowest: "au plus bas", remove: "Retirer", noPrice: "Pas encore de prix" },
  en: { free: "Free right now", none: "No game is given away right now.", until: "until", mine: "Your wishlist", soon: "What comes out soon", see: "See", empty: "Add a Steam game from its page in Marelle: you are told when its price drops.", lowest: "lowest", remove: "Remove", noPrice: "No price yet" },
};
const STORES = { epic: "Epic Games", steam: "Steam", gog: "GOG" };

mine("/phone/wishes", async (ctx, userId, texts) => {
  const locale = localeOf(ctx);
  const words = TEXTS[locale];
  const [free, wishes] = await Promise.all([freeGames(), wishesOf(userId, locale)]);
  const given = free.map((game) => `<a class="game wide" href="${escape(game.url)}" target="_blank" rel="noreferrer">${cover(game.imageUrl)}<b>${escape(game.title)}</b><small>${STORES[game.store]}${game.until ? ` · ${words.until} ${day(locale, game.until)}` : ""}</small></a>`).join("");
  const wished = wishes.map((wish) => `<div class="panel"><div class="row"><b>${escape(wish.title)}</b><span>${wish.discount ? `<b class="done">-${wish.discount} %</b> ` : ""}${wish.priceText ?? words.noPrice}</span></div>${wish.lowestText ? `<span class="meta">${words.lowest} : ${wish.lowestText}</span>` : ""}<form method="post" action="/phone/wishes/${wish.objectId}/remove"><div class="acts"><button class="soft">${words.remove}</button></div></form></div>`).join("");
  return show(ctx, "wishes", texts.wishes, `<p class="panel row"><span>${words.soon}</span><a href="/phone/calendar">${words.see}</a></p><h2>${words.free}</h2>${given ? `<div class="grid free">${given}</div>` : `<p>${words.none}</p>`}<h2>${words.mine}</h2>${wished || `<p>${words.empty}</p>`}`);
});
route("POST", "/phone/wishes/:id/remove", (ctx) => {
  removeWish(acting(ctx), "steam", ctx.params.id!);
  return redirect(ctx, "/phone/wishes");
});
