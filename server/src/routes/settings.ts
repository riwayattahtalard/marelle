// The settings that are the same on all of a player's PCs.

import { requireUser } from "../auth.ts";
import { route } from "../http.ts";
import { settingsOf, writeSettings } from "../settings.ts";

route("GET", "/profile/app-settings", (ctx) => settingsOf(requireUser(ctx)));
route("PUT", "/profile/app-settings", async (ctx) => {
  const userId = requireUser(ctx);
  return writeSettings(userId, (await ctx.json()).settings);
});
