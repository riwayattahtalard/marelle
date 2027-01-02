// The live connection: who is online, what they play, chats and notifications
// as they happen.

import type { IncomingMessage, Server } from "node:http";
import { WebSocketServer, type WebSocket } from "ws";
import { readClaims } from "./auth.ts";
import { db } from "./db.ts";
import { baseUrl } from "./http.ts";
import { friendIds } from "./people.ts";
import { cable } from "./support.ts";
import { longId, nowIso } from "./util.ts";

interface Device { id: string; phone: boolean }
/** Each account's connections, and the device behind them when it said so. */
const sockets = new Map<string, Map<WebSocket, Device | null>>();
const alive = new WeakSet<WebSocket>();
/** The connections of `voice.ts`, which gives what answers them: it needs this file. */
const voices = new Set<WebSocket>();
let startVoice: ((socket: WebSocket, base: string, userId: string, room: string) => void) | undefined;
export const answerVoice = (answer: NonNullable<typeof startVoice>) => void (startVoice = answer);
/** The app reports a running game every 3 minutes. */
const SESSION_MS = 3.5 * 60 * 1000;
const sessions = new Map<string, { shop: string; objectId: string; startedAt: number; seenAt: number }>();

/** In front of a PC: a phone in a pocket doesn't count. */
export const isOnline = (userId: string) => [...(sockets.get(userId)?.values() ?? [])].some((device) => !device?.phone);
export const isDeviceOnline = (id: string) => [...sockets.values()].some((open) => [...open.values()].some((device) => device?.id === id));

const envelope = (event: string, payload: object) => JSON.stringify({ v: 1, eventId: longId(), publishedAt: nowIso(), event, payload });

export function publish(userId: string, event: string, payload: object) {
  const open = sockets.get(userId);
  if (!open) return;
  const text = envelope(event, payload);
  for (const socket of open.keys()) if (socket.readyState === socket.OPEN) socket.send(text);
}

/** To one device only; `last` hangs up after it. */
export function publishTo(id: string, event: string, payload: object, last = false) {
  const text = envelope(event, payload);
  for (const open of sockets.values()) {
    for (const [socket, device] of open) {
      if (device?.id !== id) continue;
      if (socket.readyState === socket.OPEN) socket.send(text);
      if (last) socket.close();
    }
  }
}

/** Marks a game as being played. True when that starts a session. */
export function playing(userId: string, shop: string, objectId: string): boolean {
  const now = Date.now();
  const session = sessions.get(userId);
  if (session && session.shop === shop && session.objectId === objectId && now - session.seenAt < SESSION_MS) {
    session.seenAt = now;
    return false;
  }
  sessions.set(userId, { shop, objectId, startedAt: now, seenAt: now });
  return true;
}

export function currentSession(userId: string) {
  const session = sessions.get(userId);
  if (!session) return null;
  if (Date.now() - session.seenAt > SESSION_MS || !isOnline(userId)) {
    sessions.delete(userId);
    return null;
  }
  return { shop: session.shop, objectId: session.objectId, seconds: Math.round((Date.now() - session.startedAt) / 1000) };
}

function presence(userId: string, online: boolean) {
  for (const friend of friendIds(userId)) publish(friend, "friendPresence", { friendId: userId, isOnline: online });
}

const seen = (device: Device | null) => device && db.run("UPDATE devices SET seen_at = ? WHERE id = ?", Date.now(), device.id);

function connected(socket: WebSocket, userId: string, device: Device | null) {
  const before = isOnline(userId);
  const open = sockets.get(userId) ?? new Map();
  open.set(socket, device);
  sockets.set(userId, open);
  seen(device);
  if (!before && isOnline(userId)) presence(userId, true);
  alive.add(socket);
  socket.on("pong", () => alive.add(socket));
  socket.on("message", () => alive.add(socket));
  socket.on("error", () => socket.terminate());
  socket.on("close", () => {
    const wasOnline = isOnline(userId);
    open.delete(socket);
    if (open.size === 0 && sockets.get(userId) === open) sockets.delete(userId);
    // The server is stopping: its database may be closed already
    try {
      seen(device);
    } catch {}
    if (!wasOnline || isOnline(userId)) return;
    // A connection that comes right back is not an absence
    setTimeout(() => {
      if (!isOnline(userId)) presence(userId, false);
    }, 5000).unref();
  });
}

export function startRealtime(server: Server) {
  const wss = new WebSocketServer({ noServer: true, maxPayload: 16 * 1024 });
  server.on("upgrade", (req: IncomingMessage, socket, head) => {
    socket.on("error", () => socket.destroy());
    const url = new URL(req.url ?? "/", "http://server");
    if (url.pathname === "/support/cable") {
      wss.handleUpgrade(req, socket, head, cable);
      return;
    }
    const token = /^Bearer (.+)$/.exec(String(req.headers.authorization ?? ""))?.[1] ?? "";
    const claims = url.pathname === "/realtime" || url.pathname === "/voice" ? readClaims(token, "realtime") : null;
    if (!claims) {
      socket.end("HTTP/1.1 401 Unauthorized\r\nConnection: close\r\nContent-Length: 0\r\n\r\n");
      return;
    }
    if (url.pathname === "/voice") {
      const room = String(url.searchParams.get("room") ?? "");
      wss.handleUpgrade(req, socket, head, (ws) => {
        // A PC that vanished must not stay in the room
        alive.add(ws);
        ws.on("pong", () => alive.add(ws));
        ws.on("message", () => alive.add(ws));
        voices.add(ws);
        ws.on("close", () => voices.delete(ws));
        startVoice?.(ws, baseUrl(req), claims.userId, room);
      });
      return;
    }
    const known = claims.device ? db.get("SELECT id, kind FROM devices WHERE id = ?", claims.device) : undefined;
    const device = known ? { id: known.id, phone: known.kind === "phone" } : null;
    wss.handleUpgrade(req, socket, head, (ws) => connected(ws, claims.userId, device));
  });
  const check = (socket: WebSocket) => {
    if (!alive.has(socket)) return socket.terminate();
    alive.delete(socket);
    socket.ping();
  };
  setInterval(() => {
    for (const open of sockets.values()) for (const socket of open.keys()) check(socket);
  }, 45_000).unref();
  setInterval(() => voices.forEach(check), 15_000).unref();
}
