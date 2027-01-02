// Talking together while playing. Each player's app sends its voice, already
// compressed (Opus, 20 ms at a time); the server hands it to the others of
// the room as it comes. Nothing is mixed, written down or listened to here,
// and a room is gone with its last person.
//
// What goes through `/voice`: bytes are voice ([number: 2][Opus] from the app,
// [place: 1][number: 2][Opus] to the others), text is what happens in the room.

import type { WebSocket } from "ws";
import { ApiError, rateLimit } from "./http.ts";
import { areFriends, card, findUser, friendIds, hasBlocked } from "./people.ts";
import { tell } from "./push.ts";
import { answerVoice, publish } from "./realtime.ts";
import { log, parseJson, shortId } from "./util.ts";

export const MOST = 8;
/** 20 ms of voice is a tenth of this. */
const LONGEST = 1275 + 2;
/** Fifty a second, and a little for a clock that runs ahead. */
const PER_SECOND = 60;
/** What may wait for a slow link: later than that, voice is worth nothing. */
const WAITING = 16 * 1024;

interface Person { userId: string; place: number; socket: WebSocket; muted: boolean; second: number; count: number }
interface Room { id: string; people: Map<number, Person>; invited: Set<string> }
const rooms = new Map<string, Room>();

const inside = (room: Room, userId: string) => [...room.people.values()].find((one) => one.userId === userId);
const blocked = (a: string, b: string) => hasBlocked(a, b) || hasBlocked(b, a);
/** Invited, or a friend of somebody inside, and at odds with nobody there. */
function mayEnter(room: Room, userId: string): boolean {
  const people = [...room.people.values()].map((one) => one.userId);
  if (people.includes(userId)) return true;
  if (people.some((one) => blocked(one, userId))) return false;
  return room.invited.has(userId) || people.some((one) => areFriends(one, userId));
}

const faces = (base: string, room: Room) =>
  [...room.people.values()].sort((a, b) => a.place - b.place).map((one) => ({ place: one.place, muted: one.muted, ...card(base, findUser(one.userId)!) }));
const say = (socket: WebSocket, what: object) => socket.readyState === socket.OPEN && socket.send(JSON.stringify(what));

/** Tells the room who is there, and the friends of its people that it changed. */
function changed(base: string, room: Room, also: string[] = []) {
  const people = faces(base, room);
  for (const one of room.people.values()) say(one.socket, { type: "room", id: room.id, you: one.place, people });
  const near = new Set([...also, ...room.invited, ...[...room.people.values()].map((one) => one.userId)].flatMap((id) => [id, ...friendIds(id)]));
  for (const id of near) publish(id, "voiceChanged", {});
}

/** The rooms somebody could enter. */
export const roomsFor = (base: string, userId: string) => ({
  most: MOST,
  rooms: [...rooms.values()].filter((room) => mayEnter(room, userId)).map((room) => ({
    id: room.id, inside: inside(room, userId) !== undefined, invited: room.invited.has(userId), full: room.people.size >= MOST, people: faces(base, room),
  })),
});

export function invite(base: string, userId: string, roomId: string, friendId: string) {
  const room = rooms.get(roomId);
  if (!room || !inside(room, userId)) throw new ApiError(404, "voice/not-found");
  if (!areFriends(userId, friendId) || [...room.people.values()].some((one) => blocked(one.userId, friendId))) throw new ApiError(403, "voice/not-friends");
  if (inside(room, friendId)) return {};
  rateLimit(`voice-invite:${userId}:${friendId}`, 3, 60_000);
  room.invited.add(friendId);
  const me = card(base, findUser(userId)!);
  publish(friendId, "voiceInvite", { room: room.id, from: me, people: faces(base, room).map((one) => one.displayName) });
  publish(friendId, "voiceChanged", {});
  const note = { title: me.displayName, to: `/phone/friends/${encodeURIComponent(userId)}`, tag: `voice:${room.id}` };
  tell(friendId, "voice", { fr: { ...note, body: "Vous appelle en vocal. Rejoignez depuis Marelle sur le PC." }, en: { ...note, body: "Is calling you to talk. Join from Marelle on the PC." } });
  return {};
}

/** A connection to a room, `new` for one of their own. */
function enter(socket: WebSocket, base: string, userId: string, wanted: string) {
  socket.on("error", () => socket.terminate());
  const refuse = (code: string) => {
    say(socket, { type: "refused", code });
    socket.close();
  };
  const room = rooms.get(wanted);
  if (wanted !== "new" && (!room || !mayEnter(room, userId))) return refuse("voice/not-found");
  if (room && room.people.size >= MOST && !inside(room, userId)) return refuse("voice/full");
  // One voice per player: another PC of theirs takes the place of this one
  for (const room of rooms.values()) {
    const before = inside(room, userId);
    if (!before) continue;
    say(before.socket, { type: "refused", code: "voice/elsewhere" });
    leave(base, room, before);
    before.socket.close();
  }
  const here: Room = room ?? { id: shortId(12), people: new Map(), invited: new Set() };
  // Also one that was just emptied by the change of PC
  rooms.set(here.id, here);
  let place = 0;
  while (here.people.has(place)) place++;
  const me: Person = { userId, place, socket, muted: false, second: 0, count: 0 };
  here.people.set(place, me);
  here.invited.delete(userId);
  changed(base, here);

  socket.on("message", (data: Buffer, binary: boolean) => {
    if (here.people.get(place) !== me) return;
    const second = Math.floor(Date.now() / 1000);
    if (me.second !== second) [me.second, me.count] = [second, 0];
    if (++me.count > PER_SECOND) return;
    if (!binary) {
      const { type, muted } = parseJson<{ type?: string; muted?: unknown }>(String(data), {}) ?? {};
      if (type !== "mute" || me.muted === (muted === true)) return;
      me.muted = muted === true;
      const people = faces(base, here);
      for (const one of here.people.values()) say(one.socket, { type: "room", id: here.id, you: one.place, people });
      return;
    }
    if (data.length < 3 || data.length > LONGEST || me.muted) return;
    const frame = Buffer.concat([Buffer.from([place]), data]);
    for (const one of here.people.values()) {
      if (one !== me && one.socket.readyState === one.socket.OPEN && one.socket.bufferedAmount < WAITING) one.socket.send(frame, { binary: true });
    }
  });
  socket.on("close", () => leave(base, here, me));
}

answerVoice(enter);

function leave(base: string, room: Room, person: Person) {
  if (room.people.get(person.place) !== person) return;
  room.people.delete(person.place);
  if (!room.people.size) {
    rooms.delete(room.id);
    log(`Voice: a room closed, ${rooms.size} left`);
  }
  // The server may be stopping, its database closed
  try {
    changed(base, room, [person.userId]);
  } catch {}
}
