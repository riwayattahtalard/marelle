// "My PC" on the phone page: what each PC is doing, its downloads and
// updates, and the games it can start.

import { allows, answerFor, order, stateFor } from "../devices.ts";
import { ApiError, route, type Ctx } from "../http.ts";
import { findRow, gameAssets } from "../library.ts";
import { escape, localeOf } from "../page.ts";
import { bePhone, phoneOf } from "../phone-device.ts";
import { isDeviceOnline } from "../realtime.ts";
import { lookOf, readyFor } from "../port-looks.ts";
import { acting, cover, mine, named, pageOf, show, user } from "./phone.ts";
import { WORDS, askScript, gamesOf, pcsOf } from "./phone-remote.ts";

/** Draws what a PC says, every three seconds while the page is in front. */
const LIVE = `const el=(tag,cls,text)=>{const n=document.createElement(tag);if(cls)n.className=cls;if(text!=null)n.textContent=text;return n};
const split=key=>{const at=key.indexOf(":");return{shop:key.slice(0,at),objectId:key.slice(at+1)}};
const button=(pc,label,order,soft,sure)=>{const b=el("button",soft?"soft":"",label);b.type="button";b.dataset.pc=pc;b.dataset.ask=JSON.stringify(order);if(sure)b.dataset.sure=sure;return b};
const long=s=>s<60?"< 1 min":s<3600?Math.round(s/60)+" min":Math.floor(s/3600)+" h "+String(Math.round(s%3600/60)).padStart(2,"0");
function card(name,line,done,buttons){const p=el("div","panel"),r=el("div","row");r.append(el("b","",name),el("span","meta",line));p.append(r);
if(done!=null){const bar=el("progress");bar.max=1;bar.value=done;p.append(bar)}
if(buttons.length){const acts=el("div","acts");acts.append(...buttons);p.append(acts)}return p}
function draw(box,pc,s){const out=[];const part=(title,cards)=>{if(cards.length)out.push(el("h2","",title),...cards)};
part(W.running,s.running.map(g=>card(g.title??g.key,g.minutes+" min",null,[button(pc,W.close,{action:"close",...split(g.key)},true,W.closeSure)])));
part(W.downloads,s.downloads.map(d=>{const g=split(d.key),line=[W[d.state],Math.round(d.progress*100)+" %"];if(d.speed)line.push((d.speed/1048576).toFixed(1)+" M"+W.octet+"/s");if(d.seconds)line.push(W.left+" "+long(d.seconds));
const b=[];if(d.state==="active")b.push(button(pc,W.pause,{action:"download-pause",...g},true));if(d.state==="paused"||d.state==="error"||d.state==="queued")b.push(button(pc,W.resume,{action:"download-resume",...g},true));if(d.state==="queued")b.push(button(pc,W.first,{action:"download-first",...g},true));
return card(d.title??d.key,line.join(" · "),d.progress,b)}));
part(W.installs,s.installs.map(i=>card(i.name,"",i.progress??0,[])));
const ready=s.updates.filter(u=>u.ready).length;
part(W.updates,[...(ready>1?[card(W.updateAll,"",null,[button(pc,W.updateAll,{action:"update-all"})])]:[]),...s.updates.map(u=>card(u.name,u.line,u.working?u.progress??0:null,u.ready?[button(pc,W.update,{action:"update",shop:"launchbox",objectId:u.id},true)]:u.working?[]:[el("span","meta",W.there)]))]);
box.replaceChildren(...(out.length?out:[el("p","",W.nothing)]))}
async function look(){if(document.visibilityState!=="visible")return;for(const box of document.querySelectorAll("[data-live]")){
if(box.querySelector("button.sure"))continue;const a=await json("/phone/pc/"+box.dataset.live+"/state");
if(a.state&&typeof a.state==="object")draw(box,box.dataset.live,{running:[],downloads:[],updates:[],installs:[],...a.state});
else if(a.online===false)box.replaceChildren(el("p","",W.off));else if(typeof a.state==="string")box.replaceChildren(el("p","",W[a.reason]??W.lost))}}
(async()=>{for(;;){await look();await wait(3000)}})();`;

mine("/phone/pc", async (ctx, userId, texts) => {
  const locale = localeOf(ctx);
  const words = WORDS[locale];
  const phone = bePhone(ctx, userId);
  const pcs = pcsOf(userId);
  await readyFor(pcs.flatMap(gamesOf).map((key) => key.slice(key.indexOf(":") + 1)));
  const body = pcs.map((pc) => {
    const online = isDeviceOnline(pc.id);
    const head = `<h2>${escape(pc.name)}</h2><p class="meta">${online ? words.on : words.off}</p>`;
    if (!allows(pc, phone.id)) return `${head}<p>${escape(words.allow.replace("{phone}", () => phone.name))}</p>`;
    const games = gamesOf(pc).flatMap((key) => {
      const at = key.indexOf(":");
      const [shop, objectId] = [key.slice(0, at), key.slice(at + 1)];
      const row = findRow(userId, shop, objectId);
      if (!row || row.concealed) return [];
      const assets = gameAssets(shop, objectId, row.title);
      return [{ title: named(shop, objectId, assets.title), cover: assets.coverImageUrl ?? lookOf(objectId)?.cover ?? null, to: pageOf(shop, objectId) }];
    }).sort((a, b) => a.title.localeCompare(b.title, locale));
    const grid = games.map((game) => `<a class="game" title="${escape(game.title)}" href="${game.to}">${cover(game.cover, game.title)}<b>${escape(game.title)}</b></a>`).join("");
    return `${head}${online ? `<div data-live="${pc.id}"><p>${words.listening}</p></div>` : ""}${grid ? `<h2>${words.games}</h2><div class="grid">${grid}</div>` : ""}`;
  }).join("") || `<p>${words.none}</p>`;
  const octet = `W.octet=${JSON.stringify(locale === "fr" ? "o" : "B")};`;
  return show(ctx, "pc", texts.pc, `<p id="said" class="said done" role="status"></p>${body}`, `${askScript(locale)}\n${octet}${LIVE}`);
});

function phoneFor(ctx: Ctx, userId: string | null) {
  const phone = userId ? phoneOf(ctx, userId) : undefined;
  if (!phone) throw new ApiError(401, "phone/signed-out");
  return phone;
}
route("GET", "/phone/pc/:id/state", (ctx) => stateFor(phoneFor(ctx, user(ctx)), ctx.params.id!));
route("GET", "/phone/order/:id", (ctx) => answerFor(phoneFor(ctx, user(ctx)), ctx.params.id!));
route("POST", "/phone/pc/:id/ask", async (ctx) => {
  const phone = phoneFor(ctx, acting(ctx));
  return order(phone, ctx.params.id!, await ctx.json());
});
