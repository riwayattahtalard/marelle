import { account, base, call, ok, type Account } from "./setup.ts";
import assert from "node:assert/strict";
import { after, test } from "node:test";
import { WebSocket } from "ws";

const [ana, bob, cid, eve] = [await account("ana"), await account("bob"), await account("cid"), await account("eve")];
async function friends(a: Account, b: Account) {
  await ok(a, "POST", "/profile/friend-requests", { friendCode: b.id });
  await ok(b, "PATCH", `/profile/friend-requests/${a.id}`, { requestState: "ACCEPTED" });
}
await friends(ana, bob);
await friends(bob, cid);

const open: WebSocket[] = [];
// One left open by a test that failed would keep the run from ending
after(() => open.forEach((socket) => socket.terminate()));
/** Somebody's voice: what it heard, and a way to wait for it. */
async function voice(who: Account, room: string) {
  const { token } = await ok(who, "POST", "/auth/realtime");
  const socket = new WebSocket(`${base.replace("http", "ws")}/voice?room=${room}`, { headers: { Authorization: `Bearer ${token}` } });
  open.push(socket);
  const words: any[] = [];
  const heard: Buffer[] = [];
  socket.on("message", (data: Buffer, binary) => (binary ? heard.push(data) : words.push(JSON.parse(String(data)))));
  await new Promise((done, fail) => socket.once("open", done).once("error", fail));
  const until = async (right: () => unknown) => {
    for (let i = 0; i < 100; i++) {
      if (right()) return;
      await new Promise((done) => setTimeout(done, 10));
    }
    throw new Error(`waited for nothing: ${right}`);
  };
  const people = async (count: number) => {
    await until(() => words.at(-1)?.type === "room" && words.at(-1).people.length === count);
    return words.at(-1);
  };
  return { socket, words, heard, until, people };
}
const frame = (number: number, ...bytes: number[]) => Buffer.from([number >> 8, number & 255, ...bytes]);

test("friends talk in one room, and hear the others only", async () => {
  const a = await voice(ana, "new");
  const { id, you } = await a.people(1);
  assert.equal(you, 0);
  const [seen] = (await ok(bob, "GET", "/profile/voice")).rooms;
  assert.deepEqual([seen.id, seen.inside, seen.people.map((one: any) => one.displayName)], [id, false, ["ana"]]);
  // A stranger sees nothing and can't come in
  assert.deepEqual((await ok(eve, "GET", "/profile/voice")).rooms, []);
  const e = await voice(eve, id);
  await e.until(() => e.words.length);
  assert.deepEqual(e.words, [{ type: "refused", code: "voice/not-found" }]);

  const b = await voice(bob, id);
  await b.people(2);
  await a.people(2);
  a.socket.send(frame(1, 9, 8, 7));
  await b.until(() => b.heard.length);
  assert.deepEqual([...b.heard[0]!], [0, 0, 1, 9, 8, 7]);
  assert.equal(a.heard.length, 0);

  // Muted: nothing of theirs goes out, and the others see it
  a.socket.send(JSON.stringify({ type: "mute", muted: true }));
  await b.until(() => b.words.at(-1).people[0].muted);
  a.socket.send(frame(2, 1));
  a.socket.send(Buffer.alloc(5000));
  b.socket.send(frame(1, 5));
  await a.until(() => a.heard.length);
  assert.deepEqual([...a.heard[0]!], [1, 0, 1, 5]);
  assert.equal(b.heard.length, 1);

  // A friend of a friend: through the one inside. Then an invitation
  const c = await voice(cid, id);
  await c.people(3);
  c.socket.close();
  await a.people(2);
  assert.equal((await call(ana, "POST", `/profile/voice/${id}/invite`, { friendId: eve.id })).status, 403);
  await friends(ana, eve);
  await ok(ana, "POST", `/profile/voice/${id}/invite`, { friendId: eve.id });
  assert.equal((await ok(eve, "GET", "/profile/voice")).rooms[0].invited, true);
  assert.equal((await call(cid, "POST", `/profile/voice/${id}/invite`, { friendId: bob.id })).status, 404);

  // Another PC of the same player takes the place of the first
  const again = await voice(ana, id);
  await again.people(2);
  await a.until(() => a.words.at(-1).code === "voice/elsewhere");
  again.socket.close();
  b.socket.close();
  for (let i = 0; (await ok(bob, "GET", "/profile/voice")).rooms.length; i++) {
    assert.ok(i < 50, "the room stays");
    await new Promise((done) => setTimeout(done, 10));
  }
});

test("alone on another PC, the room goes on; no token, no voice", async () => {
  const first = await voice(ana, "new");
  const { id } = await first.people(1);
  const second = await voice(ana, id);
  assert.equal((await second.people(1)).id, id);
  second.socket.close();
  await assert.rejects(new Promise((done, fail) => new WebSocket(`${base.replace("http", "ws")}/voice?room=new`).once("open", done).once("error", fail)), /401/);
});
