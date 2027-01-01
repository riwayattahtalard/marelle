// The captures and clips of a player's PCs in one place, for each PC and the
// phone. Private: nobody else sees them, unlike the shared screenshots. The
// originals stay on the PC that made them, so the oldest leave when there is
// no more room here.

import { config } from "./config.ts";
import { db, type Row } from "./db.ts";
import { fileExists, fileUrl, removeFile, uploadUrl, usedBytes } from "./files.ts";
import { ApiError } from "./http.ts";
import { readPicture, sizeOf } from "./pictures.ts";
import { longId } from "./util.ts";

const MB = 1024 * 1024;
const LARGEST = { image: 15 * MB, video: 400 * MB } as const;
type Kind = keyof typeof LARGEST;
const TYPE = { image: "image/jpeg", video: "video/mp4" };
/** One announced and never sent is forgotten after this. */
const STALE_MS = 6 * 60 * 60 * 1000;

const words = (value: unknown, max: number) => (typeof value === "string" ? value.trim().slice(0, max) : "");

async function remove(rows: Row[]) {
  for (const row of rows) {
    db.run("DELETE FROM captures WHERE id = ?", row.id);
    for (const key of [row.file, row.thumbnail]) await removeFile(key);
  }
}

/** Makes room for `more` bytes: the oldest captures go, never anything else. */
async function makeRoom(userId: string, more: number) {
  await remove(db.all("SELECT * FROM captures WHERE user_id = ? AND done = 0 AND created_at < ?", userId, Date.now() - STALE_MS));
  let held = db.get("SELECT COALESCE(SUM(size), 0) AS n FROM captures WHERE user_id = ?", userId)!.n as number;
  let used = await usedBytes(userId);
  for (const row of db.all("SELECT * FROM captures WHERE user_id = ? AND done = 1 ORDER BY captured_at", userId)) {
    if (held + more <= config.capturesBytes && used + more <= config.quotaBytes) return;
    await remove([row]);
    held -= row.size;
    used -= row.size;
  }
  if (held + more > config.capturesBytes || used + more > config.quotaBytes) throw new ApiError(413, "captures/no-room");
}

/** Where to send a capture and its small picture. `known`: it is here already. */
export async function reserve(base: string, userId: string, body: any) {
  const kind = body.kind as Kind;
  const clientId = String(body.clientId ?? "");
  if (!Object.hasOwn(LARGEST, kind) || !/^[\w-]{1,100}$/.test(clientId)) throw new ApiError(400, "captures/bad");
  const length = sizeOf(body.length, LARGEST[kind], "captures/too-large");
  const thumbnailLength = sizeOf(body.thumbnailLength, 2 * MB, "captures/too-large");
  const before = db.get("SELECT * FROM captures WHERE user_id = ? AND client_id = ?", userId, clientId);
  if (before?.done) return { id: before.id, known: true };
  if (before) await remove([before]);
  await makeRoom(userId, length + thumbnailLength);
  const [id, file, thumbnail] = [longId(), `private/${userId}/${longId()}`, `private/${userId}/${longId()}`];
  const captured = Number(body.capturedAt);
  const shop = typeof body.shop === "string" && /^[a-z]{1,30}$/.test(body.shop) ? body.shop : null;
  db.run(
    `INSERT INTO captures (id, user_id, client_id, kind, source, title, shop, object_id, file, thumbnail, size, captured_at, created_at)
     VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)`,
    id, userId, clientId, kind, words(body.source, 60), words(body.title, 200), shop, shop ? words(body.objectId, 200) || null : null, file, thumbnail,
    length + thumbnailLength, captured > 0 ? Math.min(captured, Date.now()) : Date.now(), Date.now(),
  );
  return { id, known: false, fileUrl: uploadUrl(base, file, length), thumbnailUrl: uploadUrl(base, thumbnail, thumbnailLength) };
}

const one = (userId: string, id: string): Row => {
  const row = db.get("SELECT * FROM captures WHERE id = ? AND user_id = ?", id, userId);
  if (!row) throw new ApiError(404, "captures/not-found");
  return row;
};

export async function complete(userId: string, id: string) {
  const row = one(userId, id);
  if (row.done) return;
  if (!fileExists(row.file) || !fileExists(row.thumbnail)) throw new ApiError(409, "captures/incomplete");
  const pictures = row.kind === "image" ? [row.file, row.thumbnail] : [row.thumbnail];
  for (const key of pictures) {
    if ((await readPicture(key))?.type === "image/jpeg") continue;
    await remove([row]);
    throw new ApiError(422, "captures/mismatch");
  }
  db.run("UPDATE captures SET done = 1 WHERE id = ?", row.id);
}

export const forget = async (userId: string, id: string) => remove([one(userId, id)]);

const view = (base: string, row: Row) => ({
  id: row.id as string, clientId: row.client_id, kind: row.kind as Kind, source: row.source as string, title: row.title as string, shop: row.shop, objectId: row.object_id,
  size: row.size, capturedAt: row.captured_at as number,
  url: fileUrl(base, row.file, row.kind === "image" ? "capture.jpg" : "clip.mp4", TYPE[row.kind as Kind]),
  thumbnailUrl: fileUrl(base, row.thumbnail, "small.jpg", "image/jpeg"),
});

/** The newest first; `next` is what to ask for the following page. */
export function capturesOf(base: string, userId: string, from: number, count: number) {
  const rows = db.all("SELECT * FROM captures WHERE user_id = ? AND done = 1 ORDER BY captured_at DESC, id LIMIT ? OFFSET ?", userId, count + 1, from);
  return { items: rows.slice(0, count).map((row) => view(base, row)), next: rows.length > count ? from + count : null };
}
export function captureOf(base: string, userId: string, id: string) {
  const row = db.get("SELECT * FROM captures WHERE id = ? AND user_id = ? AND done = 1", id, userId);
  return row ? view(base, row) : null;
}
