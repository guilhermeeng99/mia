// The window the sentence is typed in, at one moment of the story: a pure function of the scroll.
import type { AppWindow } from "./apps.ts";
import type { Geometry } from "./geometry.ts";
import { blendRect } from "./shape.ts";
import { BEATS, lerp, ramp } from "./timeline.ts";
import type { Point, Rect } from "./types.ts";
import { KEPT, MARK } from "./words.ts";

/** The mark steps away from its word to let the edges of their pills in between, in font sizes. */
const APART = 0.08;

export type AppIndex = 0 | 1 | 2;

/** How the sentence and its box go from one app to the next. The boxes and the words use the
 * same step, so an edge can never overtake a word. */
export const turnOf = (app: 1 | 2, s: number) => {
  const [start, end] = app === 1 ? BEATS.chat : BEATS.notes;
  return ramp(s, start, end);
};

export class WindowNow {
  readonly frame: Rect = { x: 0, y: 0, w: 0, h: 0 };
  readonly field: Rect = { x: 0, y: 0, w: 0, h: 0 };
  corner = 0;
  font = 0;
  /** 0 a white box, 1 the yellow page of a note. */
  paper = 0;
  /** Room that opens before the mark when the pills come back, in px. */
  private apart = 0;
  /** How far the window still stands above its place, in px. */
  lift = 0;
  private turns: readonly [number, number] = [0, 0];
  private windows: readonly AppWindow[] = [];

  update({ apps }: Geometry, s: number): void {
    const [first, second, third] = apps.windows;
    if (!first || !second || !third) return;
    this.windows = apps.windows;
    this.turns = [turnOf(1, s), turnOf(2, s)];
    this.lift = apps.lift * (1 - ramp(s, ...BEATS.settle));
    Object.assign(this.frame, first.frame);
    Object.assign(this.field, first.field);
    [second, third].forEach((next, i) => {
      blendRect(this.frame, next.frame, this.turns[i] ?? 0);
      blendRect(this.field, next.field, this.turns[i] ?? 0);
    });
    this.frame.y -= this.lift;
    this.field.y -= this.lift;
    // In the end the page of the note rises until it is the whole window.
    blendRect(this.field, this.frame, ramp(s, BEATS.wrap[0], BEATS.screen[0]));
    this.corner = this.blend((app) => app.corner);
    this.font = this.blend((app) => app.font);
    this.paper = this.turns[1];
    this.apart = APART * this.font * ramp(s, BEATS.wrap[0], BEATS.wrap[0] + 0.08);
  }

  /** Where the middle of kept word `j` is on its line. */
  word(j: number, out: Point): void {
    out.x = this.blend((app) => app.words[j]?.x ?? 0) + (KEPT[j] === MARK ? this.apart : 0);
    out.y = this.blend((app) => app.words[j]?.y ?? 0) - this.lift;
  }

  private blend(read: (app: AppWindow) => number): number {
    const [first, second, third] = this.windows;
    if (!first || !second || !third) return 0;
    return lerp(lerp(read(first), read(second), this.turns[0]), read(third), this.turns[1]);
  }
}

/** The app that is open, or on its way in, at `s`. */
export function appAt(s: number): AppIndex {
  const middle = ([start, end]: readonly [number, number]) => (start + end) / 2;
  if (s < middle(BEATS.chat)) return 0;
  return s < middle(BEATS.notes) ? 1 : 2;
}

