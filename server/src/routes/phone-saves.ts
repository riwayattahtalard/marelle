// The older versions of a game's save on the phone page, and putting one back.

import { db } from "../db.ts";
import { ApiError, route } from "../http.ts";
import { escape, localeOf, redirect } from "../page.ts";
import { HISTORY, putBack, versionsOf } from "../save-versions.ts";
import { readForm } from "../upload.ts";
import { acting, mine, moment, saveName, show, size } from "./phone.ts";

const TEXTS = {
  fr: {
    what: `Marelle garde les ${HISTORY} versions d'avant. Remettez-en une si une partie est perdue ou abîmée : le PC la prend au prochain lancement du jeu. Fermez le jeu d'abord.`, now: "La plus récente", back: "Toutes les sauvegardes", put: "Remettre celle-ci",
    none: "Aucune version d'avant pour l'instant.", done: "C'est fait. La version que vous aviez reste dans la liste.", failed: "Cette version n'a pas pu être remise.", file: "fichier", files: "fichiers",
  },
  en: {
    what: `Marelle keeps the ${HISTORY} versions before. Put one back if a game is lost or broken: the PC takes it the next time the game starts. Close the game first.`, now: "The latest", back: "All the saves", put: "Put this one back",
    none: "No earlier version yet.", done: "Done. The version you had stays in the list.", failed: "This version couldn't be put back.", file: "file", files: "files",
  },
};

mine("/phone/saves/:id", (ctx, userId) => {
  const row = db.get("SELECT * FROM snapshots WHERE id = ? AND user_id = ?", ctx.params.id, userId);
  if (!row) return redirect(ctx, "/phone/saves");
  const locale = localeOf(ctx);
  const words = TEXTS[locale];
  const said = ctx.query.get("said");
  const lines = versionsOf(row).map((one) => `<div class="panel"><div class="row"><b>${one.current ? words.now : moment(locale, one.updatedAt)}</b><span>${size(locale, one.totalSizeBytes)}</span></div><span class="meta">${one.current ? `${moment(locale, one.updatedAt)} · ` : ""}${one.fileCount} ${one.fileCount === 1 ? words.file : words.files}</span>${one.current ? "" : `<form method="post"><div class="acts"><button name="version" value="${one.version}" class="soft">${words.put}</button></div></form>`}</div>`);
  const note = said === "done" ? `<p class="done" role="status">${words.done}</p>` : said ? `<p class="error" role="alert">${words.failed}</p>` : "";
  return show(ctx, "saves", saveName(userId, row), `<p><a href="/phone/saves">${words.back}</a></p>${note}<p>${escape(words.what)}</p>${lines.join("")}${lines.length > 1 ? "" : `<p>${words.none}</p>`}`);
});
route("POST", "/phone/saves/:id", async (ctx) => {
  const userId = acting(ctx);
  const version = Number((await readForm(ctx)).get("version"));
  let said = "done";
  try {
    await putBack(userId, ctx.params.id!, version);
  } catch (error) {
    if (!(error instanceof ApiError)) throw error;
    said = "failed";
  }
  return redirect(ctx, `/phone/saves/${encodeURIComponent(ctx.params.id!)}?said=${said}`);
});
