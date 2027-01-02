// Friends and their messages on the phone page. The rules are those of the
// app's own routes (`friends.ts`).

import { ApiError, route, type Ctx } from "../http.ts";
import { escape, localeOf, redirect } from "../page.ts";
import { findUser, friendIds } from "../people.ts";
import { portOf, readyFor } from "../ports.ts";
import { isOnline } from "../realtime.ts";
import { readForm } from "../upload.ts";
import { answerFriend, askFriend, chatsOf, markRead, messagesOf, partnerOf, requestsOf, sendMessage } from "./friends.ts";
import { acting, mine, named, show, user } from "./phone.ts";
import { friendCards } from "./profile.ts";

const TEXTS = {
  fr: {
    asked: "Demandes reçues", sent: "Demandes envoyées", accept: "Accepter", refuse: "Refuser", all: "Vos amis", none: "Pas encore d'ami sur ce serveur.", online: "En ligne", offline: "Hors ligne", plays: "Joue à", former: "Autres conversations",
    add: "Ajouter un ami", code: "Son code d'ami ou son pseudo", ask: "Envoyer la demande", mine: "Votre code d'ami", done: "Demande envoyée.",
    "user/not-found": "Personne n'a ce code sur ce serveur.", "friend-request/already-friends": "Vous êtes déjà amis.", "friend-request/already-sent": "La demande est déjà partie.", other: "La demande n'est pas partie. Réessayez plus tard.",
    write: "Votre message", send: "Envoyer", quick: ["J'arrive", "Dans 10 min", "Pas ce soir", "On joue ?"], older: "Messages précédents", empty: "Aucun message pour l'instant.", closed: "Vous ne pouvez plus écrire à cette personne.", failed: "Le message n'est pas parti. Réessayez.", slow: "Trop de messages d'un coup. Attendez un peu.", offlineServer: "Pas de réponse du serveur.", picture: "Image", you: "Vous", back: "Tous vos amis",
  },
  en: {
    asked: "Requests received", sent: "Requests sent", accept: "Accept", refuse: "Refuse", all: "Your friends", none: "No friend on this server yet.", online: "Online", offline: "Offline", plays: "Playing", former: "Other conversations",
    add: "Add a friend", code: "Their friend code or username", ask: "Send the request", mine: "Your friend code", done: "Request sent.",
    "user/not-found": "Nobody has this code on this server.", "friend-request/already-friends": "You are friends already.", "friend-request/already-sent": "The request is sent already.", other: "The request wasn't sent. Try again later.",
    write: "Your message", send: "Send", quick: ["On my way", "In 10 min", "Not tonight", "Shall we play?"], older: "Earlier messages", empty: "No message yet.", closed: "You can no longer write to this person.", failed: "The message wasn't sent. Try again.", slow: "Too many messages at once. Wait a little.", offlineServer: "No answer from the server.", picture: "Picture", you: "You", back: "All your friends",
  },
};
const chatPage = (id: string) => `/phone/friends/${encodeURIComponent(id)}`;

