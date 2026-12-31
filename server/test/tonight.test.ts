// The same cases as `hydra-core/src/tonight.rs`.

import "./env.ts";
import assert from "node:assert/strict";
import { test } from "node:test";
import { judge, type Candidate } from "../src/tonight.ts";

const game = (status: string | null, played: number, left: number | null, idle: number | null): Candidate => ({ status, played, left, idle, favorite: false });
const best = (games: Candidate[], hours: number) => {
  const [first] = games.flatMap((one, index) => ((found) => (found ? [{ index, ...found }] : []))(judge(one, hours))).sort((a, b) => b.score - a.score);
  return [first!.index, first!.reason];
};

test("the end of a story comes first", () => {
  const games = [game("playing", 20, 40, 1), game("playing", 9, 1.5, 12), game("todo", 0, 3, null)];
  assert.deepEqual(best(games, 2), [1, "finish"]);
  assert.deepEqual(best(games, 0.5), [1, "nearly"]);
});
test("what is done with is never offered", () => {
  for (const status of ["finished", "abandoned"]) assert.equal(judge(game(status, 9, null, 1), 4), null);
});
test("a long game is begun with time ahead", () => {
  const [long, short] = [game("todo", 0, 90, null), game("todo", 0, 3, null)];
  assert.ok(judge(long, 4)!.score > judge(long, 0.5)!.score);
  assert.deepEqual(best([long, short], 4), [1, "oneSitting"]);
});
test("a game left aside can come back", () => {
  assert.equal(judge(game(null, 12, null, 200), 1)!.reason, "back");
  assert.equal(judge(game(null, 12, null, 3), 1)!.reason, "going");
  assert.equal(judge(game("playing", 60, 0, 1), 1)!.reason, "again");
});
