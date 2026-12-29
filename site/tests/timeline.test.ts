import assert from "node:assert/strict";
import { test } from "node:test";
import { BEATS, captionOpacity, FILM_END, ramp, SCENES, type SceneId, spring } from "../src/story/timeline.ts";
import { flightOf, lettersOf, typedOf } from "../src/story/typing.ts";
import { KEPT } from "../src/story/words.ts";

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

test("the window is open and empty, with its caption, before the first word comes", () => {
  const [start] = BEATS.type;
  assert.ok(BEATS.window[1] < start);
  assert.ok(captionOpacity("type", start + 0.1) === 1);
  assert.equal(flightOf(0, start), 0);
});

test("the words are typed one after the other, letter by letter", () => {
  for (let s = BEATS.type[0]; s <= BEATS.settle[0] + 0.05; s += 0.002) {
    const typing = KEPT.filter((_, j) => typedOf(j, s) > 0 && typedOf(j, s) < 1);
    assert.ok(typing.length <= 1, `s = ${s.toFixed(3)}`);
    KEPT.forEach((_, j) => assert.ok(j === 0 || typedOf(j, s) === 0 || typedOf(j - 1, s) === 1, `word ${j}`));
  }
  assert.equal(typedOf(KEPT.length - 1, BEATS.settle[0]), 1, "all is typed before the window moves");
  for (const count of [1, 3, 7]) assert.equal(lettersOf(typedOf(0, BEATS.settle[0]), count), count);
});

test("mail, chat and notes stand still for a third of a screen and more", () => {
  const mail = BEATS.chat[0] - BEATS.window[1];
  const chat = BEATS.notes[0] - BEATS.chat[1];
  const notes = BEATS.wrap[0] - BEATS.notes[1];
  for (const [name, length] of Object.entries({ mail, chat, notes })) assert.ok(length >= 0.35, `${name}: ${length}`);
});
