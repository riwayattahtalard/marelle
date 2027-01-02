// Marelle on a phone: a page of the server, for the home network. The
// library with a note and a status per game, the look back at a month or a
// year, and what is kept safe. Everything a game needs stays in the app.

import { existsSync, statSync } from "node:fs";
import { join } from "node:path";
import { signIn } from "../auth.ts";
import { BACKUPS, backupsIn } from "../backup.ts";
import { config } from "../config.ts";
import { db, type Row } from "../db.ts";
import { drawPng } from "../draw.ts";
import { usedBytes } from "../files.ts";
import { ApiError, HANDLED, rateLimit, route, type Ctx } from "../http.ts";
import { findRow, gameAssets, resolveRows, userGames } from "../library.ts";
import { noteOf, writeNote } from "../notes.ts";
import { escape, localeOf, page, redirect } from "../page.ts";
import { findUser } from "../people.ts";
import { portOf, readyFor } from "../ports.ts";
import { currentSession } from "../realtime.ts";
import { readForm } from "../upload.ts";
import { nowIso } from "../util.ts";
import { forgetPhone } from "../phone-device.ts";
import { isAdmin } from "../support.ts";
import { webSession } from "../web-session.ts";
import { bilan } from "./bilan.ts";
import { unreadTotal } from "./friends.ts";
import { PC_STYLE, pcButtons } from "./phone-remote.ts";

const TEXTS = {
  fr: {
    library: "Bibliothèque", gamesTab: "Jeux", tonight: "Ce soir", recomps: "Recomps", friends: "Amis", allAchievements: "Voir les succès", pc: "Mon PC", wishes: "Envies", bilan: "Bilan", saves: "Copies", captures: "Captures", goals: "Objectifs", otherGame: "Un jeu que vous n'avez pas", getIt: "Télécharger sur le PC", goalOf: "sur", goalFinished: "jeux terminés", goalHours: "heures de jeu", goalDays: "jours joués", signIn: "Se connecter", signOut: "Se déconnecter", login: "Pseudo ou e-mail", password: "Mot de passe",
    wrong: "Pseudo ou mot de passe incorrect.", tooMany: "Trop d'essais. Réessayez dans quelques minutes.", find: "Chercher un jeu", none: "Aucun jeu ici.",
    all: "Tout", todo: "À faire", playing: "En cours", finished: "Terminé", abandoned: "Abandonné", noStatus: "Sans statut", status: "Statut", note: "Note", noteHint: "Où j'en suis, un code, une idée…",
    save: "Enregistrer", played: "Temps de jeu", last: "Dernière partie", never: "Jamais lancé", achievements: "Succès", savedNote: "Enregistré.", now: "En ce moment",
    hours: "de jeu", days: "jours joués", games: "jeux lancés", streak: "jours de suite", year: "Année", month: "Mois", before: "Avant", after: "Après", top: "Vos jeux", nothing: "Rien sur cette période.",
    copies: "Copies du serveur", copiesText: "Une copie par jour, les sept dernières sont gardées.", noCopies: "Aucune copie pour l'instant.", cloud: "Sauvegardes des jeux", noCloud: "Aucune sauvegarde pour l'instant.", used: "utilisés sur le serveur", files: "fichiers", file: "fichier", olderSaves: "Versions d'avant", back: "Bibliothèque", choose: "Choisir",
  },
  en: {
    library: "Library", gamesTab: "Games", tonight: "Tonight", recomps: "Ports", friends: "Friends", allAchievements: "See the achievements", pc: "My PC", wishes: "Wishlist", bilan: "Look back", saves: "Copies", captures: "Captures", goals: "Goals", otherGame: "A game you don't have", getIt: "Download on the PC", goalOf: "of", goalFinished: "games finished", goalHours: "hours played", goalDays: "days with a game", signIn: "Sign in", signOut: "Sign out", login: "Username or email", password: "Password",
    wrong: "Wrong username or password.", tooMany: "Too many tries. Try again in a few minutes.", find: "Find a game", none: "No game here.",
    all: "All", todo: "To play", playing: "Playing", finished: "Finished", abandoned: "Given up", noStatus: "No status", status: "Status", note: "Note", noteHint: "Where I stopped, a code, an idea…",
    save: "Save", played: "Time played", last: "Last played", never: "Never launched", achievements: "Achievements", savedNote: "Saved.", now: "Right now",
    hours: "played", days: "days with a game", games: "games", streak: "days in a row", year: "Year", month: "Month", before: "Before", after: "After", top: "Your games", nothing: "Nothing in this period.",
    copies: "Copies of the server", copiesText: "One copy a day, the last seven are kept.", noCopies: "No copy yet.", cloud: "Saves of the games", noCloud: "No save yet.", used: "used on the server", files: "files", file: "file", olderSaves: "Earlier versions", back: "Library", choose: "Choose",
  },
};
export type Texts = (typeof TEXTS)["fr"];
const STATUSES = ["todo", "playing", "finished", "abandoned"] as const;

