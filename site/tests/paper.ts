// Draws the story without a browser and reads the drawing back: every visible word and every shape
// with an outline, in the order they are painted. Only what `Drawing` asks of a page is here.
import { Drawing } from "../src/story/drawing.ts";
import type { Box } from "../src/story/geometry.ts";
import { buildGeometry } from "../src/story/geometry.ts";
import { stillAt } from "../src/story/moment.ts";
import type { Point } from "../src/story/types.ts";
import { KEPT, WORDS } from "../src/story/words.ts";

class Fake {
  readonly attrs = new Map<string, string>();
  readonly tag: string;
  readonly children: Fake[] = [];
  parent: Fake | undefined;
  textContent = "";
  constructor(tag: string) {
    this.tag = tag;
  }
  setAttribute(name: string, value: string): void {
    this.attrs.set(name, value);
  }
  append(child: Fake): void {
    this.insertBefore(child, null);
  }
  insertBefore(child: Fake, next: Fake | null): void {
    const siblings = child.parent?.children;
    siblings?.splice(siblings.indexOf(child), 1);
    child.parent = this;
    this.children.splice(next ? this.children.indexOf(next) : this.children.length, 0, child);
  }
  number(name: string): number {
    return Number(this.attrs.get(name) ?? 0);
  }
}

/** A word or a shape on the page: a box around `at`, turned by `angle`. */
export interface Mark extends Point {
  text: string;
  /** The classes of a shape, nothing for words. */
  kind: string;
  w: number;
  h: number;
  angle: number;
  /** Corner radius and thickness of the outline, 0 for words. */
  r: number;
  stroke: number;
}

/** About as wide as the bold letters of the page. */
export const widthOf = (text: string) => text.length * 0.58;
/** Small texts are whole phrases, with more spaces and narrow letters in them. */
const phraseOf = (text: string) => text.length * 0.5;
/** Around the middle of a line, how far its letters go up and down, and the air at their sides. */
const INK = { up: 0.38, down: 0.38, side: 0.01 };

const TRANSFORM = /translate\((\S+) (\S+)\)(?: rotate\((\S+)\))? scale\((\S+) (\S+)\)/;

function transformOf(el: Fake) {
  const [, x, y, angle, sx, sy] = (TRANSFORM.exec(el.attrs.get("transform") ?? "") ?? []).map(Number);
  return { x: x ?? 0, y: y ?? 0, angle: ((angle || 0) * Math.PI) / 180, sx: sx ?? 1, sy: sy ?? 1 };
}

/** A text, or two when the cursor has opened a gap in it. */
function wordsFrom(el: Fake): Mark[] {
  const { x, y, angle, sx, sy } = transformOf(el);
  const size = el.number("font-size");
  if (size * sy < 5 || el.textContent === "") return [];
  const gaps = (el.attrs.get("dx") ?? "0").split(" ").map(Number);
  const [cut, gap] = [gaps.length - 1, (gaps.at(-1) ?? 0) * (gaps.length > 1 ? 1 : 0)];
  const [first, second] = [el.textContent.slice(0, cut || undefined), cut ? el.textContent.slice(cut) : ""];
  const style = `${el.attrs.get("class")} ${el.attrs.get("text-anchor")}`;
  const across = style.includes("word") ? widthOf : phraseOf;
  const whole = across(el.textContent) * size + gap;
  const start = style.includes("word-end") ? -whole : style.includes("start") ? 0 : -whole / 2;
  const part = (text: string, from: number): Mark => {
    const middle = (from + (across(text) * size) / 2) * sx;
    const [w, h] = [(across(text) - INK.side * 2) * size * sx, (INK.up + INK.down) * size * sy];
    return { text, kind: "", x: x + Math.cos(angle) * middle, y: y + Math.sin(angle) * middle, w, h, angle, r: 0, stroke: 0 };
  };
  return second ? [part(first, start), part(second, start + across(first) * size + gap)] : [part(first, start)];
}

function shapeFrom(el: Fake): Mark | undefined {
  const { x, y, angle } = transformOf(el);
  const [w, h, stroke] = [el.number("width"), el.number("height"), el.number("stroke-width")];
  if (w < 1 || h < 1 || stroke < 0.5) return undefined;
  const [cx, cy] = [el.number("x") + w / 2, el.number("y") + h / 2];
  const place = { x: x + cx * Math.cos(angle) - cy * Math.sin(angle), y: y + cx * Math.sin(angle) + cy * Math.cos(angle) };
  return { text: "", kind: el.attrs.get("class") ?? "", ...place, w, h, angle, r: el.number("rx"), stroke };
}

function read(el: Fake, out: Mark[]): Mark[] {
  if (el.attrs.get("visibility") === "hidden") return out;
  if (el.tag === "text") out.push(...wordsFrom(el));
  const shape = el.tag === "rect" ? shapeFrom(el) : undefined;
  if (shape) out.push(shape);
  for (const child of el.children) read(child, out);
  return out;
}

/** The story at a window size: ask for any moment and get what is painted, from back to front. */
export function drawn(box: Box): (s: number) => Mark[] {
  const page = { createElementNS: (_: string, tag: string) => new Fake(tag), documentElement: undefined };
  Object.assign(globalThis, { document: page, getComputedStyle: () => ({ getPropertyValue: () => "#ffffff" }) });
  const svg = new Fake("svg");
  const drawing = new Drawing(svg as unknown as SVGSVGElement);
  const clean = KEPT.map((i) => WORDS[i]?.clean ?? "");
  const letters = clean.map((word) => Array.from({ length: word.length + 1 }, (_, n) => widthOf(word.slice(0, n))));
  drawing.resize(buildGeometry(box), { firstRest: widthOf("an"), heard: box.heard, typed: box.typed, letters });
  return (s) => {
    drawing.render(stillAt(s));
    return read(svg, []);
  };
}
