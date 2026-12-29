// The whole picture, as one SVG. The same class draws the film and each still screen.
import { Desk } from "./desk.ts";
import { Furniture } from "./furniture.ts";
import type { Geometry } from "./geometry.ts";
import type { Moment } from "./moment.ts";
import type { WordMetrics } from "./lettering.ts";
import { Pills } from "./pills.ts";
import { type Colour, readColour } from "./shape.ts";
import { systemOf } from "./system.ts";
import { BEATS, progress } from "./timeline.ts";
import type { Pose } from "./types.ts";
import { WindowNow } from "./window-now.ts";
import { type Fill, KEPT } from "./words.ts";

const FILLS: readonly Fill[] = ["sky", "lemon", "spring", "lavender", "mint", "orange", "white", "butter"];

function readFills(): Record<Fill, Colour> {
  const css = getComputedStyle(document.documentElement);
  const entries = FILLS.map((name) => [name, readColour(css.getPropertyValue(`--film-${name}`))] as const);
  return Object.fromEntries(entries) as Record<Fill, Colour>;
}

/** The default hotkey is not the same everywhere, so the key shows the visitor's own. */
const firstKeyName = () => (systemOf(navigator.platform) === "mac" ? "Option" : "Ctrl");

export class Drawing {
  private readonly desk: Desk;
  private readonly furniture: Furniture;
  private readonly pills: Pills;
  private readonly window = new WindowNow();
  private readonly shake: Pose = { x: 0, y: 0, w: 0, h: 0, a: 0 };
  private geometry: Geometry | undefined;

  private metrics: WordMetrics = { firstRest: 0, heard: [], typed: [], letters: [] };

  constructor(svg: SVGSVGElement) {
    const fills = readFills();
    this.desk = new Desk(svg, { ink: [0, 0, 0], lavender: fills.lavender, white: fills.white, butter: fills.butter }, firstKeyName());
    this.furniture = new Furniture(svg, fills.white, fills.butter);
    this.pills = new Pills(svg, this.desk.behind, fills);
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
    this.window.update(geometry, s);
    this.desk.render(geometry, moment, this.window, shake);
    this.furniture.render(geometry, this.window, s);
    this.pills.render({ g: geometry, m: moment, metrics: this.metrics, window: this.window, mic: this.desk.mic, shake });
  }
}