mine("/phone/friends", async (ctx, userId, texts) => {
  const words = TEXTS[localeOf(ctx)];
  const said = ctx.query.get("said") ?? "";
  const friends = friendIds(userId);
  const cards = friendCards(ctx, userId, friends).sort((a, b) => Number(b.isOnline) - Number(a.isOnline) || a.displayName.localeCompare(b.displayName));
  await readyFor(cards.flatMap((one) => (one.currentGame ? [one.currentGame.objectId] : [])));
  const chats = new Map(chatsOf(ctx, userId).conversations.map((chat) => [chat.friendId, chat]));
  const face = (url: string | null) => (url && URL.canParse(url) ? `<img src="${escape(url)}" alt="" loading="lazy">` : "<i></i>");
  const line = (id: string, name: string, picture: string | null, meta: string) => {
    const chat = chats.get(id);
    const last = chat?.lastMessage.body ? `<span class="meta last">${escape(chat.lastMessage.senderId === userId ? `${words.you} : ${chat.lastMessage.body}` : chat.lastMessage.body)}</span>` : "";
    return `<a class="panel ach person" href="${chatPage(id)}">${face(picture)}<div><b>${escape(name)}${chat?.unreadCount ? ` <span class="new">${chat.unreadCount}</span>` : ""}</b><span class="meta">${escape(meta)}</span>${last}</div></a>`;
  };
  const list = cards.map((one) => line(one.id, one.displayName, one.profileImageUrl,
    one.currentGame ? `${words.plays} ${named(one.currentGame.shop, one.currentGame.objectId, one.currentGame.title)}` : one.isOnline ? words.online : words.offline)).join("");
  const former = [...chats.values()].filter((chat) => !friends.includes(chat.friendId)).map((chat) => line(chat.friendId, chat.friend.displayName, chat.friend.profileImageUrl, "")).join("");
  const requests = requestsOf(ctx.base, userId);
  const received = requests.filter((one) => one.type === "RECEIVED").map((one) => `<div class="panel ach">${face(one.profileImageUrl)}<div><b>${escape(one.displayName)}</b><form method="post" action="${chatPage(one.id)}/request"><div class="acts"><button name="answer" value="ACCEPTED">${words.accept}</button><button name="answer" value="REFUSED" class="soft">${words.refuse}</button></div></form></div></div>`).join("");
  const sent = requests.filter((one) => one.type === "SENT").map((one) => `<div class="panel ach">${face(one.profileImageUrl)}<div><b>${escape(one.displayName)}</b></div></div>`).join("");
  const note = said === "done" ? `<p class="done" role="status">${words.done}</p>` : said ? `<p class="error" role="alert">${Object.hasOwn(words, said) && said.includes("/") ? words[said as "user/not-found"] : words.other}</p>` : "";
  const part = (title: string, html: string) => (html ? `<h2>${title}</h2>${html}` : "");
  const add = `<h2>${words.add}</h2><form method="post" action="/phone/friends/add"><label>${words.code}<input name="code" autocapitalize="none" autocomplete="off" required maxlength="60"></label><button>${words.ask}</button></form><p class="meta">${words.mine} : <b>${escape(userId)}</b></p>`;
  return show(ctx, "friends", texts.friends, `${note}${part(words.asked, received)}<h2>${words.all}</h2>${list || `<p>${words.none}</p>`}${part(words.former, former)}${part(words.sent, sent)}${add}`);
});
route("POST", "/phone/friends/add", async (ctx) => {
  const userId = acting(ctx);
  const code = String((await readForm(ctx)).get("code") ?? "").trim().slice(0, 60);
  let said = "done";
  try {
    askFriend(userId, code);
  } catch (error) {
    if (!(error instanceof ApiError)) throw error;
    said = error.code;
  }
  return redirect(ctx, `/phone/friends?said=${encodeURIComponent(said)}`);
});
route("POST", "/phone/friends/:friend/request", async (ctx) => {
  const userId = acting(ctx);
  const answer = (await readForm(ctx)).get("answer");
  try {
    answerFriend(userId, ctx.params.friend!, answer);
  } catch (error) {
    // Taken back meanwhile: the list says so
    if (!(error instanceof ApiError && error.status === 404)) throw error;
  }
  return redirect(ctx, "/phone/friends");
});

// ---- a conversation

