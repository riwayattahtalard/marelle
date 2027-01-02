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
  } else if (body.kind === "console") {
    const words = consoleWords(body);
    // Each PC of the account that is open sees the same thing
    const known = `${userId}:${words.same}`;
    for (const [one, at] of told) if (Date.now() - at > ONCE) told.delete(one);
    if (told.has(known)) return {};
    told.set(known, Date.now());
    const note = { title: words.title ?? str(body.name, "alert/bad", 60), to: "/phone/now", tag: `console:${body.what}` };
    tell(userId, "console", { fr: { ...note, body: words.fr }, en: { ...note, body: words.en } });
  } else throw new ApiError(400, "alert/bad");
  return {};
});

const ONCE = 6 * 60 * 60_000;
const told = new Map<string, number>();
/** What a PC sees of the console beside it. */
function consoleWords(body: Record<string, unknown>): { title?: string; fr: string; en: string; same: string } {
  const count = (value: unknown, max: number) => {
    if (!Number.isInteger(value) || (value as number) < 0 || (value as number) > max) throw new ApiError(400, "alert/bad");
    return value as number;
  };
  if (body.what === "trophies") {
    const title = str(body.title, "alert/bad", 200);
    const [won, earned, total] = [count(body.won, 1000), count(body.earned, 1000), count(body.total, 1000)];
    const many = won > 1 ? "s" : "";
    return { title, fr: `${won} trophée${many} gagné${many}, ${earned} sur ${total}.`, en: `${won} ${won > 1 ? "trophies" : "trophy"} won, ${earned} of ${total}.`, same: `trophies:${title}:${earned}` };
  }
  if (body.what === "room") {
    const free = count(body.free, 100_000);
    return { fr: `Presque pleine : il reste ${free} Go.`, en: `Nearly full: ${free} GB left.`, same: "room" };
  }
  if (body.what !== "heat") throw new ApiError(400, "alert/bad");
  const heat = count(body.degrees, 200);
  return { fr: `Elle chauffe beaucoup : ${heat} °C.`, en: `It is very hot: ${heat} °C.`, same: "heat" };
}
