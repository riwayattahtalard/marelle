// The older versions of a game's cloud save, and putting one back as the
// newest. What was there stays kept too, so putting back can be undone.

import { stat } from "node:fs/promises";
import { db, type Row } from "./db.ts";
import { pathOf } from "./files.ts";
import { ApiError } from "./http.ts";
import { nowIso } from "./util.ts";

/** How many are kept beside the current one. */
export const HISTORY = 5;

export interface SaveVersion { version: number; updatedAt: string; fileCount: number; totalSizeBytes: number; current: boolean }

interface File { hash: string; sizeBytes: number }
const filesOf = (manifest: string) => JSON.parse(manifest).files as File[];
const weigh = (files: File[]) => files.reduce((sum, file) => sum + file.sizeBytes, 0);

/** To call before a newer version takes the place of `row`. */
export function keepVersion(row: Row) {
  db.run("INSERT OR REPLACE INTO snapshot_history VALUES (?, ?, ?, ?, ?)", row.id, row.version, row.manifest, row.aggregate_hash, row.updated_at);
  db.run("DELETE FROM snapshot_history WHERE snapshot_id = ? AND version <= ?", row.id, row.version - HISTORY);
}

/** The current one first, then the older ones. */
export function versionsOf(row: Row): SaveVersion[] {
  const older = db.all("SELECT * FROM snapshot_history WHERE snapshot_id = ? AND version < ? ORDER BY version DESC", row.id, row.version);
  return [row, ...older].map((one, at) => {
    const files = filesOf(one.manifest);
    return { version: one.version, updatedAt: one.updated_at, fileCount: files.length, totalSizeBytes: weigh(files), current: at === 0 };
  });
}

/** Puts `version` back as the newest one. Answers its new number. */
export async function putBack(userId: string, id: string, version: number): Promise<number> {
  const find = () => {
    const row = db.get("SELECT * FROM snapshots WHERE id = ? AND user_id = ?", id, userId);
    if (!row) throw new ApiError(404, "game/cloud-save-snapshot-not-found");
    const old = db.get("SELECT * FROM snapshot_history WHERE snapshot_id = ? AND version = ?", id, version);
    if (!old || version >= row.version) throw new ApiError(404, "game/cloud-save-version-not-kept");
    return { row, old };
  };
  const files = filesOf(find().old.manifest);
  for (const file of files) {
    const there = await stat(pathOf(`saves/${userId}/${file.hash}`)).catch(() => null);
    if (there?.size !== file.sizeBytes) throw new ApiError(409, "game/cloud-save-version-incomplete");
  }
  return db.tx(() => {
    // Looked at again: a PC may have sent a newer one meanwhile
    const { row, old } = find();
    keepVersion(row);
    db.run(
      "UPDATE snapshots SET version = version + 1, manifest = ?, aggregate_hash = ?, file_count = ?, total_size = ?, updated_at = ? WHERE id = ?",
      old.manifest, old.aggregate_hash, files.length, weigh(files), nowIso(), id,
    );
    return (row.version as number) + 1;
  });
}
