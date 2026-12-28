import assert from "node:assert/strict";
import { test } from "node:test";
import { BEATS, captionOpacity, FILM_END, ramp, SCENES, type SceneId, spring } from "../src/story/timeline.ts";

const ids = Object.keys(SCENES) as SceneId[];

test("eased steps start at 0 and end at 1", () => {
  for (const ease of [ramp, spring]) {
    assert.equal(ease(-1, 0, 2), 0);
    assert.ok(Math.abs(ease(0, 0, 2)) < 1e-9);
    assert.equal(ease(2, 0, 2), 1);
    assert.equal(ease(9, 0, 2), 1);
  }
});

test("each scene reads fully at its rest, and no other caption shows there", () => {
  for (const id of ids) {
    const { rest } = SCENES[id];
    assert.equal(captionOpacity(id, rest), 1, id);
    for (const other of ids) if (other !== id) assert.equal(captionOpacity(other, rest), 0, `${other} at ${id}`);
  }
});

test("two captions never share the screen", () => {
  for (let s = 0; s <= FILM_END; s += 0.01) {
    assert.ok(ids.filter((id) => captionOpacity(id, s) > 0).length <= 1, `s = ${s.toFixed(2)}`);
  }
});

test("everything that moves has stopped where the story ends", () => {
  assert.equal(SCENES.download.rest, FILM_END);
  assert.ok(BEATS.finish[1] < FILM_END && BEATS.gather[1] < FILM_END);
});
