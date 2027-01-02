// What a PC wants its player's phone to know at once. A closed list: the
// phone's words are written here, a PC only says which one and of what.

import { deviceOf, requireUser } from "../auth.ts";
import { db } from "../db.ts";
import { ApiError, rateLimit, route, str } from "../http.ts";
import { nameOf, tell } from "../push.ts";

route("POST", "/profile/devices/mine/alerts", async (ctx) => {
  const userId = requireUser(ctx);
  const pc = db.get("SELECT * FROM devices WHERE id = ? AND user_id = ? AND kind = 'pc'", deviceOf(ctx.req) ?? "", userId);
  if (!pc) throw new ApiError(403, "device/unknown");
  rateLimit(`alert:${pc.id}`, 20, 60 * 60_000);
  const body = await ctx.json();
  if (body.kind === "battery") {
    const percent = body.percent;
    if (!Number.isInteger(percent) || percent < 0 || percent > 100) throw new ApiError(400, "alert/bad");
    const note = { title: pc.name, to: "/phone/pc", tag: `battery:${pc.id}` };
    tell(userId, "battery", { fr: { ...note, body: `Plus que ${percent} % de batterie.` }, en: { ...note, body: `${percent}% of battery left.` } });
  } else if (body.kind === "save") {
    const [shop, objectId] = [str(body.shop, "alert/bad", 30), str(body.objectId, "alert/bad", 200)];
    const note = { title: await nameOf(userId, shop, objectId), to: "/phone/saves", tag: `save:${shop}:${objectId}` };
    tell(userId, "saves", { fr: { ...note, body: `Sa sauvegarde n'a pas pu être copiée depuis ${pc.name}.` }, en: { ...note, body: `Its save couldn't be copied from ${pc.name}.` } });
  } else throw new ApiError(400, "alert/bad");
  return {};
});
