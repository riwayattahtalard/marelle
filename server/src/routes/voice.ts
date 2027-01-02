// The rooms where players talk; the voice itself goes through `/voice`.

import { requireUser } from "../auth.ts";
import { route, str } from "../http.ts";
import { invite, roomsFor } from "../voice.ts";

route("GET", "/profile/voice", (ctx) => roomsFor(ctx.base, requireUser(ctx)));
route("POST", "/profile/voice/:room/invite", async (ctx) => invite(ctx.base, requireUser(ctx), ctx.params.room!, str((await ctx.json()).friendId, "voice/bad-friend", 60)));
