// The captures and clips of a player's PCs, for the app.

import { requireUser } from "../auth.ts";
import { capturesOf, complete, forget, reserve } from "../captures.ts";
import { rateLimit, route, take } from "../http.ts";

route("GET", "/profile/captures", (ctx) =>
  capturesOf(ctx.base, requireUser(ctx), Math.max(0, Math.trunc(Number(ctx.query.get("cursor")) || 0)), take(ctx, 60, 200)));
route("POST", "/profile/captures", async (ctx) => {
  const userId = requireUser(ctx);
  rateLimit(`captures:${userId}`, 600, 60 * 60_000);
  return reserve(ctx.base, userId, await ctx.json());
});
route("POST", "/profile/captures/:id/complete", async (ctx) => {
  await complete(requireUser(ctx), ctx.params.id!);
  return {};
});
route("DELETE", "/profile/captures/:id", async (ctx) => {
  await forget(requireUser(ctx), ctx.params.id!);
  return {};
});
