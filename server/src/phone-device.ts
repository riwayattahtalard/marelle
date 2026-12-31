// The phone page as a device of the account, so that a PC can say yes to this
// phone and to no other. Its cookie opens nothing else: the session behind it
// can't be used to sign in to the app.

import { randomBytes } from "node:crypto";
import { signature } from "./auth.ts";
import { db, type Row } from "./db.ts";
import { changed, registerSession } from "./devices.ts";
import { rateLimit, type Ctx } from "./http.ts";

const NAME = "marelle_phone_device";
const DAYS = 180;
/** Never the hash of a refresh token, which is hexadecimal. */
const keyOf = (value: string) => `page:${signature("phone-device", value)}`;

const cookie = (ctx: Ctx, value: string, age: number) =>
  ctx.res.appendHeader("Set-Cookie", `${NAME}=${value}; Path=/phone; HttpOnly; SameSite=Strict; Max-Age=${age}${ctx.base.startsWith("https:") ? "; Secure" : ""}`);
const valueOf = (ctx: Ctx) => new RegExp(`(?:^|; )${NAME}=([\\w-]+)`).exec(String(ctx.req.headers.cookie ?? ""))?.[1] ?? "";

const nameOf = (ctx: Ctx) => /iPhone|iPad|Android/.exec(String(ctx.req.headers["user-agent"] ?? ""))?.[0] ?? "Web";

/** This phone, once it has opened "My PC". */
export function phoneOf(ctx: Ctx, userId: string): Row | undefined {
  const value = valueOf(ctx);
  return value ? db.get("SELECT * FROM devices WHERE token_hash = ? AND user_id = ?", keyOf(value), userId) : undefined;
}

export function bePhone(ctx: Ctx, userId: string): Row {
  const known = phoneOf(ctx, userId);
  if (known) {
    const now = Date.now();
    if (now - known.seen_at > 60_000) {
      db.run("UPDATE sessions SET used_at = ? WHERE token_hash = ?", now, known.token_hash);
      db.run("UPDATE devices SET seen_at = ? WHERE id = ?", now, known.id);
      cookie(ctx, valueOf(ctx), DAYS * 24 * 60 * 60);
    }
    return known;
  }
  // A browser that keeps no cookie would be a new phone at each look
  rateLimit(`phone-device:${userId}`, 10, 60 * 60_000);
  const value = randomBytes(32).toString("base64url");
  const key = keyOf(value);
  db.run("INSERT INTO sessions VALUES (?, ?, ?, ?)", key, userId, Date.now(), Date.now());
  const { id } = registerSession(key, { kind: "phone", name: nameOf(ctx), version: "web" });
  cookie(ctx, value, DAYS * 24 * 60 * 60);
  return db.get("SELECT * FROM devices WHERE id = ?", id)!;
}

export function forgetPhone(ctx: Ctx) {
  const value = valueOf(ctx);
  if (!value) return;
  const device = db.get("SELECT user_id FROM devices WHERE token_hash = ?", keyOf(value));
  db.run("DELETE FROM sessions WHERE token_hash = ?", keyOf(value));
  cookie(ctx, "", 0);
  if (device) changed(device.user_id);
}
