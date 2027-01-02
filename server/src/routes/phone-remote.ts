// What the phone pages share to ask a PC: the buttons, their words and the
// script behind them. The rules are those of `devices.ts`.

import { db, type Row } from "../db.ts";
import { allows, stateFor } from "../devices.ts";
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
    pause: "Pause", resume: "Reprendre", hold: "Mettre en pause", unhold: "Reprendre", held: "en pause", screenshot: "Faire une capture", clip: "Garder les dernières secondes", follow: "Suivre la partie", first: "Passer devant", update: "Mettre à jour", updateAll: "Tout mettre à jour", there: "À faire sur le PC",
    asking: "Demandé…", done: "C'est fait.", started: "C'est lancé. L'avancement s'affiche plus bas.", failed: "Le PC n'a pas pu le faire.", refused: "Le PC a refusé.", expired: "Le PC n'a pas répondu à temps.", lost: "Pas de réponse du serveur.",
    "not-allowed": "Le PC ne l'autorise plus.", "device/not-allowed": "Le PC ne l'autorise plus.", "device/away": "Le PC est éteint, ou Marelle y est fermée.", "not-installed": "Ce jeu n'est plus installé sur ce PC.", busy: "Un autre jeu tourne déjà.",
    "on-pc": "À faire sur le PC.", "not-seen": "Demandé, mais le jeu ne s'est pas montré.", "still-running": "Le jeu tourne encore.", "not-running": "Ce jeu ne tourne plus.", online: "Ce jeu a une protection contre la triche : il ne peut pas être mis en pause.", administrator: "Ce jeu tourne en administrateur : Marelle ne peut pas le mettre en pause.", "no-hold": "Ce jeu n'a pas pu être mis en pause.", "no-clips": "Les clips sont éteints sur ce PC, ou aucun jeu n'est filmé.", "no-capture": "La capture n'a pas pu être faite.", "no-download": "Ce téléchargement n'existe plus.", "already": "Il tourne déjà.",
    installing: "L'installation a commencé. Suivez-la dans « Mon PC ».", installed: "Déjà installé, ou en cours d'installation.", "not-in-catalog": "Le catalogue de ce PC ne le connaît pas encore. Réessayez plus tard.", "not-for-pc": "Il ne tourne pas sur ce PC.", pcAway: "{pc} est éteint, ou Marelle y est fermée.",
    toAllow: "Pour piloter votre PC d'ici, commencez par « Mon PC ».", pcOff: "{pc} est éteint, ou Marelle y est fermée : impossible de le lancer d'ici.", notThere: "Pas installé sur {pc} : impossible de le lancer d'ici.",
    battery: "Batterie", plugged: "branché", free: "{disk} {size} libres", suspend: "Mettre en veille", suspendSure: "Mettre en veille ?", powerOff: "Éteindre", powerOffSure: "Éteindre le PC ?", wake: "Allumer",
    waking: "Demandé. Le PC peut mettre une minute à se montrer…", asleep: "Le PC ne s'est pas montré. Est-il branché au réseau par câble, et Marelle s'ouvre-t-elle avec Windows ?", "playing": "Fermez d'abord le jeu : ce qui n'est pas enregistré serait perdu.",
    "no-power": "Le PC ne l'autorise pas.", "device/no-power": "Le PC ne l'autorise pas.", "device/on": "Il est déjà allumé.", "device/no-card": "Ce PC n'a pas dit comment l'allumer.",
    download: "Télécharger", downloadSure: "Télécharger {size} ?", sent: "Le téléchargement est lancé, ou en attente derrière un autre. Suivez-le dans « Mon PC ».", taken: "Le PC y travaille encore. Regardez dans « Mon PC ».", unknown: "Marelle n'est pas à jour sur ce PC.",
    "no-version": "Les sources de ce PC n'ont rien pour ce jeu.", "no-room": "Pas assez de place sur ce PC.", "no-folder": "Le PC ne peut pas écrire dans son dossier de téléchargement.", "no-name": "Le PC n'a pas trouvé le nom de ce jeu. Réessayez plus tard.", "no-start": "Le téléchargement n'a pas démarré. Essayez une autre version.", here: "Ce jeu est déjà installé sur ce PC.", downloading: "Ce jeu est déjà dans les téléchargements de ce PC.", "not-ready": "Le PC démarre encore. Réessayez dans un instant.", getIt: "Le télécharger",
    none: "Aucun PC pour l'instant. Ouvrez Marelle sur votre PC, à jour et connectée à ce serveur.",
    allow: "Sur ce PC, ouvrez Marelle : Réglages, Général, Téléphone. Allumez le pilotage, puis cochez « {phone} ». Revenez ensuite sur cette page.",
  },
  en: {
    launch: "Play on {pc}", close: "Close the game", closeSure: "Close? What isn't saved is lost", running: "Playing", nothing: "Nothing is running, and nothing waits.", listening: "Asking the PC what it is doing…",
    downloads: "Downloads", updates: "Updates ready", installs: "Being installed", games: "Ready on this PC", on: "On", off: "Off, or Marelle is closed",
    active: "Under way", extracting: "Extracting", queued: "Waiting", paused: "Paused", error: "Stopped by an error", left: "left:",
    pause: "Pause", resume: "Resume", hold: "Pause the game", unhold: "Resume", held: "paused", screenshot: "Take a screenshot", clip: "Keep the last seconds", follow: "Follow the game", first: "Move to the front", update: "Update", updateAll: "Update all", there: "To do on the PC",
    asking: "Asked…", done: "Done.", started: "Started. Its progress shows below.", failed: "The PC couldn't do it.", refused: "The PC refused.", expired: "The PC didn't answer in time.", lost: "No answer from the server.",
    "not-allowed": "The PC no longer allows it.", "device/not-allowed": "The PC no longer allows it.", "device/away": "The PC is off, or Marelle is closed there.", "not-installed": "This game is no longer installed on that PC.", busy: "Another game is running.",
    "on-pc": "To do on the PC.", "not-seen": "Asked, but the game didn't show up.", "still-running": "The game is still running.", "not-running": "This game is no longer running.", online: "This game is protected against cheating: it can't be paused.", administrator: "This game runs as administrator: Marelle can't pause it.", "no-hold": "This game couldn't be paused.", "no-clips": "Clips are off on that PC, or no game is being recorded.", "no-capture": "The screenshot couldn't be taken.", "no-download": "This download is gone.", "already": "It is running already.",
    installing: "The installation has started. Follow it in \"My PC\".", installed: "Installed already, or being installed.", "not-in-catalog": "That PC's catalog doesn't know it yet. Try again later.", "not-for-pc": "It doesn't run on that PC.", pcAway: "{pc} is off, or Marelle is closed there.",
    toAllow: "To control your PC from here, begin with \"My PC\".", pcOff: "{pc} is off, or Marelle is closed there: it can't be started from here.", notThere: "Not installed on {pc}: it can't be started from here.",
    battery: "Battery", plugged: "plugged in", free: "{disk} {size} free", suspend: "Sleep", suspendSure: "Put it to sleep?", powerOff: "Turn off", powerOffSure: "Turn the PC off?", wake: "Turn on",
    waking: "Asked. The PC can take a minute to show up…", asleep: "The PC didn't show up. Is it on the network by cable, and does Marelle start with Windows?", "playing": "Close the game first: what isn't saved would be lost.",
    "no-power": "The PC doesn't allow it.", "device/no-power": "The PC doesn't allow it.", "device/on": "It is on already.", "device/no-card": "This PC didn't say how to turn it on.",
    download: "Download", downloadSure: "Download {size}?", sent: "The download has started, or waits behind another. Follow it in \"My PC\".", taken: "The PC is still at it. Look in \"My PC\".", unknown: "Marelle isn't up to date on that PC.",
    "no-version": "That PC's sources have nothing for this game.", "no-room": "Not enough room on that PC.", "no-folder": "The PC can't write to its downloads folder.", "no-name": "The PC couldn't find this game's name. Try again later.", "no-start": "The download didn't start. Try another version.", here: "This game is already installed on that PC.", downloading: "This game is already among that PC's downloads.", "not-ready": "The PC is still starting. Try again in a moment.", getIt: "Download it",
    none: "No PC yet. Open Marelle on your PC, up to date and connected to this server.",
    allow: "On that PC, open Marelle: Settings, General, Phone. Turn the control on, then tick \"{phone}\". Then come back to this page.",
  },
};