/** Asks for what is new every three seconds while the page is in front. */
const CHAT = `const box=document.getElementById("chat"),form=document.getElementById("write"),said=document.getElementById("said"),older=document.getElementById("older");
let last=0,first=0,busy=false,nonce="",looking=false;
const newId=()=>[...crypto.getRandomValues(new Uint8Array(16))].map(b=>b.toString(16).padStart(2,"0")).join("");
const when=at=>{const d=new Date(at),today=new Date().toDateString()===d.toDateString();return d.toLocaleString(document.documentElement.lang,today?{timeStyle:"short"}:{dateStyle:"short",timeStyle:"short"})};
async function call(path,body){const r=await fetch(C.at+path,body?{method:"POST",headers:{"Content-Type":"application/json"},body:JSON.stringify(body)}:{});const a=await r.json();if(!r.ok)throw Object.assign(new Error(a.code),{status:r.status});return a}
function bubble(m){const p=document.createElement("div");p.className="bubble"+(m.senderId===C.me?" mine":"");
if(m.replyTo&&m.replyTo.body){const q=document.createElement("span");q.className="meta quote";q.textContent=m.replyTo.body;p.append(q)}
for(const f of m.attachments){const a=document.createElement("a");a.href=f.url;a.target="_blank";a.rel="noreferrer";if(f.spoiler)a.textContent=C.picture;else{const i=document.createElement("img");i.src=f.url;i.alt=C.picture;i.width=f.width;i.height=f.height;i.loading="lazy";a.append(i)}p.append(a)}
if(m.body){const t=document.createElement("p");t.textContent=m.body;p.append(t)}
const s=document.createElement("span");s.className="meta";s.textContent=[when(m.createdAt),...m.reactions.map(r=>r.emoji)].join("  ");p.append(s);return p}
const low=()=>innerHeight+scrollY>document.body.scrollHeight-160;
async function look(){if(looking||document.visibilityState!=="visible")return;looking=true;try{
const start=!last,a=await call("/messages"+(start?"":"?after="+last)),fresh=a.messages.filter(m=>m.seq>last),down=start||low();
if(start){box.replaceChildren();first=fresh[0]?.seq??0;older.hidden=!a.hasMore;if(!fresh.length){const p=document.createElement("p");p.textContent=C.empty;box.append(p)}}
else if(fresh.length&&!first){box.replaceChildren();first=fresh[0].seq}
box.append(...fresh.map(bubble));if(fresh.length){last=fresh.at(-1).seq;if(down)scrollTo(0,document.body.scrollHeight);if(a.unreadCount)await call("/read",{seq:last})}
if(said.textContent===C.offlineServer)said.textContent=""}catch{said.textContent=C.offlineServer}finally{looking=false}}
older.addEventListener("click",async()=>{older.disabled=true;try{const a=await call("/messages?before="+first),was=document.body.scrollHeight;box.prepend(...a.messages.map(bubble));if(a.messages.length)first=a.messages[0].seq;older.hidden=!a.hasMore;scrollBy(0,document.body.scrollHeight-was)}catch{said.textContent=C.offlineServer}older.disabled=false});
if(form){const text=form.elements.text;text.addEventListener("input",()=>{nonce=""});
let quick="";const send=async(body,typed)=>{if(!body||busy)return;busy=true;if(typed!==!quick)nonce="";quick=typed?"":body;nonce||=newId();
try{await call("/messages",{body,clientNonce:nonce});if(typed)text.value="";nonce="";said.textContent="";scrollTo(0,document.body.scrollHeight)}catch(error){said.textContent=error.status===429?C.slow:error.status===403?C.closed:C.failed}busy=false;await look()};
form.addEventListener("submit",e=>{e.preventDefault();send(text.value.trim(),true)});for(const b of document.querySelectorAll("[data-quick]"))b.addEventListener("click",()=>{nonce="";send(b.textContent,false)})}
(async()=>{for(;;){await look();await new Promise(d=>setTimeout(d,3000))}})();`;

mine("/phone/friends/:friend", (ctx, userId) => {
  const locale = localeOf(ctx);
  const words = TEXTS[locale];
  let partner: ReturnType<typeof partnerOf>;
  try {
    partner = partnerOf(userId, ctx.params.friend!);
  } catch (error) {
    if (error instanceof ApiError) return redirect(ctx, "/phone/friends");
    throw error;
  }
  const { friend } = partner;
  const { canSend } = messagesOf(ctx, partner);
  const known = { at: chatPage(friend.id), me: userId, picture: words.picture, empty: words.empty, closed: words.closed, failed: words.failed, slow: words.slow, offlineServer: words.offlineServer };
  const form = canSend ? `<div class="acts">${words.quick.map((one) => `<button type="button" class="soft" data-quick>${escape(one)}</button>`).join("")}</div><form id="write"><label>${words.write}<textarea name="text" class="short" maxlength="4000" required></textarea></label><button>${words.send}</button></form>` : `<p>${words.closed}</p>`;
  const body = `<p><a href="/phone/friends">${words.back}</a>${friendIds(userId).includes(friend.id) ? ` · ${isOnline(friend.id) ? words.online : words.offline}` : ""}</p><button type="button" id="older" class="soft" hidden>${words.older}</button><div id="chat" aria-live="polite"></div><p id="said" class="said error" role="status"></p>${form}`;
  return show(ctx, "friends", findUser(friend.id)!.display_name, body, `const C=${JSON.stringify(known).replace(/</g, "\\u003c")};\n${CHAT}`);
});

const reader = (ctx: Ctx) => {
  const userId = user(ctx);
  if (!userId) throw new ApiError(401, "phone/signed-out");
  return partnerOf(userId, ctx.params.friend!);
};
route("GET", "/phone/friends/:friend/messages", (ctx) => messagesOf(ctx, reader(ctx)));
route("POST", "/phone/friends/:friend/messages", async (ctx) => sendMessage(ctx, partnerOf(acting(ctx), ctx.params.friend!)));
route("POST", "/phone/friends/:friend/read", async (ctx) => markRead(ctx, partnerOf(acting(ctx), ctx.params.friend!)));