const STYLE = `
body{display:block;padding:0 0 40px}main{max-width:720px;margin:0 auto;background:none;border-radius:0;padding:20px 16px}
h2{font:700 19px/1.3 Gabarito,"Segoe UI",system-ui,sans-serif;margin:28px 0 12px}
nav{display:flex;gap:8px;margin:0 0 18px;overflow-x:auto;scrollbar-width:none}nav a{flex:none;padding:9px 14px;border-radius:11px;background:#281a2e;color:#f6effa;text-decoration:none;font-size:15px;font-weight:500}
nav a[aria-current]{background:#e8f15b;color:#1b1120;font-weight:600}nav.small a{padding:7px 12px;font-size:14px}nav.small a[aria-current]{background:#f6effa}
nav.tabs{display:grid;grid-template-columns:repeat(4,1fr);gap:6px;overflow:visible}nav.tabs a{padding:10px 2px;text-align:center;font-size:14px;white-space:nowrap}nav.tabs.nine{grid-template-columns:repeat(3,1fr)}nav.tabs.ten{grid-template-columns:repeat(5,1fr)}nav.tabs.ten a{font-size:13px}nav.turn{align-items:center;justify-content:center;margin-top:20px}
.pick{display:flex;gap:14px;align-items:flex-start}.pick .game{flex:none;width:72px}.pick .game .art{font-size:12px;padding:8px}.pick>div{min-width:0;flex:1}.pick>div>a{color:inherit;text-decoration:none}.pick .meta,.ach .meta{display:block;margin-top:3px}.button.soft{background:#38253f;color:#f6effa}
.person{color:inherit;text-decoration:none}.last{white-space:nowrap;overflow:hidden;text-overflow:ellipsis}.new{background:#e8f15b;color:#1b1120;border-radius:7px;padding:1px 7px;font-size:13px}.bubble{width:fit-content;max-width:85%;background:#281a2e;border-radius:14px;padding:10px 13px;margin:0 0 8px;overflow-wrap:anywhere}.bubble.mine{margin-left:auto;background:#4a3553}.bubble p{margin:0;color:#f6effa;font-size:16px;white-space:pre-wrap}.bubble img{display:block;max-width:100%;height:auto;border-radius:11px;margin-bottom:6px}.quote{display:block;border-left:3px solid #e8f15b;padding-left:8px;margin-bottom:6px}textarea.short{min-height:84px}
.ach{display:flex;gap:14px;align-items:flex-start}.ach img,.ach i{flex:none;width:48px;height:48px;border-radius:11px;background:#38253f}.ach>div{min-width:0;overflow-wrap:anywhere}
.grid{display:grid;grid-template-columns:repeat(auto-fill,minmax(100px,1fr));gap:16px 12px}
.game{color:inherit;text-decoration:none;min-width:0}.game img,.game .art{display:block;width:100%;aspect-ratio:3/4;object-fit:cover;border-radius:12px;background:#281a2e}.game .art{box-sizing:border-box;padding:12px 10px;font:700 16px/1.2 Gabarito,"Segoe UI",system-ui,sans-serif;color:#cdbdd5;overflow:hidden;overflow-wrap:anywhere}
.game b{display:block;margin-top:7px;font-size:14px;font-weight:600;white-space:nowrap;overflow:hidden;text-overflow:ellipsis}.game small,.meta{color:#cdbdd5;font-size:13px}
.shots{display:grid;grid-template-columns:repeat(auto-fill,minmax(150px,1fr));gap:16px 12px}.shot{position:relative;color:inherit;text-decoration:none;min-width:0}.shot img{display:block;width:100%;aspect-ratio:16/9;object-fit:cover;border-radius:12px;background:#281a2e}.shot b{display:block;margin-top:7px;font-size:14px;font-weight:600;white-space:nowrap;overflow:hidden;text-overflow:ellipsis}.shot small{color:#cdbdd5;font-size:13px}.shot.film::before{content:"";position:absolute;top:10px;left:10px;width:26px;height:26px;border-radius:9px;background:#e8f15b}.shot.film::after{content:"";position:absolute;top:17px;left:20px;border:6px solid transparent;border-left:9px solid #1b1120;border-right:0}.whole{display:block;width:100%;height:auto;border-radius:14px;background:#281a2e}
.panel{background:#281a2e;border-radius:14px;padding:14px 16px;margin:0 0 10px}.row{display:flex;gap:12px;justify-content:space-between;align-items:baseline;min-width:0}.row>:first-child{min-width:0;overflow:hidden;text-overflow:ellipsis;white-space:nowrap}
.tiles{display:grid;grid-template-columns:repeat(2,1fr);gap:10px}.tiles .panel{margin:0}.tiles strong{display:block;font:700 24px/1.2 Gabarito,"Segoe UI",system-ui,sans-serif}
.bars{display:block;width:100%;height:150px}.bars rect{fill:#e8f15b}.bars rect.none{fill:#4a3553}
.head{display:flex;gap:16px;align-items:end}.head img{width:112px;aspect-ratio:3/4;object-fit:cover;border-radius:12px 12px 12px 12px}.head h1{margin:0}
textarea,select{display:block;width:100%;margin-top:6px;padding:11px 12px;border:1px solid #58425f;border-radius:11px;background:#1b1120;color:#f6effa;font:inherit}textarea{min-height:180px;resize:vertical}
.grid+.panel{margin-top:24px}.tick{display:flex;gap:12px;align-items:center;margin:0;padding:9px 0;font-size:16px;color:#f6effa}.tick input{flex:none;width:22px;height:22px;margin:0;accent-color:#e8f15b}form.out{margin-top:28px}form.out button{background:#38253f;color:#f6effa}.done{color:#e8f15b}[hidden]{display:none}${PC_STYLE}`;
/** The search filters what is on the page: a library is a few hundred games. */
const SEARCH = `const box=document.getElementById("find"),plain=t=>t.normalize("NFKD").replace(/[\\u0300-\\u036f]/g,"").toLowerCase();
box.addEventListener("input",()=>{const q=plain(box.value.trim());for(const a of document.querySelectorAll(".game"))a.hidden=!plain(a.title).includes(q)})`;
const HEAD = `<link rel="manifest" href="/phone/app.webmanifest"><link rel="apple-touch-icon" href="/phone/icon.png"><meta name="theme-color" content="#1b1120">`;

