// Dev-OS fork: signs marelle-windows.yml, so Marelle takes an update only
// from whoever holds the key, even if the GitHub account is taken over.
// Marelle carries the public half (crates/hydra-update/src/ours.rs). The
// private half stays out of the repository, in %USERPROFILE%\.marelle: keep
// a copy of it elsewhere, since without it no installed Marelle updates.
//
//   node tools/package/sign-update.mjs new           makes the key, once
//   node tools/package/sign-update.mjs sign <file>   writes <file>.sig
//   node tools/package/sign-update.mjs public        prints the public half
import { createPrivateKey, createPublicKey, generateKeyPairSync, sign, verify } from "node:crypto";
import { existsSync, mkdirSync, readFileSync, writeFileSync } from "node:fs";
import { homedir } from "node:os";
import { dirname, join } from "node:path";

const file = process.env.MARELLE_UPDATE_KEY || join(homedir(), ".marelle", "update-signing-key.pem");
const [action, target] = process.argv.slice(2);
/** The raw 32 bytes in base64, as Marelle reads them. */
const publicHalf = (key) => createPublicKey(key).export({ type: "spki", format: "der" }).subarray(-32).toString("base64");
const read = () => {
  if (!existsSync(file)) throw new Error(`The key of the updates isn't on this PC (${file}). Put your copy of it back there: a new one would be refused by every installed Marelle.`);
  return createPrivateKey(readFileSync(file));
};

if (action === "new") {
  if (existsSync(file)) throw new Error(`There is a key already: ${file}`);
  const { privateKey } = generateKeyPairSync("ed25519");
  mkdirSync(dirname(file), { recursive: true });
  writeFileSync(file, privateKey.export({ type: "pkcs8", format: "pem" }), { mode: 0o600, flag: "wx" });
  console.log(publicHalf(privateKey));
} else if (action === "public") {
  console.log(publicHalf(read()));
} else if (action === "sign" && target) {
  const key = read();
  const ours = /PUBLIC_KEY: &str = "([^"]+)"/.exec(readFileSync(new URL("../../crates/hydra-update/src/ours.rs", import.meta.url), "utf8"))?.[1];
  if (ours !== publicHalf(key)) throw new Error("This key isn't the one Marelle carries (crates/hydra-update/src/ours.rs)");
  const bytes = readFileSync(target);
  const signature = sign(null, bytes, key);
  if (!verify(null, bytes, createPublicKey(key), signature)) throw new Error("The signature doesn't check");
  writeFileSync(`${target}.sig`, signature.toString("base64") + "\n");
  console.log(`${target}.sig`);
} else {
  throw new Error("new, sign <file> or public");
}
