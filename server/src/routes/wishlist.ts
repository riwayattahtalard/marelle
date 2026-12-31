// The wishlist and the games given away, for the app.

import { requireUser } from "../auth.ts";
import { freeGames } from "../free-games.ts";
import { rateLimit, route } from "../http.ts";
import { localeOf } from "../page.ts";
import { addWish, removeWish, wishesOf } from "../wishlist.ts";

route("GET", "/profile/wishlist", (ctx) => wishesOf(requireUser(ctx), localeOf(ctx)));
route("PUT", "/profile/wishlist/:shop/:objectId", async (ctx) => {
  const userId = requireUser(ctx);
  rateLimit(`wish:${userId}`, 60, 60_000);
  return addWish(userId, ctx.params.shop!, ctx.params.objectId!, await ctx.json());
});
route("DELETE", "/profile/wishlist/:shop/:objectId", (ctx) => removeWish(requireUser(ctx), ctx.params.shop!, ctx.params.objectId!));
route("GET", "/free-games", async () => ({ games: await freeGames() }));