export const { user, acting, start, stop } = webSession("phone", "/phone");

type Tab = "library" | "pc" | "tonight" | "recomps" | "friends" | "wishes" | "bilan" | "captures" | "saves";
/** The owner's own page, beside ours: its name and its address. */
export function moreLink(setting: string, base: string): { name: string; to: string } | null {
  const [name, at] = setting.split("|").map((part) => part.trim());
  if (!name || !at) return null;
  const to = /^:\d{1,5}(\/|$)/.test(at) ? `${new URL(base).protocol}//${new URL(base).hostname}${at}` : at;
  return URL.canParse(to) && /^https?:$/.test(new URL(to).protocol) ? { name, to } : null;
}
export function show(ctx: Ctx, tab: Tab, title: string, body: string, script = "") {
  const locale = localeOf(ctx);
  const texts = TEXTS[locale];
  const me = user(ctx);
  const unread = me ? unreadTotal(me) : 0;
  const link = (to: string, name: Tab, words = texts[name]) => `<a href="${to}"${tab === name ? ' aria-current="page"' : ""}>${words}</a>`;
  // All in sight: a row that scrolls sideways hid half of them
  const more = moreLink(config.phoneLink, ctx.base);
  const nav = `<nav class="tabs ${more && me ? "ten" : "nine"}">${link("/phone", "library", texts.gamesTab)}${link("/phone/pc", "pc")}${link("/phone/tonight", "tonight")}${link("/phone/recomps", "recomps")}${link("/phone/friends", "friends", unread ? `${texts.friends} (${Math.min(unread, 99)})` : texts.friends)}${link("/phone/wishes", "wishes")}${link("/phone/bilan", "bilan")}${link("/phone/captures", "captures")}${link("/phone/saves", "saves")}${more && me ? `<a href="${escape(more.to)}">${escape(more.name)}</a>` : ""}</nav>`;
  return page(ctx, locale, title, `${nav}${body}`, { style: STYLE, head: HEAD, pictures: true, script });
}
/** The page of whoever is signed in, else the sign-in page. */
export const mine = (path: string, draw: (ctx: Ctx, userId: string, texts: Texts) => unknown) =>
  route("GET", path, (ctx) => {
    const userId = user(ctx);
    return userId ? draw(ctx, userId, TEXTS[localeOf(ctx)]) : signInPage(ctx);
  });

