// What the phone is told of, chosen on the phone page. A browser gives
// notifications over https only, and an iPhone only to a page that was added
// to its home screen: the page says which of the two is missing.

import { config } from "../config.ts";
import { phoneOf, bePhone } from "../phone-device.ts";
import { HANDLED, rateLimit, route } from "../http.ts";
import { escape, localeOf } from "../page.ts";
import { KINDS, publicKey, push, subscribe, subscriptionOf, unsubscribe } from "../push.ts";
import { acting, mine, moreLink, show } from "./phone.ts";

const TEXTS = {
  fr: {
    title: "Notifications", what: "Me prévenir quand",
    ready: "un jeu est prêt sur un de mes PC", prices: "le prix d'un jeu suivi baisse", achievements: "j'obtiens un succès", free: "un jeu devient gratuit", releases: "un jeu que j'attends sort", messages: "un ami m'écrit", voice: "un ami m'appelle en vocal", battery: "la batterie d'un PC est presque vide", saves: "une sauvegarde n'a pas pu être copiée", console: "ma console a gagné des trophées, chauffe ou est presque pleine", server: "le serveur s'est arrêté, ou a un souci",
    on: "Activer", save: "Enregistrer", off: "Désactiver", test: "Envoyer un essai", active: "Activées sur ce téléphone.", saved: "Enregistré.", sent: "Envoyé : il arrive dans quelques secondes.", unsent: "L'essai n'est pas parti. Désactivez puis activez les notifications.",
    failed: "Le téléphone n'a pas accepté. Vérifiez les notifications de Marelle dans ses réglages.", refused: "Les notifications de Marelle sont refusées dans les réglages du téléphone.",
    https: "Le téléphone n'accepte les notifications que par une adresse sécurisée (https). Sur le Raspberry Pi, lancez une fois : sudo bash /opt/marelle-server/deploy/https.sh, puis ouvrez ici l'adresse qu'il affiche.",
    home: "Sur iPhone, ajoutez d'abord Marelle à l'écran d'accueil : bouton Partager, « Sur l'écran d'accueil ». Ouvrez ensuite Marelle depuis cette icône et revenez ici.",
    unable: "Ce navigateur ne sait pas recevoir de notifications.", testTitle: "Marelle", testBody: "Les notifications marchent.",
    privacy: "Leur texte est chiffré : le service d'Apple ou de Google qui les porte ne peut pas le lire.",
  },
  en: {
    title: "Notifications", what: "Tell me when",
    ready: "a game is ready on one of my PCs", prices: "a game I follow gets cheaper", achievements: "I unlock an achievement", free: "a game is given away", releases: "a game I wait for is out", messages: "a friend writes to me", voice: "a friend calls me to talk", battery: "a PC's battery is nearly empty", saves: "a save couldn't be copied", console: "my console won trophies, is hot or is nearly full", server: "the server stopped, or has a problem",
    on: "Turn on", save: "Save", off: "Turn off", test: "Send a test", active: "On for this phone.", saved: "Saved.", sent: "Sent: it comes in a few seconds.", unsent: "The test didn't go. Turn notifications off, then on again.",
    failed: "The phone didn't accept. Check Marelle's notifications in its settings.", refused: "Marelle's notifications are refused in the phone's settings.",
    https: "The phone takes notifications only from a secure address (https). On the Raspberry Pi, run once: sudo bash /opt/marelle-server/deploy/https.sh, then open the address it shows here.",
    home: "On an iPhone, first add Marelle to the home screen: Share button, “Add to Home Screen”. Then open Marelle from that icon and come back here.",
    unable: "This browser can't receive notifications.", testTitle: "Marelle", testBody: "Notifications work.",
    privacy: "Their text is encrypted: Apple's or Google's service, which carries them, can't read it.",
  },
};

