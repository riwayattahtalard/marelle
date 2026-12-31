import { requireUser } from "../auth.ts";
import { setGoal } from "../goals.ts";
import { route } from "../http.ts";

route("PUT", "/profile/goals", async (ctx) => {
  const userId = requireUser(ctx);
  const { scale, kind, target } = await ctx.json();
  return setGoal(userId, scale, kind, target);
});