function signInPage(ctx: Ctx, error?: "wrong" | "tooMany", status = 200) {
  const locale = localeOf(ctx);
  const texts = TEXTS[locale];
  return page(ctx, locale, "Marelle", `${error ? `<p class="error" role="alert">${escape(texts[error])}</p>` : ""}<form method="post" action="/phone/sign-in?lng=${locale}"><label>${texts.login}<input name="login" autocomplete="username" autocapitalize="none" required></label><label>${texts.password}<input name="password" type="password" autocomplete="current-password" required></label><button>${texts.signIn}</button></form>`, { status, head: HEAD });
}
route("POST", "/phone/sign-in", async (ctx) => {
  const form = await readForm(ctx);
  const login = String(form.get("login") ?? "").trim();
  try {
    rateLimit(`signin:${ctx.ip}`, 10, 5 * 60_000);
    rateLimit(`signin-user:${login.toLowerCase().slice(0, 200)}`, 20, 15 * 60_000);
    start(ctx, await signIn(login, String(form.get("password") ?? "")));
  } catch (error) {
    if (!(error instanceof ApiError)) throw error;
    return signInPage(ctx, error.status === 429 ? "tooMany" : "wrong", error.status);
  }
  return redirect(ctx, "/phone");
});
route("POST", "/phone/sign-out", (ctx) => {
  acting(ctx);
  stop(ctx);
  forgetPhone(ctx);
  return redirect(ctx, "/phone");
});

/** For another page of this machine, which was sent the same cookie: who it is. */
route("GET", "/phone/who", (ctx) => {
  const userId = user(ctx);
  if (!userId) throw new ApiError(401, "phone/signed-out");
  return { id: userId, admin: isAdmin(userId) };
});

// ---- words

/** A port the catalog doesn't tell: its id is made of its name. */
export const named = (shop: string, objectId: string, title: string) =>
  title === objectId && objectId.startsWith("ext_")
    ? portOf(objectId)?.name ?? objectId.slice(4).split(/[-_]+/).filter(Boolean).map((word) => word[0]!.toUpperCase() + word.slice(1)).join(" ")
    : title;
export const time = (seconds: number) => {
  const minutes = Math.round(seconds / 60);
  return minutes < 60 ? `${minutes} min` : minutes < 600 ? `${Math.floor(minutes / 60)} h${minutes % 60 ? ` ${String(minutes % 60).padStart(2, "0")}` : ""}` : `${Math.round(minutes / 60)} h`;
};
export const day = (locale: string, at: string | number) => new Date(at).toLocaleDateString(locale, { dateStyle: "medium" });
export const moment = (locale: string, at: string | number) => new Date(at).toLocaleString(locale, { dateStyle: "medium", timeStyle: "short" });
export const size = (locale: string, bytes: number) => {
  const [value, unit] = bytes >= 1024 ** 3 ? [bytes / 1024 ** 3, "G"] : bytes >= 1024 ** 2 ? [bytes / 1024 ** 2, "M"] : [Math.ceil(bytes / 1024), "K"];
  return `${value.toLocaleString(locale, { maximumFractionDigits: 1 })} ${unit}${locale === "fr" ? "o" : "B"}`;
};
/** Without a picture, the tile shows the name. */
export const cover = (url: string | null, title = "") => (url && URL.canParse(url) ? `<img src="${escape(url)}" alt="" loading="lazy">` : `<span class="art" aria-hidden="true">${escape(title)}</span>`);
export const pageOf = (shop: string, objectId: string) => `/phone/game/${encodeURIComponent(shop)}/${encodeURIComponent(objectId)}`;

