import { test } from "node:test";
import assert from "node:assert/strict";
import {
  DEFAULT_SETUP,
  measured,
  moved,
  partSeconds,
  problemOf,
  requestOf,
  toggled,
  totalSeconds,
  trimmed,
  type MontagePart,
} from "../../src/components/clips/montage/montage.ts";

const part = (name: string, seconds: number | null, start = 0, end: number | null = null): MontagePart => ({
  path: `/clips/${name}.mp4`,
  name,
  seconds,
  start,
  end,
});

test("clips keep the order they were clicked in and a second click takes one out", () => {
  const picked = ["b", "a", "c"].reduce(toggled, [] as string[]);
  assert.deepEqual(picked, ["b", "a", "c"]);
  assert.deepEqual(toggled(picked, "a"), ["b", "c"]);
});

test("no more than fifty clips can be picked", () => {
  const many = Array.from({ length: 60 }, (_, index) => String(index)).reduce(toggled, [] as string[]);
  assert.equal(many.length, 50);
});

test("moving past an end stops there and changes nothing else", () => {
  assert.deepEqual(moved(["a", "b", "c"], 0, 2), ["b", "c", "a"]);
  assert.deepEqual(moved(["a", "b", "c"], 2, -4), ["c", "a", "b"]);
  const same = ["a", "b"];
  assert.equal(moved(same, 1, 5), same);
  assert.equal(moved(same, -1, 0), same);
});

test("a crossfade shortens the montage the way the engine does", () => {
  const parts = [part("a", 4), part("b", 4), part("c", 1)];
  assert.equal(totalSeconds(parts, { ...DEFAULT_SETUP, transition: "cut" }), 9);
  assert.equal(totalSeconds(parts, { ...DEFAULT_SETUP, transition: "dip" }), 9);
  assert.equal(totalSeconds(parts, { ...DEFAULT_SETUP, transition: "crossfade", transitionSeconds: 1 }), 7.5);
});

test("a part keeps at least half a second and forgets an end at the end", () => {
  const clip = part("a", 10);
  assert.equal(trimmed(clip, "start", 99).start, 9.5);
  assert.equal(trimmed({ ...clip, start: 3 }, "end", 0).end, 3.5);
  assert.equal(trimmed(clip, "end", 10).end, null);
  assert.equal(partSeconds(trimmed(trimmed(clip, "start", 2), "end", 6)), 4);
  assert.equal(trimmed(part("short", 0.3), "start", 1).start, 0);
});

test("only a clip of unknown length takes the measured one", () => {
  assert.equal(measured(part("a", null), 7).seconds, 7);
  assert.equal(measured(part("a", null), Number.NaN).seconds, null);
  assert.equal(measured(part("a", 5), 7).seconds, 5);
});

test("what stops a montage is named, a missing clip first", () => {
  const two = [part("a", 5), part("b", 5)];
  assert.equal(problemOf(two, 0, 10), null);
  assert.equal(problemOf(two, 1, 10), "missing");
  assert.equal(problemOf(two.slice(1), 0, 5), "few");
  assert.equal(problemOf(Array(51).fill(two[0]), 0, 255), "many");
  assert.equal(problemOf(two, 0, 1801), "long");
});

test("the request names only what was cut", () => {
  const request = requestOf([part("a", 5), part("b", 9, 1, 4)], { ...DEFAULT_SETUP, megabytes: 10 });
  assert.deepEqual(request.parts, [
    { path: "/clips/a.mp4", startSeconds: null, endSeconds: null },
    { path: "/clips/b.mp4", startSeconds: 1, endSeconds: 4 },
  ]);
  assert.equal(request.maxBytes, 10_000_000);
});
