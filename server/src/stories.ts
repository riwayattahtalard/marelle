// How long the story of a player's games lasts, in hours. The PC knows it
// (HowLongToBeat) and tells it with its games; the phone page only reads it.

import { cached, keep } from "./catalogue/games.ts";
import { ApiError } from "./http.ts";

const MOST = 5000;
const keyOf = (userId: string) => `stories:${userId}`;

export function tellStories(userId: string, given: unknown) {
  const all = Object.entries(given && typeof given === "object" && !Array.isArray(given) ? given : { "": "" });
  if (all.length > MOST || all.some(([key, hours]) => !key || key.length > 300 || typeof hours !== "number" || !(hours > 0 && hours < 10_000))) throw new ApiError(400, "device/bad-stories");
  keep(keyOf(userId), { ...storiesOf(userId), ...Object.fromEntries(all) });
}
export const storiesOf = (userId: string) => cached<Record<string, number>>(keyOf(userId)) ?? {};