// ---- the library

mine("/phone", async (ctx, userId, texts) => {
  const wanted = STATUSES.find((status) => status === ctx.query.get("status"));
  const rows = db.all("SELECT * FROM library WHERE user_id = ? AND concealed = 0 ORDER BY MAX(COALESCE(last_played, ''), COALESCE(import_last, '')) DESC, title", userId);
  await readyFor(rows.map((row) => row.object_id));
  const games = userGames(ctx.base, userId, await resolveRows(rows)).filter((game) => !wanted || game.playStatus === wanted);
  const now = currentSession(userId);
  const live = now ? `<a class="game" href="/phone/now"><p class="panel row"><span>${texts.now} : <b>${escape(titleOf(userId, now.shop, now.objectId))}</b></span><span>${time(now.seconds)}</span></p></a>` : "";
  const filters = `<nav class="small">${[undefined, ...STATUSES].map((status) => `<a href="/phone${status ? `?status=${status}` : ""}"${status === wanted ? ' aria-current="true"' : ""}>${texts[status ?? "all"]}</a>`).join("")}</nav>`;
  const grid = games.map((game) => {
    const name = named(game.shop, game.objectId, game.title);
    const title = escape(name);
    return `<a class="game" title="${title}" href="${pageOf(game.shop, game.objectId)}">${cover(game.customLibraryImageUrl ?? game.coverImageUrl ?? portOf(game.objectId)?.cover ?? null, name)}<b>${title}</b><small>${game.playTimeInSeconds ? time(game.playTimeInSeconds) : texts.never}</small></a>`;
  }).join("");
  const list = games.length ? `<label>${texts.find}<input id="find" type="search"></label>${filters}<div class="grid">${grid}</div>` : `${filters}<p>${texts.none}</p>`;
  const tell = `<p class="panel row"><span>Notifications</span><a href="/phone/notifications">${texts.choose}</a></p>`;
  const out = `${tell}<form class="out" method="post" action="/phone/sign-out"><button>${texts.signOut} (${escape(findUser(userId)!.display_name)})</button></form>`;
  return show(ctx, "library", texts.library, `${live}<p class="panel row"><span>${texts.otherGame}</span><a href="/phone/find">${texts.getIt}</a></p>${list}${out}`, games.length ? SEARCH : "");
});
export function titleOf(userId: string, shop: string, objectId: string) {
  return named(shop, objectId, gameAssets(shop, objectId, findRow(userId, shop, objectId)?.title ?? null).title);
}

