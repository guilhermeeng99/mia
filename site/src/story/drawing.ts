// The whole picture, as one SVG. The same class draws the film and each still screen.
import { Desk } from "./desk.ts";
import type { Geometry } from "./geometry.ts";
import type { Moment } from "./moment.ts";
import { type WordMetrics, Pills } from "./pills.ts";
import { type Colour, readColour, Shape } from "./shape.ts";
import { BEATS, progress, ramp, SCENES } from "./timeline.ts";
import type { Pose } from "./types.ts";
import { type Fill, KEPT } from "./words.ts";

const FILLS: readonly Fill[] = ["sky", "lemon", "spring", "lavender", "mint", "orange", "white"];

function readFills(): Record<Fill, Colour> {
  const css = getComputedStyle(document.documentElement);
  const entries = FILLS.map((name) => [name, readColour(css.getPropertyValue(`--film-${name}`))] as const);
  return Object.fromEntries(entries) as Record<Fill, Colour>;
}

/** The default hotkey is not the same everywhere, so the key shows the visitor's own. */
const firstKeyName = () => (/mac/i.test(navigator.platform) ? "Option" : "Ctrl");

export class Drawing {
  private readonly desk: Desk;
  private readonly rule: Shape;
  private readonly title: Shape;
  private readonly pills: Pills;
  private readonly labels: Shape[];
  private readonly shake: Pose = { x: 0, y: 0, w: 0, h: 0, a: 0 };
  private geometry: Geometry | undefined;

  private metrics: WordMetrics = { firstRest: 0, heard: [], typed: [] };

  constructor(svg: SVGSVGElement) {
    const fills = readFills();
    this.desk = new Desk(svg, { ink: [0, 0, 0], lavender: fills.lavender, white: fills.white }, firstKeyName());
    this.rule = new Shape("path", svg, "ink line");
    this.title = new Shape("text", svg, "word title");
    this.pills = new Pills(svg, fills);
    this.labels = Array.from({ length: 4 }, () => new Shape("text", svg, "label"));
  }

  resize(geometry: Geometry, metrics: WordMetrics): void {
    this.geometry = geometry;
    this.metrics = metrics;
    this.pills.setFont(geometry.fonts.heard);
  }

  render(moment: Moment): void {
    const { geometry, shake } = this;
    if (!geometry) return;
    const { s } = moment;
    shake.x = 0;
    shake.y = 0;
    const bouncing = s >= BEATS.bounce[0] && s < BEATS.gather[1];
    if (bouncing) geometry.tumble.read(KEPT.length, progress(s, ...BEATS.bounce), shake);
    this.desk.render(geometry, moment, shake);
    this.drawTitle(geometry, s);
    this.pills.render(geometry, moment, this.metrics, shake);
    this.drawLabels(geometry, s);
  }

  /** The bar of the window: a line, and a name that flips over like a sign when the app changes. */
  private drawTitle({ apps, pen }: Geometry, s: number): void {
    const { frame, bar, windows } = apps;
    const shown = ramp(s, BEATS.window[1] - 0.05, BEATS.window[1] + 0.2) * (1 - ramp(s, BEATS.wrap[0], BEATS.wrap[0] + 0.12));
    this.rule.show(shown > 0);
    this.title.show(shown > 0.4);
    if (shown <= 0) return;
    const y = frame.y + bar;
    this.rule.set("d", `M${frame.x} ${y}H${(frame.x + frame.w * shown).toFixed(1)}`).set("stroke-width", pen);
    const [chat, notes] = [progress(s, ...BEATS.chat), progress(s, ...BEATS.notes)];
    const app = chat < 0.5 ? 0 : notes < 0.5 ? 1 : 2;
    const flip = Math.abs(Math.cos(Math.PI * (notes > 0 ? notes : chat)));
    const size = bar * 0.4;
    this.title.text(windows[app]?.title ?? "").set("font-size", size).set("dy", size * 0.35);
    this.title.put(frame.x + frame.w / 2, frame.y + bar / 2, 0, 1, flip * ramp(shown, 0.4, 1));
  }

  /** What is written on the parts of the window that is open, once its parts are in place. */
  private drawLabels({ apps }: Geometry, s: number): void {
    const ends = [BEATS.chat[0], BEATS.notes[0], BEATS.wrap[0]];
    const starts = [SCENES.type.rest - 0.1, BEATS.chat[1], BEATS.notes[1]];
    const app = s < BEATS.chat[1] ? 0 : s < BEATS.notes[1] ? 1 : 2;
    const [start = 0, end = 0] = [starts[app], ends[app]];
    const shown = ramp(s, start, start + 0.08) * (1 - ramp(s, end, end + 0.08));
    const open = apps.windows[app];
    this.labels.forEach((label, i) => {
      const { part = 0, text = "", centred = false } = open?.labels[i] ?? {};
      const at = open?.parts[part];
      label.show(shown > 0 && text !== "");
      if (!at || shown <= 0) return;
      const size = Math.min(at.h * 0.5, apps.bar * 0.36, at.w / (text.length * 0.56 + 1.9));
      const big = text.length === 1 ? 1.5 : 1;
      label.text(text).set("font-size", size * big).set("dy", size * big * 0.35).set("text-anchor", centred ? "middle" : "start");
      label.put(centred ? at.x : at.x - at.w / 2 + size * 1.1, at.y, 0, 1, shown);
    });
  }
}
