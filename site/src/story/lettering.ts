// The letters of one word: how "can" gets its capital, how "question mark" turns into its sign, and
// the gap that opens where the cursor is.
import { pillWidth } from "./rows.ts";
import { Shape } from "./shape.ts";
import { BEATS, clamp01, lerp, progress, ramp, spring } from "./timeline.ts";
import type { Pose } from "./types.ts";
import { FIRST, WORDS } from "./words.ts";

export interface WordMetrics {
  /** Width at font size 1 of the letters the first word keeps when it gets its capital. */
  firstRest: number;
  heard: readonly number[];
  typed: readonly number[];
  /** For each typed word, how wide its first 0, 1, 2… letters are. */
  letters: readonly (readonly number[])[];
}

/** One word at one moment of the story. */
export interface Setting {
  s: number;
  /** The middle of the word, its tilt, and in `w` how much larger it is than `font`. */
  at: Pose;
  /** The pill around it. */
  pill: Pose;
  font: number;
  metrics: WordMetrics;
  /** How many letters the cursor has passed, or -1 when it is not at this word. */
  passed: number;
  /** How much further along the letters after the cursor stand, in font sizes. */
  gap: number;
}

/** Opens `gap` in a text after its first `count` letters. */
const dxAt = (count: number, gap: number) => (count > 0 ? `${"0 ".repeat(count)}${gap.toFixed(2)}` : "0");

export class Lettering {
  private readonly index: number;
  /** As heard and, when it changes, as typed. */
  private readonly heard: Shape;
  private readonly typed: Shape | undefined;
  /** "can" and "Can" share everything but their first letter. */
  private readonly rest: Shape | undefined;

  constructor(parent: SVGElement, index: number) {
    this.index = index;
    const { raw = "", clean = raw } = WORDS[index] ?? {};
    const first = index === FIRST;
    const text = (letters: string) => new Shape("text", parent, first ? "word word-end" : "word").text(letters);
    this.heard = text(first ? raw.slice(0, 1) : raw);
    this.typed = clean === raw ? undefined : text(first ? clean.slice(0, 1) : clean);
    this.rest = first ? text(raw.slice(1)) : undefined;
  }

  setFont(size: number): void {
    for (const text of [this.heard, this.typed, this.rest]) text?.set("font-size", size).set("dy", size * 0.33);
  }

  show(visible: boolean): void {
    for (const text of [this.heard, this.typed, this.rest]) text?.show(visible);
  }

  write(setting: Setting): void {
    if (this.rest) this.capital(this.rest, setting);
    else if (this.typed) this.sign(this.typed, setting);
    else this.plain(setting);
  }

  private plain({ at: { x, y, w: size, a }, font, passed, gap }: Setting): void {
    const room = gap * font;
    // Room between two letters also moves the middle of the word.
    const shift = passed > 0 ? room / 2 : passed === 0 ? room : 0;
    this.heard.set("dx", dxAt(passed, room)).put(x + shift * size, y, a, size);
  }

  /** "question mark" is squeezed by its pill until only the sign is left. */
  private sign(typed: Shape, { s, at: { x, y, w: size, a }, pill, font, metrics, passed, gap }: Setting): void {
    const k = progress(s, ...BEATS.mark);
    const full = pillWidth(metrics.heard[this.index] ?? 0, font);
    const squeeze = clamp01((pill.w - pill.h * 0.7) / (full - pill.h * 0.7));
    this.heard.show(k < 0.5).put(x, y, a, size * (k > 0 ? squeeze : 1));
    typed.show(k >= 0.5).put(x + (passed < 0 ? 0 : gap * font * size), y, a, size * spring(k, 0.5, 1, 2));
  }

  /** "c" grows until it is a "C". They are the same shape, so the change does not show. */
  private capital(rest: Shape, { s, at: { x, y, w: size, a }, font, metrics, passed, gap }: Setting): void {
    const k = progress(s, ...BEATS.capital);
    const width = lerp(metrics.heard[FIRST] ?? 0, metrics.typed[0] ?? 0, ramp(k, 0, 1));
    const right = (width / 2) * font * size;
    const joint = right - metrics.firstRest * font * size;
    const [cos, sin, room] = [Math.cos(a), Math.sin(a), gap * font];
    rest.set("dx", dxAt(passed - 1, room)).put(x + cos * right + (passed < 0 ? 0 : room * size), y + sin * right, a, size);
    this.heard.show(k < 0.4).put(x + cos * joint, y + sin * joint, a, size * lerp(1, 1.2, ramp(k, 0, 0.4)));
    const first = x + cos * joint + (passed === 0 ? room * size : 0);
    this.typed?.show(k >= 0.4).put(first, y + sin * joint, a, size * lerp(0.88, 1, spring(k, 0.4, 1, 6)));
  }
}
