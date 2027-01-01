// The captures and clips of all the PCs, on the phone page.

import { captureOf, capturesOf, forget } from "../captures.ts";
import { route } from "../http.ts";
import { escape, localeOf, redirect } from "../page.ts";
import { acting, day, mine, show } from "./phone.ts";

const TEXTS = {
  fr: { empty: "Rien pour l'instant. Dans Marelle sur le PC, ouvrez « Captures », puis « Réunir sur mon serveur ».", remove: "Retirer du serveur", sure: "Retirer ? Touchez encore", kept: "L'original reste sur le PC.", more: "Plus anciennes", back: "Toutes les captures" },
  en: { empty: "Nothing yet. In Marelle on the PC, open \"Captures\", then \"Gather on my server\".", remove: "Remove from the server", sure: "Remove? Press again", kept: "The original stays on the PC.", more: "Older", back: "All captures" },
};
const PAGE = 36;

mine("/phone/captures", (ctx, userId, texts) => {
  const locale = localeOf(ctx);
  const words = TEXTS[locale];
  const from = Math.max(0, Math.trunc(Number(ctx.query.get("from")) || 0));
  const { items, next } = capturesOf("", userId, from, PAGE);
  const tiles = items.map((item) =>
    `<a class="shot${item.kind === "video" ? " film" : ""}" href="/phone/captures/${item.id}"><img src="${escape(item.thumbnailUrl)}" alt="" loading="lazy"><b>${escape(item.title)}</b><small>${escape([day(locale, item.capturedAt), item.source].filter(Boolean).join(" · "))}</small></a>`).join("");
  return show(ctx, "captures", texts.captures, `${items.length ? `<div class="shots">${tiles}</div>` : `<p>${words.empty}</p>`}${next ? `<nav class="small turn"><a href="/phone/captures?from=${next}">${words.more}</a></nav>` : ""}`);
});
mine("/phone/captures/:id", (ctx, userId) => {
  const locale = localeOf(ctx);
  const words = TEXTS[locale];
  const item = captureOf("", userId, ctx.params.id!);
  if (!item) return redirect(ctx, "/phone/captures");
  const url = escape(item.url);
  const view = item.kind === "video"
    ? `<video class="whole" src="${url}" poster="${escape(item.thumbnailUrl)}" controls playsinline preload="metadata"></video>`
    : `<a href="${url}"><img class="whole" src="${url}" alt="${escape(item.title)}"></a>`;
  const sure = `const f=document.getElementById("gone"),b=f.querySelector("button"),w=b.textContent;let s=0;f.addEventListener("submit",e=>{if(s)return;e.preventDefault();s=1;b.textContent=${JSON.stringify(words.sure)};setTimeout(()=>{s=0;b.textContent=w},4000)})`;
  return show(ctx, "captures", item.title || "Marelle", `${view}<p class="meta">${escape([day(locale, item.capturedAt), item.source].filter(Boolean).join(" · "))}</p><p><a href="/phone/captures">${words.back}</a></p><form id="gone" class="out" method="post" action="/phone/captures/${item.id}/remove"><button>${words.remove}</button></form><p class="meta">${words.kept}</p>`, sure);
});
route("POST", "/phone/captures/:id/remove", async (ctx) => {
  await forget(acting(ctx), ctx.params.id!);
  return redirect(ctx, "/phone/captures");
});
