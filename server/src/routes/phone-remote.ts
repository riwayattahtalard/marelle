// What the phone pages share to ask a PC: the buttons, their words and the
// script behind them. The rules are those of `devices.ts`.

import { db, type Row } from "../db.ts";
import { allows } from "../devices.ts";
import type { Ctx } from "../http.ts";
import { escape, localeOf } from "../page.ts";
import { phoneOf } from "../phone-device.ts";
import { isDeviceOnline } from "../realtime.ts";
import { parseJson } from "../util.ts";

export const WORDS = {
  fr: {
    launch: "Lancer sur {pc}", close: "Fermer le jeu", closeSure: "Fermer ? Ce qui n'est pas enregistré est perdu", running: "En jeu", nothing: "Rien ne tourne, et rien n'attend.", listening: "Demande au PC ce qu'il fait…",
    downloads: "Téléchargements", updates: "Mises à jour prêtes", installs: "Installation en cours", games: "Prêts sur ce PC", on: "Allumé", off: "Éteint, ou Marelle est fermée",
    active: "En cours", extracting: "Extraction", queued: "En attente", paused: "En pause", error: "Arrêté par une erreur", left: "reste",
    pause: "Pause", resume: "Reprendre", first: "Passer devant", update: "Mettre à jour", updateAll: "Tout mettre à jour", there: "À faire sur le PC",
    asking: "Demandé…", done: "C'est fait.", failed: "Le PC n'a pas pu le faire.", refused: "Le PC a refusé.", expired: "Le PC n'a pas répondu à temps.", lost: "Pas de réponse du serveur.",
    "not-allowed": "Le PC ne l'autorise plus.", "device/not-allowed": "Le PC ne l'autorise plus.", "device/away": "Le PC est éteint, ou Marelle y est fermée.", "not-installed": "Ce jeu n'est plus installé sur ce PC.", busy: "Un autre jeu tourne déjà.",
    "on-pc": "À faire sur le PC.", "not-seen": "Demandé, mais le jeu ne s'est pas montré.", "still-running": "Le jeu tourne encore.", "not-running": "Ce jeu ne tourne plus.", "no-download": "Ce téléchargement n'existe plus.", "already": "Il tourne déjà.",
    none: "Aucun PC pour l'instant. Ouvrez Marelle sur votre PC, à jour et connectée à ce serveur.",
    allow: "Sur ce PC, ouvrez Marelle : Réglages, Général, Téléphone. Allumez le pilotage, puis cochez « {phone} ». Revenez ensuite sur cette page.",
  },
  en: {
    launch: "Play on {pc}", close: "Close the game", closeSure: "Close? What isn't saved is lost", running: "Playing", nothing: "Nothing is running, and nothing waits.", listening: "Asking the PC what it is doing…",
    downloads: "Downloads", updates: "Updates ready", installs: "Being installed", games: "Ready on this PC", on: "On", off: "Off, or Marelle is closed",
    active: "Under way", extracting: "Extracting", queued: "Waiting", paused: "Paused", error: "Stopped by an error", left: "left:",
    pause: "Pause", resume: "Resume", first: "Move to the front", update: "Update", updateAll: "Update all", there: "To do on the PC",
    asking: "Asked…", done: "Done.", failed: "The PC couldn't do it.", refused: "The PC refused.", expired: "The PC didn't answer in time.", lost: "No answer from the server.",
    "not-allowed": "The PC no longer allows it.", "device/not-allowed": "The PC no longer allows it.", "device/away": "The PC is off, or Marelle is closed there.", "not-installed": "This game is no longer installed on that PC.", busy: "Another game is running.",
    "on-pc": "To do on the PC.", "not-seen": "Asked, but the game didn't show up.", "still-running": "The game is still running.", "not-running": "This game is no longer running.", "no-download": "This download is gone.", "already": "It is running already.",
    none: "No PC yet. Open Marelle on your PC, up to date and connected to this server.",
    allow: "On that PC, open Marelle: Settings, General, Phone. Turn the control on, then tick \"{phone}\". Then come back to this page.",
  },
};

