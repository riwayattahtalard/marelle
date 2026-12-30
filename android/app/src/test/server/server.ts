// A real Marelle server with a few games, for the tests of the app:
// node server.ts <data folder> <port>. Started again on the same folder, it
// carries on where it was.

process.env.DATA_DIR = process.argv[2];
Object.assign(process.env, { INVITE_CODE: "letmein", CATALOGUE_SYNC: "0", DISCOVERY: "0", PUBLIC_URL: "", TRUST_PROXY: "0", LOCAL: "0" });

const src = "../../../../../server/src";
const { signUp } = await import(`${src}/auth.ts`);
const { saveGames } = await import(`${src}/catalogue/games.ts`);
const { db } = await import(`${src}/db.ts`);
const { createServer } = await import(`${src}/server.ts`);

const HOUR = 3600;
const ago = (hours: number) => new Date(Date.now() - hours * HOUR * 1000).toISOString();
// shop, id, title, platform, hours played, last played (hours ago)
const games: [string, string, string, string | null, number, number | null][] = [
  ["steam", "400", "Portal", null, 12.5, 3],
  ["steam", "620", "Portal 2", null, 41, 30],
  ["steam", "10", "Counter-Strike", null, 210, 700],
  ["epic", "hades", "Hadès", null, 0, null],
  ["launchbox", "7", "Kingdom Hearts", "Sony Playstation 2", 33, 50],
  ["launchbox", "8", "Pokémon Colosseum", "Nintendo GameCube", 0.4, 200],
  ["launchbox", "ext_zelda-64", "", null, 6, 80],
  ["launchbox", "ext_sonic-unleashed", "", null, 0, null],
];

if (!db.get("SELECT 1 FROM users")) {
  saveGames(games.filter(([, id]) => !id.startsWith("ext_")).map(([shop, objectId, title, platform]) => ({ shop, objectId, title, platform, popularity: 1, assets: { cover: "c.png", header: "h.jpg" } })), 1);
  const user = await signUp({ username: "alice", email: "", password: "correct horse" });
  await signUp({ username: "bob", email: "", password: "correct horse" });
  const today = new Date();
  db.run(
    "INSERT INTO snapshots (id, user_id, game_key, version, aggregate_hash, manifest, file_count, total_size, created_at, updated_at) VALUES ('s1', ?, ?, 3, 'x', '{}', 2, 48200, ?, ?)",
    user, "steam:400", ago(90), ago(3),
  );
  for (const [shop, id, , , hours, last] of games) {
    db.run(
      "INSERT INTO library (id, user_id, shop, object_id, play_time, last_played, created_at) VALUES (?, ?, ?, ?, ?, ?, ?)",
      `row-${id}`, user, shop, id, hours * HOUR, last === null ? null : ago(last), ago(1000),
    );
  }
  for (let day = 1; day <= today.getUTCDate(); day++) {
    if (day % 3 === 0 && day !== today.getUTCDate()) continue;
    const name = new Date(Date.UTC(today.getUTCFullYear(), today.getUTCMonth(), day)).toISOString().slice(0, 10);
    db.run("INSERT INTO play_days (user_id, day, shop, object_id, seconds, sessions) VALUES (?, ?, 'steam', ?, ?, 1)", user, name, day % 2 ? "400" : "620", ((day * 7) % 11 + 1) * 1200);
  }
}
createServer().listen(Number(process.argv[3]), "127.0.0.1", () => console.log("ready"));
