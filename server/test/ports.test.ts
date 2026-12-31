import { account, base, ok } from "./setup.ts";
import assert from "node:assert/strict";
import { test } from "node:test";
import { keep } from "../src/catalogue/games.ts";
import { portOf, readPorts, searchPorts, type Port } from "../src/ports.ts";

const catalog = JSON.stringify({
  platform: "pc", tags: ["{", "]"], origins: [{ id: "n64", name: "Nintendo 64" }],
  apps: [
    { id: "Star-Fox", name: "Star \"Fox\" {é", game: "Star Fox", cover: "https://example.org/a.jpg", origin: "n64", systems: ["windows"], released_at: "2026-01-02", assets: { windows: [{ a: "}" }] } },
    { id: "plain", name: "Plain", game: "Plain", cover: "http://example.org/b.jpg", origin: "ps9", systems: ["linux"] },
  ],
  later: [{ min: "9", apps: [{ id: "star-fox", name: "Other", game: "x" }] }],
});

test("the catalog is read wherever its pieces are cut", async () => {
  for (const size of [1, 7, 10_000]) {
    async function* pieces() {
      for (let at = 0; at < catalog.length; at += size) yield catalog.slice(at, at + size);
    }
    const { "star-fox": fox, plain, ...rest } = await readPorts(pieces());
    assert.deepEqual([fox!.name, fox!.cover, fox!.origin, fox!.pc], ['Star "Fox" {é', "https://example.org/a.jpg", "Nintendo 64", true]);
    assert.deepEqual([plain!.name, plain!.cover, plain!.origin, plain!.pc], ["Plain", null, "ps9", false]);
    assert.deepEqual(rest, {});
  }
  await assert.rejects(readPorts((async function* () { yield "{}"; })()));
});

test("a port has its name and cover on the phone page, or its name on the tile", async () => {
  const port: Port = { name: "Star <Fox>", cover: "https://example.org/a.jpg", game: "Star Fox", origin: "Nintendo 64", short: "n64", blurb: "A port", version: "1.0", size: "9 MB", needs: "Your own copy", released: "2026-01-02T00:00:00Z", pc: true };
  keep("ports", { "star-fox": port, newer: { ...port, name: "Newer", game: "Pokémon", released: "2026-05-01" }, gone: { ...port, name: "Gone", pc: false } });
  const ana = await account("ana");
  for (const objectId of ["ext_star-fox", "ext_gone-port"]) await ok(ana, "POST", "/profile/games", { shop: "launchbox", objectId });
  const signed = await fetch(`${base}/phone/sign-in`, { method: "POST", redirect: "manual", headers: { origin: base }, body: new URLSearchParams({ login: "ana", password: "correct horse" }) });
  const cookie = signed.headers.getSetCookie().map((line) => line.split(";")[0]).join("; ");
  const text = async (path: string) => (await fetch(base + path, { headers: { cookie } })).text();
  const page = await text("/phone");
  assert.match(page, /<img src="https:\/\/example.org\/a.jpg"[^>]*><b>Star &#60;Fox&#62;<\/b>/);
  assert.match(page, /<span class="art" aria-hidden="true">Gone Port<\/span><b>Gone Port<\/b>/);
  assert.match(await text("/phone/game/launchbox/ext_star-fox"), /<img src="https:\/\/example.org\/a.jpg"/);

  assert.deepEqual(searchPorts("").map((one) => one.objectId), ["ext_newer", "ext_star-fox"]);
  assert.deepEqual(searchPorts("pokemon n64").map((one) => one.objectId), ["ext_newer"]);
  assert.equal(portOf("ext_constructor"), null);
  const list = await text("/phone/recomps?q=%22%3Cb%3E");
  assert.match(list, /value="&#34;&#60;b&#62;"/);
  assert.match(await text("/phone/recomps"), /href="\/phone\/recomps\/ext_newer"/);
  const one = await text("/phone/recomps/ext_star-fox");
  assert.match(one, /Star &#60;Fox&#62;/);
  assert.match(one, /needs your own files/);
  assert.equal((await fetch(`${base}/phone/recomps/ext_nothing`, { redirect: "manual", headers: { cookie } })).status, 303);
});
