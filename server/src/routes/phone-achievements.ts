// The achievements of a game on the phone page.

import { achievementsOf, findRow } from "../library.ts";
import { escape, localeOf, redirect } from "../page.ts";
import { day, mine, pageOf, show, titleOf } from "./phone.ts";
import { unlocks } from "./profile.ts";

const TEXTS = {
  fr: { got: "Obtenus", left: "À obtenir", secret: "Succès caché", secretText: "Sa description se dévoile une fois obtenu.", rare: "{n} % des joueurs", none: "Aucun succès connu pour ce jeu.", back: "Retour au jeu" },
  en: { got: "Unlocked", left: "Still to get", secret: "Hidden achievement", secretText: "Its description shows once unlocked.", rare: "{n}% of players", none: "No known achievement for this game.", back: "Back to the game" },
};

mine("/phone/game/:shop/:objectId/achievements", async (ctx, userId) => {
  const { shop, objectId } = ctx.params as { shop: string; objectId: string };
  if (!findRow(userId, shop, objectId)) return redirect(ctx, "/phone");
  const locale = localeOf(ctx);
  const words = TEXTS[locale];
  const unlocked = unlocks(userId, shop, objectId);
  // A shop that doesn't answer leaves the page empty, not broken
  const all = (await achievementsOf(shop, objectId, locale).catch(() => [])).map((one) => ({ ...one, at: unlocked.get(one.name.toUpperCase()) ?? null, got: unlocked.has(one.name.toUpperCase()) }));
  const got = all.filter((one) => one.got).sort((a, b) => (b.at ?? 0) - (a.at ?? 0));
  const left = all.filter((one) => !one.got).sort((a, b) => (b.globalUnlockPercentage ?? 0) - (a.globalUnlockPercentage ?? 0));
  const line = (one: (typeof all)[number]) => {
    const secret = one.hidden && !one.got;
    const icon = one.got ? one.icon : one.icongray || one.icon;
    const rare = one.globalUnlockPercentage === null ? "" : words.rare.replace("{n}", one.globalUnlockPercentage.toLocaleString(locale, { maximumFractionDigits: 1 }));
    const meta = [one.at ? day(locale, one.at < 1e11 ? one.at * 1000 : one.at) : "", rare].filter(Boolean).join(" · ");
    return `<div class="panel ach">${URL.canParse(icon) ? `<img src="${escape(icon)}" alt="" loading="lazy">` : `<i></i>`}<div><b>${escape(secret ? words.secret : one.displayName)}</b><span class="meta">${escape(secret ? words.secretText : one.description)}</span>${meta ? `<span class="meta">${escape(meta)}</span>` : ""}</div></div>`;
  };
  const part = (title: string, list: typeof all) => (list.length ? `<h2>${title} (${list.length})</h2>${list.map(line).join("")}` : "");
  const bar = all.length ? `<div class="panel"><div class="row"><span>${words.got}</span><b>${got.length} / ${all.length}</b></div><progress max="${all.length}" value="${got.length}"></progress></div>` : `<p>${words.none}</p>`;
  return show(ctx, "library", titleOf(userId, shop, objectId), `<p><a href="${pageOf(shop, objectId)}">${words.back}</a></p>${bar}${part(words.got, got)}${part(words.left, left)}`);
});