export const PC_STYLE = `progress{display:block;width:100%;height:8px;margin-top:10px;border:0;border-radius:4px;overflow:hidden;background:#4a3553;appearance:none;-webkit-appearance:none}progress::-webkit-progress-bar{background:#4a3553}progress::-webkit-progress-value{background:#e8f15b}progress::-moz-progress-bar{background:#e8f15b}
.acts{display:flex;flex-wrap:wrap;gap:8px;margin-top:12px}.acts button{width:auto;margin:0;padding:11px 16px;font-size:15px}button.soft{background:#38253f;color:#f6effa}button.sure{background:#f0566a;color:#1b1120}button:disabled{opacity:.55}.said{min-height:1.5em;margin:10px 0 0}.grid.free{grid-template-columns:repeat(auto-fill,minmax(150px,1fr))}.game.wide img,.game.wide .art{aspect-ratio:16/9}`;

/** Buttons are `data-pc` and `data-ask`; `data-sure` asks for a second touch. */
export const askScript = (locale: "fr" | "en") => `const W=${JSON.stringify(WORDS[locale]).replace(/</g, "\\u003c")};
const newId=()=>[...crypto.getRandomValues(new Uint8Array(16))].map(b=>b.toString(16).padStart(2,"0")).join("");
const wait=ms=>new Promise(done=>setTimeout(done,ms));
const json=async(path,body)=>{for(let left=3;;){try{const r=await fetch(path,body?{method:"POST",headers:{"Content-Type":"application/json"},body:JSON.stringify(body)}:{});const answer=await r.json();return r.ok?answer:{state:"refused",reason:answer.code}}catch{if(!--left)return{state:"lost"};await wait(1000)}}};
const said=document.getElementById("said");let busy=false;
async function ask(pc,order){if(busy)return;busy=true;said.textContent=W.asking;
const id=newId();let a=await json("/phone/pc/"+pc+"/ask",{...order,id});const end=Date.now()+75000;
while((a.state==="waiting"||a.state==="taken")&&Date.now()<end){await wait(1000);a=await json("/phone/order/"+id)}
said.textContent=a.state==="done"?W.done:a.reason==="running"?W.already:Object.hasOwn(W,a.reason??"")?W[a.reason]:W[a.state]??W.lost;busy=false}
document.addEventListener("click",e=>{const b=e.target.closest("button[data-ask]");if(!b)return;
if(b.dataset.sure&&!b.classList.contains("sure")){const was=b.textContent;b.textContent=b.dataset.sure;b.classList.add("sure");setTimeout(()=>{b.textContent=was;b.classList.remove("sure")},5000);return}
ask(b.dataset.pc,JSON.parse(b.dataset.ask))});`;

export const pcsOf = (userId: string) => db.all("SELECT * FROM devices WHERE user_id = ? AND kind = 'pc' ORDER BY seen_at DESC", userId);
export const gamesOf = (pc: Row) => parseJson<string[]>(pc.games, []);

/** On a game's page: one button for each PC that has it and said yes. */
export function pcButtons(ctx: Ctx, userId: string, shop: string, objectId: string): { html: string; script: string } {
  const phone = phoneOf(ctx, userId);
  const pcs = phone ? pcsOf(userId).filter((pc) => allows(pc, phone.id) && isDeviceOnline(pc.id) && gamesOf(pc).includes(`${shop}:${objectId}`)) : [];
  if (!pcs.length) return { html: "", script: "" };
  const locale = localeOf(ctx);
  const order = escape(JSON.stringify({ action: "launch", shop, objectId }));
  const buttons = pcs.map((pc) => `<button type="button" data-pc="${pc.id}" data-ask="${order}">${escape(WORDS[locale].launch.replace("{pc}", () => pc.name))}</button>`).join("");
  return { html: `<div class="acts">${buttons}</div><p id="said" class="said" role="status"></p>`, script: askScript(locale) };
}