mine("/phone/game/:shop/:objectId", async (ctx, userId, texts) => {
  const { shop, objectId } = ctx.params as { shop: string; objectId: string };
  const row = findRow(userId, shop, objectId);
  if (!row) return redirect(ctx, "/phone");
  const locale = localeOf(ctx);
  await readyFor([objectId]);
  const [game] = userGames(ctx.base, userId, await resolveRows([row]));
  const title = named(shop, objectId, game!.title);
  const fact = (name: string, value: string) => `<p class="panel row"><span>${name}</span><b>${escape(value)}</b></p>`;
  const picked = (status: string) => (status === (game!.playStatus ?? "none") ? " selected" : "");
  const pcs = pcButtons(ctx, userId, shop, objectId);
  const picture = game!.customLibraryImageUrl ?? game!.coverImageUrl ?? portOf(objectId)?.cover;
  const body = `<div class="head">${picture ? cover(picture) : ""}</div>
${ctx.query.has("saved") ? `<p class="done" role="status">${texts.savedNote}</p>` : ""}${pcs.html}
<form method="post" action="${pageOf(shop, objectId)}"><label>${texts.status}<select name="status">${["none", ...STATUSES].map((status) => `<option value="${status}"${picked(status)}>${status === "none" ? texts.noStatus : texts[status as "todo"]}</option>`).join("")}</select></label><label>${texts.note}<textarea name="text" placeholder="${escape(texts.noteHint)}">${escape(noteOf(userId, shop, objectId).text)}</textarea></label><button>${texts.save}</button></form>
<h2>${texts.played}</h2>${fact(texts.played, game!.playTimeInSeconds ? time(game!.playTimeInSeconds) : texts.never)}${game!.lastTimePlayed ? fact(texts.last, day(locale, game!.lastTimePlayed)) : ""}${game!.achievementCount ? fact(texts.achievements, `${game!.unlockedAchievementCount} / ${game!.achievementCount}`) + `<p><a href="${pageOf(shop, objectId)}/achievements">${texts.allAchievements}</a></p>` : ""}`;
  return show(ctx, "library", title, body, pcs.script);
});
route("POST", "/phone/game/:shop/:objectId", async (ctx) => {
  const userId = acting(ctx);
  const { shop, objectId } = ctx.params as { shop: string; objectId: string };
  const row = findRow(userId, shop, objectId);
  if (!row) throw new ApiError(404, "game/not-found");
  const form = await readForm(ctx);
  const status = String(form.get("status") ?? "none");
  if (![...STATUSES, "none"].includes(status)) throw new ApiError(400, "game/bad-status");
  if (status !== (row.play_status ?? "none")) db.run("UPDATE library SET play_status = ?, play_status_at = ? WHERE id = ?", status, nowIso(), row.id);
  const text = String(form.get("text") ?? "").replace(/\r\n/g, "\n");
  if (text.trim() !== noteOf(userId, shop, objectId).text) writeNote(userId, shop, objectId, text);
  return redirect(ctx, `${pageOf(shop, objectId)}?saved=1`);
});

// ---- the look back

mine("/phone/bilan", async (ctx, userId, texts) => {
  const locale = localeOf(ctx);
  const [thisYear, thisMonth] = nowIso().split("-").map(Number) as [number, number];
  const year = Math.min(thisYear, Math.max(2000, Math.trunc(Number(ctx.query.get("year"))) || thisYear));
  const asked = Math.trunc(Number(ctx.query.get("month"))) || 0;
  const month = asked >= 1 && asked <= (year === thisYear ? thisMonth : 12) ? asked : 0;
  const data = await bilan(userId, year, month);
  const at = (y: number, m: number) => `/phone/bilan?year=${y}${m ? `&month=${m}` : ""}`;
  const [previous, next]: [number, number][] = month
    ? [month === 1 ? [year - 1, 12] : [year, month - 1], month === 12 ? [year + 1, 1] : [year, month + 1]]
    : [[year - 1, 0], [year + 1, 0]];
  const later = next![0] < thisYear || (next![0] === thisYear && next![1] <= thisMonth);
  const link = (to: string, name: string, current = false) => `<a href="${to}"${current ? ' aria-current="true"' : ""}>${name}</a>`;
  const nav = `<nav class="small">${link(at(year, 0), texts.year, !month)}${link(at(year, month || (year === thisYear ? thisMonth : 12)), texts.month, month > 0)}${link(at(...previous!), texts.before)}${later ? link(at(...next!), texts.after) : ""}</nav>`;
  const name = month ? new Date(Date.UTC(year, month - 1, 15)).toLocaleDateString(locale, { month: "long", year: "numeric", timeZone: "UTC" }) : String(year);
  const tile = (value: string | number, words: string) => `<div class="panel"><strong>${value}</strong><span class="meta">${words}</span></div>`;
  const most = Math.max(1, ...data.bars);
  const step = 300 / data.bars.length;
  const bars = data.bars.map((seconds: number, index: number) => {
    const height = seconds ? Math.max(3, (seconds / most) * 140) : 2;
    return `<rect${seconds ? "" : ' class="none"'} x="${(index * step + step * 0.14).toFixed(1)}" y="${(148 - height).toFixed(1)}" width="${(step * 0.72).toFixed(1)}" height="${height.toFixed(1)}" rx="2"><title>${index + 1} : ${time(seconds)}</title></rect>`;
  }).join("");
  const names = { finished: texts.goalFinished, hours: texts.goalHours, days: texts.goalDays };
  const goals = data.goals.length ? `<h2>${texts.goals}</h2>${data.goals.map((goal) => `<div class="panel"><div class="row"><span>${names[goal.kind]}</span><b>${goal.done} ${texts.goalOf} ${goal.target}</b></div><progress max="${goal.target}" value="${Math.min(goal.done, goal.target)}"></progress></div>`).join("")}` : "";
  const body = data.seconds
    ? `<div class="tiles">${tile(time(data.seconds), texts.hours)}${tile(data.days, texts.days)}${tile(data.games, texts.games)}${tile(data.streak, texts.streak)}</div><h2>${texts.played}</h2><div class="panel"><svg class="bars" viewBox="0 0 300 150" preserveAspectRatio="none" aria-hidden="true">${bars}</svg></div><h2>${texts.top}</h2>${data.top.map((game) => `<p class="panel row"><span>${escape(named(game.shop, game.objectId, game.title))}</span><b>${time(game.seconds)}</b></p>`).join("")}`
    : `<p>${texts.nothing}</p>`;
  return show(ctx, "bilan", `${texts.bilan} · ${name}`, `${nav}${goals}${body}`);
});

