// "Right now" on the phone page: a second screen beside the game that runs.
// How long it has been on, what is left to unlock, its note, the PC's
// battery, and the buttons that can wait for no menu. What the PC does comes
// from its state, as on "My PC"; the page asks again every three seconds.

import { config } from "../config.ts";
import { allows, stateFor } from "../devices.ts";
import { ApiError, route } from "../http.ts";
import { achievementsOf, findRow, gameAssets } from "../library.ts";
import { noteOf, writeNote } from "../notes.ts";
import { escape, localeOf } from "../page.ts";
import { phoneOf } from "../phone-device.ts";
import { portOf, readyFor } from "../ports.ts";
import { currentSession, isDeviceOnline } from "../realtime.ts";
import { acting, cover, mine, moreLink, pageOf, show, titleOf, user } from "./phone.ts";
import { WORDS, askScript, pcsOf } from "./phone-remote.ts";
import { unlocks } from "./profile.ts";

const TEXTS = {
  fr: {
    title: "En ce moment", none: "Aucun jeu ne tourne sur vos PC.", looking: "Regarde ce qui tourne…", toAllow: "Pour suivre une partie d'ici, commencez par « Mon PC ».", since: "Depuis", achievements: "Succès", next: "Les plus proches", secret: "Succès caché", players: "% des joueurs", all: "Voir tous les succès", allGot: "Tous les succès sont obtenus.",
    note: "Note", hint: "Où j'en suis, un code, une idée…", save: "Enregistrer la note", saved: "Note enregistrée.", lost: "Pas de réponse du serveur.", page: "Page du jeu", open: "Ouvrir sa page",
  },
  en: {
    title: "Right now", none: "No game is running on your PCs.", looking: "Looking at what is running…", toAllow: "To follow a game from here, begin with \"My PC\".", since: "For", achievements: "Achievements", next: "The closest ones", secret: "Hidden achievement", players: "% of players", all: "See all the achievements", allGot: "Every achievement is unlocked.",
    note: "Note", hint: "Where I stopped, a code, an idea…", save: "Save the note", saved: "Note saved.", lost: "No answer from the server.", page: "Page of the game", open: "Open its page",
  },
};
const NEXT = 5;
const PATIENCE = 20_000;

/** The page beside ours on this machine (`PHONE_LINK`) may see a game run too,
 *  on a console for example: its name and where to ask. */
export function besideAt(setting: string): { name: string; at: string } | null {
  const [name, where] = setting.split("|").map((part) => part.trim());
  return name && /^:\d{1,5}\/phone\/[\w/-]+$/.test(where ?? "") ? { name, at: `http://127.0.0.1${where}/now` } : null;
}
const BESIDE = `const beside=document.getElementById("beside");
(async()=>{for(;;){if(document.visibilityState==="visible")try{const a=await(await fetch("/phone/now/beside")).json();beside.hidden=!a.title;if(a.title){beside.querySelector("b").textContent=a.title;beside.querySelector("span").textContent=[beside.dataset.name,a.facts].filter(Boolean).join(" · ")}}catch{}
await new Promise(done=>setTimeout(done,20000))}})();`;