export const PC_STYLE = `progress{display:block;width:100%;height:8px;margin-top:10px;border:0;border-radius:4px;overflow:hidden;background:#4a3553;appearance:none;-webkit-appearance:none}progress::-webkit-progress-bar{background:#4a3553}progress::-webkit-progress-value{background:#e8f15b}progress::-moz-progress-bar{background:#e8f15b}
.acts{display:flex;flex-wrap:wrap;gap:8px;margin-top:12px}.acts button{width:auto;margin:0;padding:11px 16px;font-size:15px}button.soft{background:#38253f;color:#f6effa}button.sure{background:#f0566a;color:#1b1120}button:disabled{opacity:.55}.said{min-height:1.5em;margin:10px 0 0}.said.stays{position:sticky;top:0;z-index:1;padding:8px 0;background:#1b1120}.versions{margin-top:12px}.versions button.sure{background:#f6effa}.wrap{display:block;overflow-wrap:anywhere}.block{display:block;margin-top:4px}.grid.free{grid-template-columns:repeat(auto-fill,minmax(150px,1fr))}.game.wide img,.game.wide .art{aspect-ratio:16/9}`;

/** Buttons are `data-pc` and `data-ask`; `data-sure` asks for a second touch. */
export const askScript = (locale: "fr" | "en") => `const W=${JSON.stringify(WORDS[locale]).replace(/</g, "\\u003c")};
const newId=()=>[...crypto.getRandomValues(new Uint8Array(16))].map(b=>b.toString(16).padStart(2,"0")).join("");
const wait=ms=>new Promise(done=>setTimeout(done,ms));
const json=async(path,body)=>{for(let left=3;;){try{const r=await fetch(path,body?{method:"POST",headers:{"Content-Type":"application/json"},body:JSON.stringify(body)}:{});const answer=await r.json();return r.ok?answer:{state:"refused",reason:answer.code}}catch{if(!--left)return{state:"lost"};await wait(1000)}}};
const said=document.getElementById("said");let busy=false;
async function ask(pc,order){if(busy)return;busy=true;said.textContent=W.asking;
const id=newId();let a=await json("/phone/pc/"+pc+"/ask",{...order,id});const end=Date.now()+75000;
while((a.state==="waiting"||a.state==="taken")&&Date.now()<end){await wait(1000);a=await json("/phone/order/"+id)}
said.textContent=a.state==="done"?order.action==="install"?W.installing:order.action==="download"?W.sent:order.action.startsWith("update")?W.started:W.done:a.reason==="running"?W.already:Object.hasOwn(W,a.reason??"")?W[a.reason]:W[a.state]??W.lost;busy=false;return a}
document.addEventListener("click",e=>{const b=e.target.closest("button[data-ask]");if(!b)return;
const calm=()=>{if(b.classList.contains("sure")){b.textContent=b.dataset.was;b.classList.remove("sure")}};
if(b.dataset.sure&&!b.classList.contains("sure")){b.dataset.was=b.textContent;b.textContent=b.dataset.sure;b.classList.add("sure");setTimeout(calm,5000);return}
calm();ask(b.dataset.pc,JSON.parse(b.dataset.ask))});`;

