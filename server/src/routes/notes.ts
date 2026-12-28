// The notes of the games, for the app. The phone page writes them too.

import { requireUser } from "../auth.ts";
import { route } from "../http.ts";
import { notesOf, writeNote } from "../notes.ts";

route("GET", "/profile/notes", (ctx) => notesOf(requireUser(ctx)));
route("PUT", "/profile/notes/:shop/:objectId", async (ctx) => {
  const userId = requireUser(ctx);
  const { text, updatedAt } = await ctx.json();
  return writeNote(userId, ctx.params.shop!, ctx.params.objectId!, text, updatedAt);
});