/** `N`: the words, the game shown (`key`) and how many achievements it had. */
const SCRIPT = `const $=id=>document.getElementById(id);
const long=m=>m<60?m+" min":Math.floor(m/60)+" h "+String(m%60).padStart(2,"0");
const split=key=>{const at=key.indexOf(":");return{shop:key.slice(0,at),objectId:key.slice(at+1)}};
function button(pc,label,order,soft,sure){const b=document.createElement("button");b.type="button";b.textContent=label;if(soft)b.className="soft";b.dataset.pc=pc;b.dataset.ask=JSON.stringify(order);if(sure)b.dataset.sure=sure;return b}
function draw(pc,name,s,g){const one=split(g.key),acts=[];
if(g.canHold)acts.push(button(pc,g.held?W.unhold:W.hold,{action:g.held?"unhold":"hold",...one},false));
acts.push(button(pc,W.screenshot,{action:"screenshot"},true));if(s.clips)acts.push(button(pc,W.clip,{action:"clip"},true));
acts.push(button(pc,W.close,{action:"close",...one},true,W.closeSure));
if(!$("acts").querySelector(".sure"))$("acts").replaceChildren(...acts);
const facts=[name,long(g.minutes)+(g.held?" · "+W.held:"")];if(s.battery)facts.push(W.battery+" "+s.battery.percent+" %"+(s.battery.plugged?" ("+W.plugged+")":""));$("facts").textContent=facts.join(" · ")}
const note=$("note");let empty=0,kept=note?note.value:"";
async function look(){if(document.visibilityState!=="visible")return;let heard=false;for(const pc of N.pcs){const a=await json("/phone/pc/"+pc.id+"/state");if(!a.state||typeof a.state!=="object")continue;heard=true;
const g=(a.state.running??[]).find(g=>g.key===N.key)??(a.state.running??[])[0];if(!g)continue;empty=0;
if(g.key!==N.key){location.replace("/phone/now?game="+encodeURIComponent(g.key));return}draw(pc.id,pc.name,a.state,g);
const u=await json("/phone/now/unlocked?game="+encodeURIComponent(g.key));if(typeof u.count==="number"&&u.count!==N.count&&note.value===kept&&document.activeElement!==note)location.reload();return}
if(!heard)return;if(!N.key)$("idle").textContent=N.none;else if(++empty>1){$("facts").textContent=N.none;$("acts").replaceChildren()}}
if(note){addEventListener("beforeunload",e=>{if(note.value!==kept)e.preventDefault()});
$("keep").addEventListener("click",async()=>{const text=note.value,a=await json("/phone/now/note",{game:N.key,text});if(a.saved){kept=text;said.textContent=N.saved}else said.textContent=N.lost})}
(async()=>{for(;;){await look();await wait(3000)}})();`;

const split = (key: string) => {
  const at = key.indexOf(":");
  return { shop: key.slice(0, at), objectId: key.slice(at + 1) };
};

