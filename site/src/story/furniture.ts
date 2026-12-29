// What a window is furnished with: its title, the box with the cursor, and four coloured parts that
// are fields in the mail, bubbles in the chat and tabs in the notes.
import type { Apps, AppWindow, Label } from "./apps.ts";
import { PART } from "./apps.ts";
import type { Geometry } from "./geometry.ts";
import { blendRect, type Colour, mixColour, Shape } from "./shape.ts";
import { BEATS, clamp01, lerp, progress, ramp, spring } from "./timeline.ts";
import type { Rect } from "./types.ts";
import { appAt, type WindowNow } from "./window-now.ts";

const DOTS = ["tone-mint", "tone-spring", "tone-lavender"] as const;
/** By their place in `PART`. */
const PARTS = ["tone-orange", "tone-lavender", "tone-mint", "tone-sky"] as const;

/** Stretches a box out of a drop at its left end. */
function grow(rect: Rect, k: number): void {
  const [w, h] = [rect.w, rect.h * Math.min(1, clamp01(k) * 1.8)];
  rect.w = lerp(Math.min(h, w), w, Math.max(0, (k - 0.25) / 0.75));
  rect.y += (rect.h - h) / 2;
  rect.h = h;
}

export class Furniture {
  private readonly rule: Shape;
  private readonly title: Shape;
  private readonly dots: Shape[];
  private readonly field: Shape;
  private readonly parts: Shape[];
  private readonly labels: Shape[];
  private readonly rect: Rect = { x: 0, y: 0, w: 0, h: 0 };
  private readonly paper: readonly [Colour, Colour];

  constructor(parent: SVGElement, white: Colour, butter: Colour) {
    this.paper = [white, butter];
    this.field = new Shape("rect", parent, "ink");
    this.rule = new Shape("path", parent, "ink line");
    this.title = new Shape("text", parent, "word title");
    this.dots = DOTS.map((tone) => new Shape("rect", parent, `ink ${tone}`));
    this.parts = PARTS.map((tone) => new Shape("rect", parent, `ink ${tone}`));
    this.labels = PARTS.map(() => new Shape("text", parent, "label"));
  }

  /** How much of piece `i` is out: they pop up one after the other and go back in together. */
  private out(s: number, i: number): number {
    const start = BEATS.window[1] - 0.13 + i * 0.012;
    return spring(s, start, start + 0.18, 0.9) * (1 - ramp(s, BEATS.wrap[0], BEATS.wrap[0] + 0.16));
  }

  render(g: Geometry, now: WindowNow, s: number): void {
    const visible = s > BEATS.window[0] && s < BEATS.screen[0];
    for (const shape of [this.field, this.rule, ...this.dots, ...this.parts]) shape.show(visible);
    this.title.show(visible);
    if (!visible) {
      for (const label of this.labels) label.show(false);
      return;
    }
    this.drawBar(g, now, s);
    this.drawField(g, now, s);
    PARTS.forEach((_, i) => this.drawPart(g, now, s, i));
  }

  /** The bar of the window: three dots, a line, and a name that flips over when the app changes. */
  private drawBar({ apps, pen }: Geometry, { frame }: WindowNow, s: number): void {
    const { bar, windows } = apps;
    const y = frame.y + bar;
    const drawn = clamp01(this.out(s, 0));
    this.rule.show(drawn > 0).set("d", `M${frame.x.toFixed(1)} ${y.toFixed(1)}H${(frame.x + frame.w * drawn).toFixed(1)}`).set("stroke-width", pen);
    const dot = bar * 0.3;
    this.dots.forEach((shape, i) => {
      const size = dot * Math.max(0, this.out(s, i));
      const x = frame.x + bar * 0.5 + dot / 2 + i * dot * 1.55;
      shape.rect({ x: x - size / 2, y: y - (bar + size) / 2, w: size, h: size }, size / 2, Math.min(pen, size * 0.4));
    });
    const [chat, notes] = [progress(s, ...BEATS.chat), progress(s, ...BEATS.notes)];
    const flip = Math.abs(Math.cos(Math.PI * (notes > 0 ? notes : chat))) * clamp01(this.out(s, 3));
    const size = bar * 0.42;
    this.title.text(windows[appAt(s)]?.title ?? "").set("font-size", size).set("dy", size * 0.35).show(flip > 0.02);
    this.title.put(frame.x + frame.w / 2, y - bar / 2, 0, 1, flip);
  }

  private drawField({ pen }: Geometry, now: WindowNow, s: number): void {
    Object.assign(this.rect, now.field);
    if (s < BEATS.chat[0]) grow(this.rect, this.out(s, 4));
    this.field.rect(this.rect, now.corner, Math.min(pen, this.rect.h)).set("fill", mixColour(...this.paper, now.paper));
  }

  /** Part `i` on its way through the three apps, with what is written on it. */
  private drawPart({ apps, pen }: Geometry, now: WindowNow, s: number, i: number): void {
    const { rect } = this;
    const [first, second, third] = apps.windows;
    Object.assign(rect, first?.parts[i]);
    if (second) blendRect(rect, second.parts[i] ?? rect, this.turned(1, s, i));
    if (third) blendRect(rect, third.parts[i] ?? rect, this.turned(2, s, i));
    rect.y -= now.lift;
    grow(rect, this.out(s, 5 + i));
    this.parts[i]?.rect(rect, rect.h / 2, Math.min(pen, rect.h)).show(rect.h > 0.5);
    this.write(apps, s, i);
  }

  /** The button to send comes down beside the box once the sentence has made room, and leaves
   * first. The rest is quick to clear the way too. */
  private turned(app: 1 | 2, s: number, i: number): number {
    const [start, end] = app === 1 ? BEATS.chat : BEATS.notes;
    const long = end - start;
    if (app === 1) return spring(s, start + long * (i === PART.action ? 0.45 : 0.2), end + long * 0.12 + i * 0.008, 0.6);
    return spring(s, start + i * 0.005, end - long * (i === PART.action ? 0.4 : 0.1), 0.6);
  }

  private write({ windows, bar }: Apps, s: number, i: number): void {
    const { rect } = this;
    const app = appAt(s);
    const label = this.labels[i];
    const starts = [BEATS.window[1] + 0.06, BEATS.chat[1] - 0.02, BEATS.notes[1] - 0.02];
    const ends = [BEATS.chat[0], BEATS.notes[0], BEATS.wrap[0]];
    const [start = 0, end = 0] = [starts[app], ends[app]];
    const shown = ramp(s, start, start + 0.06) * (1 - ramp(s, end, end + 0.04));
    const { text, centred = false }: Label = labelOf(windows[app], i);
    label?.show(shown > 0);
    if (shown <= 0) return;
    // One letter fills its round button. A text keeps clear of the round ends of its pill.
    const size = text.length === 1 ? rect.h * 0.62 : Math.min(rect.h * 0.5, bar * 0.42, rect.w / (text.length * 0.56 + 1.9));
    label?.text(text).set("font-size", size).set("dy", size * 0.35).set("text-anchor", centred ? "middle" : "start");
    label?.put(centred ? rect.x + rect.w / 2 : rect.x + rect.h * 0.55, rect.y + rect.h / 2, 0, 1, shown);
  }
}

const labelOf = (app: AppWindow | undefined, i: number): Label => app?.labels[i] ?? { text: "" };