/** The page's code; `W` holds its words and the server's key. */
const SCRIPT = `
const $=id=>document.getElementById(id),say=(t,bad)=>{$("said").textContent=t;$("said").className="said"+(bad?" error":" done")};
const bytes=t=>Uint8Array.from(atob(t.replace(/-/g,"+").replace(/_/g,"/")),c=>c.charCodeAt(0));
const kinds=()=>[...document.querySelectorAll("[name=kind]:checked")].map(b=>b.value);
const ask=async(path,body)=>{const r=await fetch("/phone/notifications"+path,{method:"POST",headers:{"Content-Type":"application/json"},body:JSON.stringify(body||{})});if(!r.ok)throw Error(r.status);return r.json()};
const lacking=!isSecureContext?W.https:/iPhone|iPad/.test(navigator.userAgent)&&!navigator.standalone?W.home:!("serviceWorker"in navigator&&"PushManager"in window)?W.unable:"";
if(lacking){$("lacking").textContent=lacking;$("lacking").hidden=false}else{
$("form").hidden=false;
$("form").addEventListener("submit",async e=>{e.preventDefault();try{
if(await Notification.requestPermission()!=="granted")return say(W.refused,true);
await navigator.serviceWorker.register("/phone/worker.js",{scope:"/phone"});
const at=await navigator.serviceWorker.ready;let one=await at.pushManager.getSubscription();
const mine=one&&one.options.applicationServerKey;
if(mine&&btoa(String.fromCharCode(...new Uint8Array(mine)))!==btoa(String.fromCharCode(...bytes(W.key)))){await one.unsubscribe();one=null}
one=one||await at.pushManager.subscribe({userVisibleOnly:true,applicationServerKey:bytes(W.key)});
await ask("",{...one.toJSON(),kinds:kinds()});$("more").hidden=false;$("go").textContent=W.save;say(W.saved)}catch(e){say(W.failed,true)}});
$("test").addEventListener("click",async()=>{try{say((await ask("/test")).sent?W.sent:W.unsent)}catch(e){say(W.unsent,true)}});
$("off").addEventListener("click",async()=>{try{await ask("/off");const at=await navigator.serviceWorker.getRegistration("/phone");const one=at&&await at.pushManager.getSubscription();if(one)await one.unsubscribe();$("more").hidden=true;$("go").textContent=W.on;say("")}catch(e){say(W.failed,true)}});
}`;

mine("/phone/notifications", (ctx, userId) => {
  const words = TEXTS[localeOf(ctx)];
  const now = subscriptionOf(phoneOf(ctx, userId));
  const box = (kind: (typeof KINDS)[number]) => `<label class="tick"><input type="checkbox" name="kind" value="${kind}"${!now || now.includes(kind) ? " checked" : ""}>${escape(words[kind])}</label>`;
  const body = `<p id="lacking" class="panel" hidden></p><form id="form" hidden><h2>${escape(words.what)}</h2><div class="panel">${KINDS.filter((kind) => kind !== "console" || moreLink(config.phoneLink, ctx.base)).map(box).join("")}</div><button id="go">${now ? words.save : words.on}</button></form>
<div id="more"${now ? "" : " hidden"}><div class="acts"><button type="button" id="test" class="soft">${words.test}</button><button type="button" id="off" class="soft">${words.off}</button></div></div><p id="said" class="said" role="status"></p><p>${escape(words.privacy)}</p>`;
  const given = JSON.stringify({ ...words, key: publicKey() }).replace(/</g, "\\u003c");
  return show(ctx, "library", words.title, body, `const W=${given};${SCRIPT}`);
});
route("POST", "/phone/notifications", async (ctx) => {
  const userId = acting(ctx);
  rateLimit(`push:${userId}`, 30, 60 * 60_000);
  subscribe(bePhone(ctx, userId), localeOf(ctx), await ctx.json());
  return {};
});
route("POST", "/phone/notifications/off", (ctx) => {
  const phone = phoneOf(ctx, acting(ctx));
  if (phone) unsubscribe(phone);
  return {};
});
route("POST", "/phone/notifications/test", async (ctx) => {
  const userId = acting(ctx);
  rateLimit(`push-test:${userId}`, 5, 60_000);
  const phone = phoneOf(ctx, userId);
  if (!subscriptionOf(phone)) return { sent: false };
  const note = (words: (typeof TEXTS)["fr"]) => ({ title: words.testTitle, body: words.testBody, to: "/phone/notifications", tag: "test" });
  return { sent: (await push(userId, null, { fr: note(TEXTS.fr), en: note(TEXTS.en) }, phone!.token_hash)) > 0 };
});

/** What the phone runs when a notification comes, the page closed. */
const WORKER = `
self.addEventListener("install",()=>self.skipWaiting());
self.addEventListener("activate",e=>e.waitUntil(clients.claim()));
self.addEventListener("push",e=>{let n={};try{n=e.data.json()}catch{}e.waitUntil(registration.showNotification(n.title||"Marelle",{body:n.body||"",tag:n.tag,icon:"/phone/icon.png",data:{to:n.to}}))});
self.addEventListener("notificationclick",e=>{e.notification.close();const at=new URL(String((e.notification.data||{}).to||"/phone"),location.origin);const to=at.origin===location.origin&&(at.pathname+"/").startsWith("/phone/")?at.href:location.origin+"/phone";
e.waitUntil(clients.matchAll({type:"window",includeUncontrolled:true}).then(async all=>{const one=all.find(c=>new URL(c.url).pathname.startsWith("/phone"));if(one){try{await one.focus();return await one.navigate(to)}catch{}}return clients.openWindow(to)}))});`;
route("GET", "/phone/worker.js", (ctx) => {
  // It stands in for the whole page, which is one folder above
  ctx.res.writeHead(200, { "Content-Type": "text/javascript; charset=utf-8", "Cache-Control": "no-cache", "Service-Worker-Allowed": "/phone", "X-Content-Type-Options": "nosniff" }).end(WORKER);
  return HANDLED;
});
