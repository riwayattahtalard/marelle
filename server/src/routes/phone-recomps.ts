// The catalog of the ports on the phone page, and "Install on my PC". The PC
// takes the port from its own catalog: the phone only names it.

import { allows } from "../devices.ts";
import { findRow } from "../library.ts";
import { escape, localeOf, redirect } from "../page.ts";
import { phoneOf } from "../phone-device.ts";
import { portOf, portsReady, searchPorts } from "../ports.ts";
import { isDeviceOnline } from "../realtime.ts";
import { cover, day, mine, pageOf, show } from "./phone.ts";
import { WORDS, askScript, gamesOf, pcsOf } from "./phone-remote.ts";

const TEXTS = {
  fr: { find: "Chercher un recomp, un jeu ou une console", go: "Chercher", none: "Aucun recomp ne correspond.", empty: "Le catalogue arrive. Revenez dans une minute.", more: "Suite", before: "Précédent", game: "Jeu", console: "Console", version: "Version", size: "Taille", date: "Sortie de cette version", needs: "Ce recomp demande vos propres fichiers du jeu d'origine. S'ils manquent, il faudra les indiquer sur le PC après l'installation.", install: "Installer sur {pc}", there: "Déjà installé sur {pc}.", page: "Voir sa page", back: "Tous les recomps", gone: "Ce recomp n'est plus proposé pour Windows." },
  en: { find: "Find a port, a game or a console", go: "Search", none: "No port matches.", empty: "The catalog is on its way. Come back in a minute.", more: "Next", before: "Previous", game: "Game", console: "Console", version: "Version", size: "Size", date: "This version came out", needs: "This port needs your own files of the original game. If they are missing, you will have to show them on the PC once it is installed.", install: "Install on {pc}", there: "Already installed on {pc}.", page: "See its page", back: "All the ports", gone: "This port is no longer offered for Windows." },
};
const PAGE = 48;
const portPage = (objectId: string) => `/phone/recomps/${encodeURIComponent(objectId)}`;

mine("/phone/recomps", async (ctx, _userId, texts) => {
  const words = TEXTS[localeOf(ctx)];
  await portsReady();
  const query = (ctx.query.get("q") ?? "").trim().slice(0, 80);
  const found = searchPorts(query);
  const last = Math.max(0, Math.ceil(found.length / PAGE) - 1);
  const at = Math.min(last, Math.max(0, Math.trunc(Number(ctx.query.get("page"))) || 0));
  const grid = found.slice(at * PAGE, (at + 1) * PAGE).map(({ objectId, port }) =>
    `<a class="game" title="${escape(port.name)}" href="${portPage(objectId)}">${cover(port.cover, port.name)}<b>${escape(port.name)}</b><small>${escape(port.origin)}</small></a>`).join("");
  const to = (page: number) => escape(`/phone/recomps?${new URLSearchParams({ ...(query ? { q: query } : {}), page: String(page) })}`);
  const turn = last ? `<nav class="small turn">${at ? `<a href="${to(at - 1)}">${words.before}</a>` : ""}<span class="meta">${at + 1} / ${last + 1}</span>${at < last ? `<a href="${to(at + 1)}">${words.more}</a>` : ""}</nav>` : "";
  const search = `<form method="get" action="/phone/recomps"><label>${words.find}<input name="q" type="search" enterkeyhint="search" value="${escape(query)}"></label></form>`;
  return show(ctx, "recomps", texts.recomps, `${search}${grid ? `<div class="grid">${grid}</div>${turn}` : `<p>${query ? words.none : words.empty}</p>`}`);
});

mine("/phone/recomps/:id", async (ctx, userId) => {
  const locale = localeOf(ctx);
  const words = TEXTS[locale];
  const objectId = ctx.params.id!;
  await portsReady();
  const port = portOf(objectId);
  if (!port) return redirect(ctx, "/phone/recomps");
  const phone = phoneOf(ctx, userId);
  const all = pcsOf(userId);
  const pcs = phone ? all.filter((pc) => allows(pc, phone.id)) : [];
  const key = `launchbox:${objectId}`;
  const order = escape(JSON.stringify({ action: "install", shop: "launchbox", objectId }));
  const states = pcs.map((pc) => {
    if (gamesOf(pc).includes(key)) return `<p>${escape(words.there.replace("{pc}", () => pc.name))}</p>`;
    if (!isDeviceOnline(pc.id)) return `<p>${escape(WORDS[locale].pcAway.replace("{pc}", () => pc.name))}</p>`;
    return port.pc ? `<div class="acts"><button type="button" data-pc="${pc.id}" data-ask="${order}">${escape(words.install.replace("{pc}", () => pc.name))}</button></div>` : "";
  }).join("") || (all.length ? `<p><a href="/phone/pc">${escape(WORDS[locale].toAllow)}</a></p>` : `<p>${WORDS[locale].none}</p>`);
  const fact = (name: string, value: string) => (value ? `<p class="panel row"><span>${name}</span><b>${escape(value)}</b></p>` : "");
  const released = Number.isFinite(Date.parse(port.released)) ? day(locale, port.released) : "";
  const body = `<div class="head">${port.cover ? cover(port.cover) : ""}</div>${port.pc ? "" : `<p>${words.gone}</p>`}${states}<p id="said" class="said done" role="status"></p>
${port.blurb ? `<p lang="en">${escape(port.blurb)}</p>` : ""}${port.needs ? `<p>${words.needs}</p>` : ""}
${fact(words.game, port.game)}${fact(words.console, port.origin)}${fact(words.version, port.version)}${fact(words.size, port.size)}${fact(words.date, released)}
${findRow(userId, "launchbox", objectId) ? `<p><a href="${pageOf("launchbox", objectId)}">${words.page}</a></p>` : ""}<p><a href="/phone/recomps">${words.back}</a></p>`;
  return show(ctx, "recomps", port.name, body, askScript(locale));
});