mine("/phone/now", async (ctx, userId) => {
  const locale = localeOf(ctx);
  const words = TEXTS[locale];
  const phone = phoneOf(ctx, userId);
  const pcs = phone ? pcsOf(userId).filter((pc) => allows(pc, phone.id)) : [];
  // Asked now, so that they have answered when the page looks
  for (const pc of pcs) if (isDeviceOnline(pc.id)) stateFor(phone!, pc.id);
  const now = currentSession(userId);
  const asked = ctx.query.get("game") ?? (now ? `${now.shop}:${now.objectId}` : "");
  const { shop, objectId } = split(asked);
  const row = asked.includes(":") ? findRow(userId, shop, objectId) : undefined;
  const known = { pcs: pcs.map((pc) => ({ id: pc.id, name: pc.name })), key: row ? asked : "", count: 0, none: words.none, saved: words.saved, lost: words.lost };
  const script = () => `${askScript(locale)}\nconst N=${JSON.stringify(known).replace(/</g, "\\u003c")};\n${SCRIPT}`;
  const more = besideAt(config.phoneLink) ? moreLink(config.phoneLink, ctx.base) : null;
  const beside = more ? `<div id="beside" class="panel" data-name="${escape(more.name)}" hidden><b></b><br><span class="meta"></span><p class="meta"><a href="${escape(more.to)}">${escape(words.open)}</a></p></div>` : "";
  const then = more ? `\n${BESIDE}` : "";
  const allow = pcs.length ? "" : `<p class="meta"><a href="/phone/pc">${escape(words.toAllow)}</a></p>`;
  if (!row) return show(ctx, "pc", words.title, `${beside}<p id="idle">${pcs.length ? words.looking : words.none}</p>${allow}<p id="said" class="said" role="status"></p>`, (pcs.length ? script() : "") + then);

  await readyFor([objectId]);
  const unlocked = unlocks(userId, shop, objectId);
  known.count = unlocked.size;
  const all = await achievementsOf(shop, objectId, locale).catch(() => []);
  const left = all.filter((one) => !unlocked.has(one.name.toUpperCase())).sort((a, b) => (b.globalUnlockPercentage ?? 0) - (a.globalUnlockPercentage ?? 0));
  const line = (one: (typeof all)[number]) => {
    const icon = one.icongray || one.icon;
    const rare = one.globalUnlockPercentage === null ? "" : `<span class="meta">${one.globalUnlockPercentage.toLocaleString(locale, { maximumFractionDigits: 1 })} ${words.players}</span>`;
    return `<div class="panel ach">${URL.canParse(icon) ? `<img src="${escape(icon)}" alt="" loading="lazy">` : "<i></i>"}<div><b>${escape(one.hidden ? words.secret : one.displayName)}</b>${one.hidden ? "" : `<span class="meta">${escape(one.description)}</span>`}${rare}</div></div>`;
  };
  const got = all.length - left.length;
  const achievements = all.length
    ? `<h2>${words.achievements}</h2><div class="panel"><div class="row"><span>${words.achievements}</span><b>${got} / ${all.length}</b></div><progress max="${all.length}" value="${got}"></progress></div>${left.length ? `<h2>${words.next}</h2>${left.slice(0, NEXT).map(line).join("")}<p><a href="${pageOf(shop, objectId)}/achievements">${words.all}</a></p>` : `<p>${words.allGot}</p>`}`
    : "";
  const title = titleOf(userId, shop, objectId);
  const picture = gameAssets(shop, objectId, row.title).coverImageUrl ?? portOf(objectId)?.cover ?? null;
  const since = now && `${now.shop}:${now.objectId}` === asked ? `${words.since} ${Math.round(now.seconds / 60)} min` : "";
  const body = `${beside}<div class="pick"><div class="game">${cover(picture, title)}</div><div><b>${escape(words.title)}</b><span id="facts" class="meta">${since}</span><span class="meta"><a href="${pageOf(shop, objectId)}">${words.page}</a></span></div></div><div id="acts" class="acts"></div><p id="said" class="said stays" role="status"></p>${allow}
<label>${words.note}<textarea id="note" class="short" placeholder="${escape(words.hint)}">${escape(noteOf(userId, shop, objectId).text)}</textarea></label><div class="acts"><button type="button" id="keep" class="soft">${words.save}</button></div>${achievements}`;
  return show(ctx, "pc", title, body, script() + then);
});

const reader = (key: unknown, userId: string | null) => {
  if (!userId) throw new ApiError(401, "phone/signed-out");
  const { shop, objectId } = split(typeof key === "string" ? key : "");
  if (!findRow(userId, shop, objectId)) throw new ApiError(404, "game/not-found");
  return { userId, shop, objectId };
};
/** Asked from here: the browser can't read a page of another port. It is given
 *  the phone's cookie of this page, and says itself whom it answers. */
route("GET", "/phone/now/beside", async (ctx) => {
  if (!user(ctx)) throw new ApiError(401, "phone/signed-out");
  const beside = besideAt(config.phoneLink);
  const cookie = /(?:^|; )(marelle_phone=[^;]+)/.exec(String(ctx.req.headers.cookie ?? ""))?.[1];
  if (!beside || !cookie) return {};
  try {
    const answer = await fetch(beside.at, { headers: { cookie }, redirect: "error", signal: AbortSignal.timeout(PATIENCE) });
    const said = answer.ok ? ((await answer.json()) as Record<string, unknown>) : {};
    const line = (value: unknown) => (typeof value === "string" ? value.slice(0, 200) : "");
    return line(said.title) ? { title: line(said.title), facts: line(said.facts) } : {};
  } catch {
    return {};
  }
});
route("GET", "/phone/now/unlocked", (ctx) => {
  const { userId, shop, objectId } = reader(ctx.query.get("game"), user(ctx));
  return { count: unlocks(userId, shop, objectId).size };
});
route("POST", "/phone/now/note", async (ctx) => {
  const me = acting(ctx);
  const { game, text } = await ctx.json();
  const { userId, shop, objectId } = reader(game, me);
  writeNote(userId, shop, objectId, text);
  return { saved: true };
});
