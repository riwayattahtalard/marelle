// "What to play tonight?" and "To finish" on the phone page, among the games
// that are on the player's PC.

import { db } from "../db.ts";
import { resolveRows, userGames } from "../library.ts";
import { escape, localeOf } from "../page.ts";
import { portOf, readyFor } from "../ports.ts";
import { storiesOf } from "../stories.ts";
import { judge, type Reason } from "../tonight.ts";
import { cover, day, mine, named, pageOf, show, time } from "./phone.ts";
import { askScript, gamesOf, launchButtons, pcsOf } from "./phone-remote.ts";

const TEXTS = {
  fr: {
    how: "Combien de temps avez-vous ?", others: "D'autres idées", none: "Rien à proposer pour l'instant.", toFinish: "À finir", onPc: "Parmi les jeux installés sur votre PC.", all: "Parmi toute votre bibliothèque : votre PC n'a pas encore dit ce qui y est installé.",
    finish: "De quoi le finir : encore environ {left}", nearly: "Bientôt fini : encore environ {left}", oneSitting: "Se finit d'une traite", begin: "À commencer", going: "En cours", back: "À reprendre", again: "Histoire finie, pour le plaisir",
    last: "joué le {day}", left: "Encore environ {left}", about: "Environ {left}", over: "Histoire sûrement finie", todo: "À faire", playing: "En cours",
  },
  en: {
    how: "How much time do you have?", others: "Other ideas", none: "Nothing to offer for now.", toFinish: "To finish", onPc: "Among the games installed on your PC.", all: "Among your whole library: your PC hasn't said yet what is installed there.",
    finish: "Time to finish it: about {left} left", nearly: "Nearly over: about {left} left", oneSitting: "Done in one sitting", begin: "To begin", going: "Under way", back: "To pick up again", again: "Story over, for the fun of it",
    last: "played on {day}", left: "About {left} left", about: "About {left}", over: "Story surely over", todo: "To play", playing: "Playing",
  },
};
const TIMES = [0.5, 1, 2, 4];
const SHOWN = 3;
const DAY = 24 * 60 * 60 * 1000;

mine("/phone/tonight", async (ctx, userId, texts) => {
  const locale = localeOf(ctx);
  const words = TEXTS[locale];
  const hours = TIMES.find((one) => String(one) === ctx.query.get("hours")) ?? 1;
  const turn = Math.max(0, Math.trunc(Number(ctx.query.get("more"))) || 0);
  const there = new Set(pcsOf(userId).flatMap(gamesOf));
  const rows = db.all("SELECT * FROM library WHERE user_id = ? AND concealed = 0", userId).filter((row) => !there.size || there.has(`${row.shop}:${row.object_id}`) || row.play_status === "playing" || row.play_status === "todo");
  await readyFor(rows.map((row) => row.object_id));
  const stories = storiesOf(userId);
  // About: the half hour under ten hours, the hour above
  const about = (left: number) => time((left < 10 ? Math.max(0.5, Math.round(left * 2) / 2) : Math.round(left)) * 3600);
  const games = userGames(ctx.base, userId, await resolveRows(rows)).map((game) => {
    const key = `${game.shop}:${game.objectId}`;
    const played = game.playTimeInSeconds / 3600;
    return {
      ...game, name: named(game.shop, game.objectId, game.title), picture: game.customLibraryImageUrl ?? game.coverImageUrl ?? portOf(game.objectId)?.cover ?? null,
      here: !there.size || there.has(key), left: stories[key] === undefined ? null : Math.max(0, stories[key]! - played), played,
    };
  });
  const ideas = games.filter((game) => game.here).flatMap((game) => {
    const idle = game.lastTimePlayed ? (Date.now() - Date.parse(game.lastTimePlayed)) / DAY : null;
    const found = judge({ status: game.playStatus, played: game.played, left: game.left, idle, favorite: game.isFavorite }, hours);
    return found ? [{ game, ...found }] : [];
  }).sort((a, b) => b.score - a.score || a.game.name.localeCompare(b.game.name, locale));
  const from = turn * SHOWN < ideas.length ? turn * SHOWN : 0;
  const why = (reason: Reason, game: (typeof games)[number]) => {
    const text = words[reason].replace("{left}", about(game.left ?? 0));
    return (reason === "going" || reason === "back") && game.lastTimePlayed ? `${text}, ${words.last.replace("{day}", day(locale, game.lastTimePlayed))}` : text;
  };
  const card = (game: (typeof games)[number], line: string, buttons = "") =>
    `<div class="panel pick"><a href="${pageOf(game.shop, game.objectId)}" class="game" tabindex="-1" aria-hidden="true">${cover(game.picture, game.name)}</a><div><a href="${pageOf(game.shop, game.objectId)}"><b>${escape(game.name)}</b></a><span class="meta">${escape(line)}</span>${buttons}</div></div>`;
  const offered = ideas.slice(from, from + SHOWN).map(({ game, reason }) => card(game, why(reason, game), launchButtons(ctx, userId, game.shop, game.objectId))).join("");

  const unfinished = games.filter((game) => game.playStatus === "playing" || game.playStatus === "todo")
    .sort((a, b) => Number(a.playStatus === "todo") - Number(b.playStatus === "todo") || (a.left ?? Infinity) - (b.left ?? Infinity) || a.name.localeCompare(b.name, locale));
  const rest = (game: (typeof games)[number]) => {
    if (game.left === null) return words[game.playStatus as "todo"];
    if (game.playStatus === "todo") return words.about.replace("{left}", about(game.left));
    return game.left >= 0.5 ? words.left.replace("{left}", about(game.left)) : words.over;
  };
  const list = unfinished.slice(0, 30).map((game) => card(game, rest(game))).join("");

  const at = (time: number, more = 0) => `/phone/tonight?hours=${time}${more ? `&more=${more}` : ""}`;
  const nav = `<p>${words.how}</p><nav class="small">${TIMES.map((one) => `<a href="${at(one)}"${one === hours ? ' aria-current="true"' : ""}>${time(one * 3600)}</a>`).join("")}</nav>`;
  const next = ideas.length > SHOWN ? `<p><a class="button soft" href="${at(hours, from + SHOWN < ideas.length ? from / SHOWN + 1 : 0)}">${words.others}</a></p>` : "";
  const body = `${nav}<p id="said" class="said done" role="status"></p>${offered || `<p>${words.none}</p>`}${next}<p class="meta">${there.size ? words.onPc : words.all}</p>${list ? `<h2>${words.toFinish}</h2>${list}` : ""}`;
  return show(ctx, "tonight", texts.tonight, body, askScript(locale));
});
