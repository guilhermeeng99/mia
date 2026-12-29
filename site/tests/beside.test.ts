// Which captions stand beside their drawing, and how wide they are there, is decided in the CSS. A
// caption without a width takes the whole line and leaves its drawing the size of a stamp.
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { test } from "node:test";
import { freeSpace } from "../src/story/page.ts";
import { SCENES } from "../src/story/timeline.ts";
import { HEADER } from "./boxes.ts";

const css = readFileSync(new URL("../src/story.css", import.meta.url), "utf8");

/** One part of a media query, for the few that story.css uses. Any other is not about the size. */
function holds(part: string, width: number, height: number): boolean {
  const [, side, sign, px] = /\((width|height) (>=|<) (\d+)px\)/.exec(part) ?? [];
  if (side) return ((side === "width" ? width : height) >= Number(px)) === (sign === ">=");
  const [, w, h] = /\(min-aspect-ratio: (\d+)\/(\d+)\)/.exec(part) ?? [];
  return w !== undefined && width / height >= Number(w) / Number(h);
}

/** The rules of every media block that applies to a window. */
function* rulesAt(width: number, height: number): Generator<{ selector: string; body: string }> {
  for (const [, query = "", block = ""] of css.matchAll(/@media ([^{]+)\{((?:[^{}]*\{[^{}]*\})*)/g)) {
    if (!query.split(",").some((any) => any.split(" and ").every((part) => holds(part, width, height)))) continue;
    for (const [, selector = "", body = ""] of block.matchAll(/([^{}]+)\{([^{}]*)\}/g)) yield { selector, body };
  }
}

/** The scenes a selector names, or all of them when it names none. */
function scenesIn(selector: string): string[] {
  const named = [...selector.matchAll(/data-scene="(\w+)"/g)].map(([, id = ""]) => id);
  return named.length > 0 ? named : Object.keys(SCENES);
}

test("a caption beside its drawing leaves it almost half of the window", () => {
  for (const [width, height] of [[640, 360], [667, 331], [667, 375], [699, 393], [700, 393], [844, 390], [1024, 768], [1440, 900]] as const) {
    const beside = new Set<string>();
    const shares = new Map<string, number>();
    for (const { selector, body } of rulesAt(width, height)) {
      if (body.includes("--room: 0px")) for (const id of scenesIn(selector)) beside.add(id);
      const [, share] = /[^-]width: calc\((\d+)vw - var\(--gutter\)\)/.exec(body) ?? [];
      if (share) for (const id of scenesIn(selector)) shares.set(id, Number(share) / 100);
    }
    assert.ok(beside.size >= 3, `${width}x${height}: the queries still match`);
    for (const id of beside) {
      const [name, share] = [`${id} at ${width}x${height}`, shares.get(id)];
      assert.ok(share, `${name}: its caption has no width`);
      const gutter = Math.min(80, Math.max(20, width * 0.05));
      const caption = { x: gutter, y: HEADER, w: width * share - gutter, h: height - HEADER - 16 };
      const room = freeSpace(width, height, HEADER, caption);
      assert.ok(room.x > caption.x + caption.w && room.w >= width * 0.45, `${name}: ${room.w.toFixed(0)} px left`);
    }
  }
});
