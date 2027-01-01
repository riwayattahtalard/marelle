// How the server itself is doing, for the account that looks after it: the
// app shows it on its health page.

import { statfsSync } from "node:fs";
import { freemem, totalmem } from "node:os";
import { requireUser } from "../auth.ts";
import { BACKUPS, backupsIn } from "../backup.ts";
import { config } from "../config.ts";
import { ApiError, route } from "../http.ts";
import { isAdmin } from "../support.ts";

route("GET", "/profile/server-health", (ctx) => {
  if (!isAdmin(requireUser(ctx))) throw new ApiError(403, "user/not-admin");
  const disk = statfsSync(config.dataDir);
  return {
    // The day of the newest copy, "2026-12-31"
    lastBackup: backupsIn(BACKUPS).at(-1)?.slice(5, 15) ?? null,
    disk: { free: disk.bavail * disk.bsize, total: disk.blocks * disk.bsize },
    memory: { free: freemem(), total: totalmem() },
    upSeconds: Math.round(process.uptime()),
  };
});