/** The button of a game's page starts it, and closes it while it runs. */
const PLAYING = `const plays=[...document.querySelectorAll("button[data-game]")].map(b=>({b,text:b.textContent,order:b.dataset.ask,on:false}));
function turn(p,on){if(p.on===on||p.b.classList.contains("sure"))return;p.on=on;p.b.classList.toggle("soft",on);p.b.textContent=on?p.b.dataset.close:p.text;
p.b.dataset.ask=on?JSON.stringify({...JSON.parse(p.order),action:"close"}):p.order;if(on)p.b.dataset.sure=W.closeSure;else delete p.b.dataset.sure}
async function look(){if(document.visibilityState!=="visible")return;for(const p of plays){const a=await json("/phone/pc/"+p.b.dataset.pc+"/state");
if(a.state&&typeof a.state==="object")turn(p,(a.state.running??[]).some(g=>g.key===p.b.dataset.game));else if(a.online===false)turn(p,false)}}
(async()=>{for(;;){await look();await wait(2000)}})();`;

/** Where a game that isn't on a PC is downloaded from; a port has its own page. */
export const findPage = (shop: string, objectId: string) => `/phone/find/${encodeURIComponent(shop)}/${encodeURIComponent(objectId)}`;

export const pcsOf = (userId: string) => db.all("SELECT * FROM devices WHERE user_id = ? AND kind = 'pc' ORDER BY seen_at DESC", userId);
export const gamesOf = (pc: Row) => parseJson<string[]>(pc.games, []);