// ---- what is kept safe

/** The game of a cloud save. */
export function saveName(userId: string, row: Row) {
  const [kind, ...rest] = String(row.game_key).split(":");
  return kind === "recompilation" ? named("launchbox", `ext_${rest.join(":")}`, `ext_${rest.join(":")}`) : titleOf(userId, kind!, rest.join(":"));
}
mine("/phone/saves", async (ctx, userId, texts) => {
  const locale = localeOf(ctx);
  const copies = existsSync(BACKUPS) ? backupsIn(BACKUPS).reverse() : [];
  const saves = db.all("SELECT * FROM snapshots WHERE user_id = ? ORDER BY updated_at DESC", userId);
  const line = (name: string, meta: string, value: string) => `<div class="panel"><div class="row"><b>${escape(name)}</b><span>${value}</span></div><span class="meta">${meta}</span></div>`;
  const body = `<h2>${texts.copies}</h2><p>${texts.copiesText}</p>${copies.map((file) => line(day(locale, `${file.slice(5, 15)}T12:00:00Z`), "", size(locale, statSync(join(BACKUPS, file)).size))).join("") || `<p>${texts.noCopies}</p>`}
<h2>${texts.cloud}</h2><p>${size(locale, await usedBytes(userId))} ${texts.used} (${size(locale, config.quotaBytes)})</p>${saves.map((row) => line(saveName(userId, row), `${moment(locale, row.updated_at)} · ${row.file_count} ${row.file_count === 1 ? texts.file : texts.files} · <a href="/phone/saves/${row.id}">${texts.olderSaves}</a>`, size(locale, row.total_size))).join("") || `<p>${texts.noCloud}</p>`}`;
  return show(ctx, "saves", texts.saves, body);
});

// ---- on the phone's home screen

route("GET", "/phone/app.webmanifest", (ctx) => {
  ctx.res.writeHead(200, { "Content-Type": "application/manifest+json" }).end(JSON.stringify({
    name: "Marelle", short_name: "Marelle", start_url: "/phone", scope: "/phone", display: "standalone", background_color: "#1b1120", theme_color: "#1b1120",
    icons: [{ src: "/phone/icon.png", sizes: "192x192", type: "image/png", purpose: "any" }],
  }));
  return HANDLED;
});
/** The hopscotch of the logo, on plum. */
const cell = (x: number, y: number) => `M${x} ${y}h30v23h-30z`;
let icon: Buffer | undefined;
route("GET", "/phone/icon.png", (ctx) => {
  icon ??= drawPng([
    { path: "M0 0H192V192H0Z", color: "#1b1120" },
    { path: "M72 66a24 24 0 0 1 48 0v5h-48z", color: "#e8f15b" },
    ...[cell(81, 76), cell(64, 104), cell(98, 104), cell(81, 132)].map((path) => ({ path, color: "#f6effa" })),
  ], 192, 192);
  ctx.res.writeHead(200, { "Content-Type": "image/png", "Cache-Control": "public, max-age=604800" }).end(icon);
  return HANDLED;
});
