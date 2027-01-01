import { account, base, call, db, ok } from "./setup.ts";
import assert from "node:assert/strict";
import { test } from "node:test";
import { config } from "../src/config.ts";
import { partOf } from "../src/files.ts";

const ana = await account("ana");
const bob = await account("bob");
/** The smallest JPEG the server measures. */
const jpeg = Buffer.from([0xff, 0xd8, 0xff, 0xc0, 0, 11, 8, 0, 9, 0, 16, 1, 1, 0x11, 0, 0xff, 0xd9]);
const film = Buffer.from("0123456789".repeat(10));

async function send(clientId: string, kind: "image" | "video", capturedAt: number, file = kind === "image" ? jpeg : film) {
  const at = await ok(ana, "POST", "/profile/captures", { clientId, kind, source: "ROG", title: "Celeste", length: file.length, thumbnailLength: jpeg.length, capturedAt });
  if (at.known) return at;
  for (const [url, body] of [[at.fileUrl, file], [at.thumbnailUrl, jpeg]] as const) assert.equal((await fetch(url, { method: "PUT", body: new Uint8Array(body) })).status, 200);
  const done = await call(ana, "POST", `/profile/captures/${at.id}/complete`);
  return { ...at, status: done.status };
}

test("a capture goes up once, and only its owner sees it", async () => {
  assert.equal((await send("one", "image", 1000)).status, 200);
  assert.equal((await send("one", "image", 1000)).known, true);
  await send("two", "video", 2000);
  const { items, next } = await ok(ana, "GET", "/profile/captures");
  assert.deepEqual(items.map((item: any) => [item.clientId, item.kind, item.source, item.capturedAt]), [["two", "video", "ROG", 2000], ["one", "image", "ROG", 1000]]);
  assert.equal(next, null);
  assert.equal((await ok(ana, "GET", "/profile/captures?take=1")).next, 1);
  assert.deepEqual((await ok(bob, "GET", "/profile/captures")).items, []);
  assert.equal((await call(bob, "DELETE", `/profile/captures/${items[0].id}`)).status, 404);
});

test("a film is read by parts, as an iPhone asks", async () => {
  const [item] = (await ok(ana, "GET", "/profile/captures")).items;
  const part = await fetch(item.url, { headers: { range: "bytes=10-14" } });
  assert.equal(part.status, 206);
  assert.equal(part.headers.get("content-range"), "bytes 10-14/100");
  assert.equal(await part.text(), "01234");
  assert.equal((await fetch(item.url)).headers.get("content-length"), "100");
  assert.equal((await fetch(item.url, { headers: { range: "bytes=500-" } })).status, 416);
  assert.deepEqual(partOf("bytes=-10", 100), { start: 90, end: 99 });
  assert.equal(partOf("bytes=0-1,5-6", 100), null);
});

test("what isn't a picture is refused, and the oldest make room", async () => {
  assert.equal((await send("odd", "image", 3000, Buffer.from("not a picture"))).status, 422);
  assert.equal((await call(ana, "POST", "/profile/captures", { clientId: "x", kind: "exe", length: 1, thumbnailLength: 1 })).status, 400);
  const before = config.capturesBytes;
  config.capturesBytes = film.length + jpeg.length * 2;
  await send("three", "video", 4000);
  config.capturesBytes = before;
  assert.deepEqual((await ok(ana, "GET", "/profile/captures")).items.map((item: any) => item.clientId), ["three"]);
  assert.equal(db.get("SELECT COUNT(*) AS n FROM captures")!.n, 1);
});

test("the phone page shows them, plays one and removes it", async () => {
  const response = await fetch(`${base}/phone/sign-in`, { method: "POST", redirect: "manual", body: new URLSearchParams({ login: "ana", password: "correct horse" }) });
  const cookie = response.headers.get("set-cookie")!.split(";")[0]!;
  const get = async (path: string) => (await fetch(base + path, { headers: { cookie, "Accept-Language": "fr" } })).text();
  const [item] = (await ok(ana, "GET", "/profile/captures")).items;
  assert.match(await get("/phone/captures"), /class="shot film".*Celeste.*ROG/s);
  assert.match(await get(`/phone/captures/${item.id}`), /<video [^>]*src="\/files\//);
  await fetch(`${base}/phone/captures/${item.id}/remove`, { method: "POST", redirect: "manual", headers: { cookie, origin: base } });
  assert.match(await get("/phone/captures"), /Rien pour l'instant/);
});
