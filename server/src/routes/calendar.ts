// What comes out soon, for the app and for the phone page.

import { requireUser } from "../auth.ts";
import { calendarOf } from "../calendar.ts";
import { rateLimit, route } from "../http.ts";
import { escape, localeOf, redirect } from "../page.ts";
import { addWish, removeWish } from "../wishlist.ts";
import { readForm } from "../upload.ts";
import { acting, cover, mine, show } from "./phone.ts";

route("GET", "/profile/calendar", (ctx) => calendarOf(requireUser(ctx), localeOf(ctx)));

const TEXTS = {
  fr: { title: "Bientôt", mine: "Ceux que vous attendez", none: "Suivez un jeu ci-dessous : vous serez prévenu le jour de sa sortie.", popular: "Les plus attendus", ports: "Ports annoncés", follow: "Suivre", stop: "Ne plus suivre", silent: "Steam ne répond pas. Réessayez plus tard.", back: "Envies" },
  en: { title: "Coming soon", mine: "The ones you wait for", none: "Follow a game below: you are told the day it comes out.", popular: "Most awaited", ports: "Announced ports", follow: "Follow", stop: "Stop following", silent: "Steam doesn't answer. Try again later.", back: "Wishlist" },
};

mine("/phone/calendar", async (ctx, userId) => {
  const locale = localeOf(ctx);
  const words = TEXTS[locale];
  const all = await calendarOf(userId, locale);
  const line = (game: (typeof all.mine)[number]) => `<div class="panel pick"><div class="game">${cover(game.coverImageUrl, game.title)}</div><div><b>${escape(game.title)}</b><span class="meta">${escape(game.when)}</span><form method="post" action="/phone/calendar/${game.objectId}"><input type="hidden" name="title" value="${escape(game.title)}"><div class="acts"><button name="follow" value="${game.followed ? "0" : "1"}" class="soft">${game.followed ? words.stop : words.follow}</button></div></form></div></div>`;
  const ports = all.ports.map((port) => `<div class="panel pick"><div class="game">${cover(port.coverImageUrl, port.title)}</div><div><b>${escape(port.title)}</b><span class="meta">${escape([port.game, port.origin].filter(Boolean).join(" · "))}</span></div></div>`).join("");
  return show(ctx, "wishes", words.title, `<p><a href="/phone/wishes">${words.back}</a></p><h2>${words.mine}</h2>${all.mine.map(line).join("") || `<p>${words.none}</p>`}<h2>${words.popular}</h2>${all.popular.map(line).join("") || `<p>${words.silent}</p>`}${ports ? `<h2>${words.ports}</h2>${ports}` : ""}`);
});
route("POST", "/phone/calendar/:id", async (ctx) => {
  const userId = acting(ctx);
  rateLimit(`wish:${userId}`, 60, 60_000);
  const form = await readForm(ctx);
  if (form.get("follow") === "1") await addWish(userId, "steam", ctx.params.id!, { title: String(form.get("title") ?? "") });
  else removeWish(userId, "steam", ctx.params.id!);
  return redirect(ctx, "/phone/calendar");
});
