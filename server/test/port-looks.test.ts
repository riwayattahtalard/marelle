import { account, base, ok } from "./setup.ts";
import assert from "node:assert/strict";
import { test } from "node:test";
import { keep } from "../src/catalogue/games.ts";
import { readLooks } from "../src/port-looks.ts";

const catalog = JSON.stringify({
  platform: "pc", tags: ["{", "]"], origins: [{ id: "n64", name: "Nintendo 64" }],
  apps: [
    { id: "Star-Fox", name: "Star \"Fox\" {é", game: "Star Fox", cover: "https://example.org/a.jpg", assets: { windows: [{ a: "}" }] } },
    { id: "plain", name: "Plain", game: "Plain", cover: "http://example.org/b.jpg" },
  ],
  later: [{ min: "9", apps: [{ id: "star-fox", name: "Other", game: "x" }] }],
});

test("the catalog is read wherever its pieces are cut", async () => {
  for (const size of [1, 7, 10_000]) {
    async function* pieces() {
      for (let at = 0; at < catalog.length; at += size) yield catalog.slice(at, at + size);
    }
    assert.deepEqual(await readLooks(pieces()), { "star-fox": ['Star "Fox" {é', "https://example.org/a.jpg"], plain: ["Plain", null] });
  }
  await assert.rejects(readLooks((async function* () { yield "{}"; })()));
});

test("a port has its name and cover on the phone page, or its name on the tile", async () => {
  keep("port-looks", { "star-fox": ["Star <Fox>", "https://example.org/a.jpg"] });
  const ana = await account("ana");
  for (const objectId of ["ext_star-fox", "ext_gone-port"]) await ok(ana, "POST", "/profile/games", { shop: "launchbox", objectId });
  const signed = await fetch(`${base}/phone/sign-in`, { method: "POST", redirect: "manual", headers: { origin: base }, body: new URLSearchParams({ login: "ana", password: "correct horse" }) });
  const cookie = signed.headers.getSetCookie().map((line) => line.split(";")[0]).join("; ");
  const text = async (path: string) => (await fetch(base + path, { headers: { cookie } })).text();
  const page = await text("/phone");
  assert.match(page, /<img src="https:\/\/example.org\/a.jpg"[^>]*><b>Star &#60;Fox&#62;<\/b>/);
  assert.match(page, /<span class="art" aria-hidden="true">Gone Port<\/span><b>Gone Port<\/b>/);
  assert.match(await text("/phone/game/launchbox/ext_star-fox"), /<img src="https:\/\/example.org\/a.jpg"/);
});
