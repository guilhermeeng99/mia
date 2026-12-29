// The one thing the product does is type words, so in the story every word can be read.
import assert from "node:assert/strict";
import { test } from "node:test";
import { SCENES } from "../src/story/timeline.ts";
import { boxFor, SIZES } from "./boxes.ts";
import { drawn, type Mark } from "./paper.ts";

/** A point of the page as seen from the middle of a mark, along its own axes. */
function from(mark: Mark, x: number, y: number): [number, number] {
  const [dx, dy, cos, sin] = [x - mark.x, y - mark.y, Math.cos(mark.angle), Math.sin(mark.angle)];
  return [dx * cos + dy * sin, dy * cos - dx * sin];
}

/** How deep a point is inside a rounded box: positive inside, negative outside. */
function depth(box: Mark, x: number, y: number): number {
  const [px, py] = from(box, x, y).map(Math.abs) as [number, number];
  const [qx, qy] = [px - box.w / 2 + box.r, py - box.h / 2 + box.r];
  return box.r - Math.hypot(Math.max(qx, 0), Math.max(qy, 0)) - Math.min(Math.max(qx, qy), 0);
}

/** Points all over a word, closer together than an outline is thick. */
function* inkOf({ x, y, w, h, angle }: Mark): Generator<[number, number]> {
  const step = Math.max(2, h / 16);
  const [cos, sin] = [Math.cos(angle), Math.sin(angle)];
  const [nx, ny] = [Math.ceil(w / step), Math.ceil(h / step)];
  for (let i = 0; i <= nx; i += 1) {
    for (let j = 0; j <= ny; j += 1) {
      const [dx, dy] = [(i / nx - 0.5) * w, (j / ny - 0.5) * h];
      yield [x + dx * cos - dy * sin, y + dx * sin + dy * cos];
    }
  }
}

/** What is wrong with a word: covered by something in front, or crossed by an edge behind it. */
function troubleWith(word: Mark, at: number, marks: readonly Mark[]): string | undefined {
  const near = marks.filter((other) => other !== word && Math.hypot(other.x - word.x, other.y - word.y) < (other.w + other.h + word.w + word.h) / 2);
  for (const [x, y] of inkOf(word)) {
    const front = near.filter((other) => marks.indexOf(other) > at);
    for (const other of front) {
      if (other.text === "" && depth(other, x, y) > -other.stroke / 2) return "is covered";
      if (other.text !== "" && depth(other, x, y) > 0) return `sits on "${other.text}"`;
    }
    // Going back from the word, the first shape that fills this point hides everything behind it.
    for (let i = at - 1; i >= 0; i -= 1) {
      const other = marks[i];
      if (!other || other.text !== "" || !near.includes(other)) continue;
      const inside = depth(other, x, y);
      if (Math.abs(inside) < other.stroke / 2) return "is crossed by an outline";
      if (inside > 0) break;
    }
  }
  return undefined;
}

for (const scene of ["speak", "type"] as const) {
  const [start, , , end] = SCENES[scene].window;
  for (const [width, height] of SIZES) {
    test(`${scene}: no word is crossed or covered while its caption shows, at ${width}x${height}`, () => {
      const paint = drawn(boxFor(width, height));
      for (let s = start; s <= end; s += 0.01) {
        const marks = paint(s);
        marks.forEach((mark, at) => {
          if (mark.text === "") return;
          const trouble = troubleWith(mark, at, marks);
          assert.equal(trouble, undefined, `s = ${s.toFixed(2)}: "${mark.text}" ${trouble}`);
        });
      }
    });
  }
}
