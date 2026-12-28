// Who is signed in to one of the server's own web pages: a cookie for that
// page's path alone.

import { ApiError, type Ctx } from "./http.ts";
import { makeToken, openToken, type TokenUse } from "./support.ts";

const DAYS = 30;

export function webSession(use: TokenUse, path: string, allowed: (userId: string) => boolean = () => true) {
  const name = `marelle_${use}`;
  const set = (ctx: Ctx, value: string, age: number) =>
    ctx.res.setHeader("Set-Cookie", `${name}=${value}; Path=${path}; HttpOnly; SameSite=Strict; Max-Age=${age}${ctx.base.startsWith("https:") ? "; Secure" : ""}`);
  const user = (ctx: Ctx): string | null => {
    const token = new RegExp(`(?:^|; )${name}=([^;]+)`).exec(String(ctx.req.headers.cookie ?? ""))?.[1] ?? "";
    const userId = openToken(use, token);
    return userId && allowed(userId) ? userId : null;
  };
  return {
    user,
    start: (ctx: Ctx, userId: string) => set(ctx, makeToken(use, userId, DAYS), DAYS * 24 * 60 * 60),
    stop: (ctx: Ctx) => set(ctx, "", 0),
    /** Who is behind a change made from the page itself. */
    acting(ctx: Ctx): string {
      const origin = String(ctx.req.headers.origin ?? "");
      const host = URL.canParse(origin) ? new URL(origin).host : "";
      if (host !== ctx.req.headers.host && host !== new URL(ctx.base).host) throw new ApiError(403, `${use}/bad-origin`);
      const userId = user(ctx);
      if (!userId) throw new ApiError(401, `${use}/signed-out`);
      return userId;
    },
  };
}