/** Why a game's page has no button: silence looks like a missing feature. */
function whyNot(ctx: Ctx, phone: Row | undefined, pcs: Row[], key: string): string {
  if (!pcs.length) return "";
  const words = WORDS[localeOf(ctx)];
  const mine = phone ? pcs.filter((pc) => allows(pc, phone.id)) : [];
  if (!mine.length) return `<p class="meta"><a href="/phone/pc">${escape(words.toAllow)}</a></p>`;
  const holders = mine.filter((pc) => gamesOf(pc).includes(key));
  const at = key.indexOf(":");
  const [shop, objectId] = [key.slice(0, at), key.slice(at + 1)];
  const get = !holders.length && (shop === "steam" || shop === "launchbox") && !objectId.startsWith("ext_") ? `<p class="meta"><a href="${findPage(shop, objectId)}">${words.getIt}</a></p>` : "";
  const names = (holders.length ? holders : mine).map((pc) => pc.name).join(", ");
  return `<p class="meta">${escape((holders.length ? words.pcOff : words.notThere).replace("{pc}", () => names))}</p>${get}`;
}

/** On a game's page: one button for each PC that has it and said yes. */
export function pcButtons(ctx: Ctx, userId: string, shop: string, objectId: string): { html: string; script: string } {
  const phone = phoneOf(ctx, userId);
  const all = pcsOf(userId);
  const pcs = phone ? all.filter((pc) => allows(pc, phone.id) && isDeviceOnline(pc.id) && gamesOf(pc).includes(`${shop}:${objectId}`)) : [];
  if (!pcs.length) return { html: whyNot(ctx, phone, all, `${shop}:${objectId}`), script: "" };
  // Asked now, so that the PC has answered when the page looks
  for (const pc of pcs) stateFor(phone!, pc.id);
  const locale = localeOf(ctx);
  return { html: `${buttonsOn(pcs, locale, shop, objectId)}<p id="said" class="said" role="status"></p>`, script: `${askScript(locale)}\n${PLAYING}` };
}

/** The same without the live part, for a page of several games. */
export function launchButtons(ctx: Ctx, userId: string, shop: string, objectId: string): string {
  const phone = phoneOf(ctx, userId);
  const pcs = phone ? pcsOf(userId).filter((pc) => allows(pc, phone.id) && isDeviceOnline(pc.id) && gamesOf(pc).includes(`${shop}:${objectId}`)) : [];
  return pcs.length ? buttonsOn(pcs, localeOf(ctx), shop, objectId) : "";
}

function buttonsOn(pcs: Row[], locale: "fr" | "en", shop: string, objectId: string): string {
  const words = WORDS[locale];
  // With several PCs, the button to close says on which one
  const close = (name: string) => (pcs.length > 1 ? `${words.close} (${name})` : words.close);
  const order = escape(JSON.stringify({ action: "launch", shop, objectId }));
  const buttons = pcs.map((pc) => `<button type="button" data-pc="${pc.id}" data-game="${escape(`${shop}:${objectId}`)}" data-close="${escape(close(pc.name))}" data-ask="${order}">${escape(words.launch.replace("{pc}", () => pc.name))}</button>`).join("");
  return `<div class="acts">${buttons}</div>`;
}
