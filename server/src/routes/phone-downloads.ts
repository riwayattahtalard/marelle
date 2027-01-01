// A game that is on no PC, found in the catalogue and downloaded by the PC.
// The PC says which versions its own sources have, and takes one of them by
// the id it gave: no link and no folder goes through here.

import { findGame, search, assetsOf } from "../catalogue/games.ts";
import { firstGames } from "../catalogue/jobs.ts";
import { allows } from "../devices.ts";
import { findRow, gameAssets } from "../library.ts";
import { escape, localeOf, redirect } from "../page.ts";
import { phoneOf } from "../phone-device.ts";
import { isDeviceOnline } from "../realtime.ts";
import { cover, mine, pageOf, show } from "./phone.ts";
import { WORDS, askScript, findPage, gamesOf, pcsOf } from "./phone-remote.ts";

const TEXTS = {
  fr: { title: "Télécharger un jeu", find: "Nom du jeu", pc: "Jeux PC", console: "Consoles", hint: "Cherchez un jeu : votre PC dira les versions que ses sources proposent.", none: "Aucun jeu ne correspond.", versions: "Voir les versions sur {pc}", there: "Déjà installé sur {pc}.", page: "Voir sa page", back: "Chercher un autre jeu", follow: "Suivre dans « Mon PC »" },
  en: { title: "Download a game", find: "Name of the game", pc: "PC games", console: "Consoles", hint: "Find a game: your PC will say which versions its sources have.", none: "No game matches.", versions: "See the versions on {pc}", there: "Already installed on {pc}.", page: "See its page", back: "Find another game", follow: "Follow in \"My PC\"" },
};
const SHOWN = 30;

/** Draws the versions a PC answered with; each has its button. */
const LIST = `const el=(tag,cls,text)=>{const n=document.createElement(tag);if(cls)n.className=cls;if(text!=null)n.textContent=text;return n};
document.addEventListener("click",async e=>{const b=e.target.closest("button[data-versions]");if(!b||b.disabled)return;
const game=JSON.parse(b.dataset.versions),pc=b.dataset.on,box=document.getElementById("v-"+pc);b.disabled=true;
const a=await ask(pc,{action:"versions",...game});b.disabled=false;if(a?.state!=="done")return;said.textContent="";
box.replaceChildren(...(a.versions??[]).map(v=>{const p=el("div","panel"),d=Date.parse(v.date);p.append(el("b","wrap",v.title),el("span","meta block",[v.size,v.source,Number.isNaN(d)?"":new Date(d).toLocaleDateString(document.documentElement.lang,{dateStyle:"medium"}),v.way].filter(Boolean).join(" · ")));
if(v.fits){const acts=el("div","acts"),get=el("button","",W.download);get.type="button";get.dataset.pc=pc;get.dataset.sure=W.downloadSure.replace("{size}",v.size||"?");get.dataset.ask=JSON.stringify({action:"download",...game,version:v.id});acts.append(get);p.append(acts)}else p.append(el("span","meta block",W["no-room"]));return p}))});`;

mine("/phone/find", async (ctx) => {
  const words = TEXTS[localeOf(ctx)];
  const query = (ctx.query.get("q") ?? "").trim().slice(0, 80);
  const shop = ctx.query.get("shop") === "launchbox" ? "launchbox" : "steam";
  if (query) await firstGames(shop);
  const games = query ? search({ title: query, shop, take: SHOWN, skip: 0 }).games : [];
  const kinds = (["steam", "launchbox"] as const).map((one) => `<a href="${escape(`/phone/find?${new URLSearchParams({ shop: one, ...(query ? { q: query } : {}) })}`)}"${one === shop ? ' aria-current="true"' : ""}>${one === "steam" ? words.pc : words.console}</a>`).join("");
  const grid = games.map((game) => `<a class="game" title="${escape(game.title)}" href="${findPage(game.shop, game.object_id)}">${cover(assetsOf(game).coverImageUrl, game.title)}<b>${escape(game.title)}</b><small>${escape([game.platform, game.year].filter(Boolean).join(" · "))}</small></a>`).join("");
  const form = `<form method="get" action="/phone/find"><input type="hidden" name="shop" value="${shop}"><label>${words.find}<input name="q" type="search" enterkeyhint="search" value="${escape(query)}"${query ? "" : " autofocus"}></label></form>`;
  return show(ctx, "library", words.title, `<nav class="small">${kinds}</nav>${form}${grid ? `<div class="grid">${grid}</div>` : `<p>${query ? words.none : words.hint}</p>`}`);
});

mine("/phone/find/:shop/:objectId", (ctx, userId) => {
  const { shop, objectId } = ctx.params as { shop: string; objectId: string };
  const locale = localeOf(ctx);
  const words = TEXTS[locale];
  const row = findRow(userId, shop, objectId);
  const game = findGame(shop, objectId);
  if ((!row && !game) || (shop !== "steam" && shop !== "launchbox") || objectId.startsWith("ext_")) return redirect(ctx, "/phone/find");
  const assets = gameAssets(shop, objectId, row?.title ?? null);
  const phone = phoneOf(ctx, userId);
  const all = pcsOf(userId);
  const key = `${shop}:${objectId}`;
  const order = escape(JSON.stringify({ shop, objectId }));
  const on = (text: string, name: string) => escape(text.replace("{pc}", () => name));
  const pcs = (phone ? all.filter((pc) => allows(pc, phone.id)) : []).map((pc) => {
    if (gamesOf(pc).includes(key)) return `<p>${on(words.there, pc.name)}</p>`;
    if (!isDeviceOnline(pc.id)) return `<p>${on(WORDS[locale].pcAway, pc.name)}</p>`;
    return `<div class="acts"><button type="button" data-on="${pc.id}" data-versions="${order}">${on(words.versions, pc.name)}</button></div><div id="v-${pc.id}" class="versions"></div>`;
  }).join("") || (all.length ? `<p><a href="/phone/pc">${escape(WORDS[locale].toAllow)}</a></p>` : `<p>${WORDS[locale].none}</p>`);
  const about = [game?.platform, game?.year].filter(Boolean).join(" · ");
  // The status comes after the buttons: a list of versions is long
  const body = `<div class="head">${cover(assets.coverImageUrl, assets.title)}</div>${about ? `<p class="meta">${escape(about)}</p>` : ""}<p id="said" class="said done stays" role="status"></p>${pcs}
<p><a href="/phone/pc">${escape(words.follow)}</a></p>${row ? `<p><a href="${pageOf(shop, objectId)}">${words.page}</a></p>` : ""}<p><a href="/phone/find">${words.back}</a></p>`;
  return show(ctx, "library", assets.title, body, `${askScript(locale)}\n${LIST}`);
});
