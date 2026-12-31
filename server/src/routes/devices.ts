// The devices of an account, and what a phone asks of a PC.

import { answerOf, ask, describe, devices, finishPairing, register, remove, settle, startPairing, stateOf, takeOrder, tellState, wakeOf } from "../devices.ts";
import { rateLimit, route, str } from "../http.ts";

route("POST", "/auth/device", async (ctx) => {
  rateLimit(`refresh:${ctx.ip}`, 60, 60_000);
  const body = await ctx.json();
  return register(str(body.refreshToken, "auth/invalid-refresh-token", 200), body);
});
route("POST", "/auth/pair", startPairing);
route("POST", "/auth/pair/claim", finishPairing);

route("GET", "/profile/devices", devices);
route("PUT", "/profile/devices/mine", describe);
route("PUT", "/profile/devices/mine/state", tellState);
route("DELETE", "/profile/devices/:id", (ctx) => remove(ctx, ctx.params.id!));
route("GET", "/profile/devices/:id/state", (ctx) => stateOf(ctx, ctx.params.id!));
route("POST", "/profile/devices/:id/commands", (ctx) => ask(ctx, ctx.params.id!));

route("POST", "/profile/devices/:id/wake", (ctx) => wakeOf(ctx, ctx.params.id!));

route("GET", "/profile/commands/:id", (ctx) => answerOf(ctx, ctx.params.id!));
route("POST", "/profile/commands/:id/take", (ctx) => takeOrder(ctx, ctx.params.id!));
route("PUT", "/profile/commands/:id", (ctx) => settle(ctx, ctx.params.id!));
