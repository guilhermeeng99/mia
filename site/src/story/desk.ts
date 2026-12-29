// The parts of the logo and everything they turn into: two keys, the microphone, a window, a laptop.
import type { Desk as DeskPlace, Geometry } from "./geometry.ts";
import { placed } from "./geometry.ts";
import {
  BASE,
  CAPSULE,
  CRADLE,
  cradlePath,
  KEY_FROM_A,
  KEY_FROM_M,
  keyOutline,
  LETTER_A,
  LETTER_M,
  LOGO_STROKE,
  morphPath,
  type Placement,
} from "./logo.ts";
import { type Moment, voiceAt } from "./moment.ts";
import { blendRect, type Colour, mixColour, Shape } from "./shape.ts";
import { BEATS, clamp01, lerp, ramp, spring } from "./timeline.ts";
import type { Point, Rect } from "./types.ts";
import type { WindowNow } from "./window-now.ts";

export interface Paint {
  ink: Colour;
  lavender: Colour;
  white: Colour;
  butter: Colour;
}

interface Key {
  name: "left" | "right";
  skirt: Shape;
  face: Shape;
  label: Shape;
}

/** A letter is close enough to a key to carry a name. */
const LABEL_AT = 0.9;
/** The boxes of the two letters, in logo units. */
const BOX = { left: { x: 75.75, y: 177.75, w: 140.5, h: 163.5 }, right: { x: 323.5, y: 177, w: 110.5, h: 164.25 } };

const between = (a: number, b: number, k: number) => lerp(a, b, k);

export class Desk {
  private readonly keys: Key[];
  private readonly standLine: Shape;
  private readonly stand: Shape;
  private readonly base: Shape;
  private readonly capsule: Shape;
  /** Between the stand and the capsule: a word comes out of there. */
  readonly behind: SVGElement;
  /** Where the microphone is now. */
  readonly mic: Placement = { x: 0, y: 0, k: 1 };
  private readonly box: Rect = { x: 0, y: 0, w: 0, h: 0 };

  private readonly paint: Paint;

  constructor(parent: SVGElement, paint: Paint, firstKey: string) {
    this.paint = paint;
    this.keys = (["left", "right"] as const).map((name) => {
      const tone = name === "left" ? "tone-mint" : "tone-orange";
      return {
        name,
        skirt: new Shape("path", parent, `ink ${tone}`),
        face: new Shape("path", parent, `ink ${tone}`),
        label: new Shape("text", parent, "word key-label").text(name === "left" ? firstKey : "Space"),
      };
    });
    this.standLine = new Shape("path", parent, "stand-line");
    this.stand = new Shape("path", parent, "stand");
    this.base = new Shape("rect", parent, "ink tone-butter");
    this.behind = new Shape("g", parent).el;
    this.capsule = new Shape("rect", parent, "ink capsule");
  }

  render(g: Geometry, m: Moment, window: WindowNow, shake: Point): void {
    this.placeMic(g, m.s);
    const stroke = this.strokeAt(g, m.s);
    for (const key of this.keys) this.drawKey(key, g, m, stroke);
    this.drawStand(g, m.s, stroke);
    this.drawBase(g, m.s, stroke, window.frame, shake);
    this.drawCapsule(g, m, stroke, window.frame, shake);
  }

  /** Where the microphone stands: in the logo, between the keys, tucked away, and in the logo again. */
  private placeMic(g: Geometry, s: number): void {
    const { mic } = this;
    const back = s >= BEATS.finish[0];
    Object.assign(mic, back ? g.finish : g.hero);
    if (back) return;
    for (const [to, k] of [
      [g.hold.mic, ramp(s, ...BEATS.keys)],
      [g.speak.mic, ramp(s, ...BEATS.tuck)],
      [g.away.mic, ramp(s, ...BEATS.leave)],
    ] as const) {
      mic.x = between(mic.x, to.x, k);
      mic.y = between(mic.y, to.y, k);
      mic.k = between(mic.k, to.k, k);
    }
  }

  private strokeAt(g: Geometry, s: number): number {
    if (s >= BEATS.finish[0]) return between(g.pen, LOGO_STROKE * g.finish.k, ramp(s, ...BEATS.finish));
    const early = between(LOGO_STROKE * g.hero.k, g.hold.stroke, ramp(s, ...BEATS.keys));
    return between(early, g.pen, ramp(s, ...BEATS.tuck));
  }

  private drawKey({ name, skirt, face, label }: Key, g: Geometry, { s }: Moment, stroke: number): void {
    const back = s >= BEATS.finish[0];
    const key = back ? 1 - ramp(s, ...BEATS.finish) : ramp(s, ...BEATS.keys);
    const visible = s < BEATS.leave[1] || back;
    for (const shape of [skirt, face]) shape.show(visible);
    label.show(visible && key > LABEL_AT);
    if (!visible) return;
    const at: DeskPlace = this.deskAt(g, s);
    const pressed = ramp(s, ...BEATS.press) * (1 - spring(s, ...BEATS.release));
    const rect = { ...at[name], y: at[name].y + pressed * at.depth * 0.85 };
    const under = { ...rect, h: at[name].y + at[name].h + at.depth - rect.y };
    const [letter, stops] = name === "left" ? ([LETTER_M, KEY_FROM_M] as const) : ([LETTER_A, KEY_FROM_A] as const);
    const home = back ? g.finish : g.hero;
    skirt.set("d", morphPath(letter, home, keyOutline(under, at.radius, stops, letter), key)).set("stroke-width", stroke);
    face.set("d", morphPath(letter, home, keyOutline(rect, at.radius, stops, letter), key)).set("stroke-width", stroke);
    const size = Math.min(rect.h * 0.36, rect.w * 0.225);
    label.set("font-size", size).set("dy", size * 0.36);
    // The shape is still on its way from the letter, so its name goes where the shape is.
    const from = placed(BOX[name], home);
    label.put(lerp(from.x + from.w / 2, rect.x + rect.w / 2, key), lerp(from.y + from.h / 2, rect.y + rect.h / 2, key), 0, spring(key, LABEL_AT, 1, 1));
  }

  private readonly place: DeskPlace = {
    left: { x: 0, y: 0, w: 0, h: 0 },
    right: { x: 0, y: 0, w: 0, h: 0 },
    mic: this.mic,
    depth: 0,
    radius: 0,
    stroke: 0,
  };

  /** Where the keys are: in the middle, tucked at the bottom, or gone below the screen. */
  private deskAt(g: Geometry, s: number): DeskPlace {
    const { place } = this;
    const [tuck, leave] = [ramp(s, ...BEATS.tuck), s >= BEATS.finish[0] ? 1 : ramp(s, ...BEATS.leave)];
    for (const side of ["left", "right"] as const) {
      Object.assign(place[side], g.hold[side]);
      blendRect(place[side], g.speak[side], tuck);
      blendRect(place[side], g.away[side], leave);
    }
    place.depth = between(g.hold.depth, g.speak.depth, tuck);
    place.radius = between(g.hold.radius, g.speak.radius, tuck);
    return place;
  }

  private drawStand(g: Geometry, s: number, stroke: number): void {
    const back = s >= BEATS.finish[0];
    const visible = s < BEATS.leave[1] || back;
    const open = back ? ramp(s, BEATS.finish[0] + 0.25, BEATS.finish[1]) : 1;
    const { x, y, k } = this.mic;
    for (const [shape, width] of [
      [this.standLine, CRADLE.inner + (2 * stroke) / k],
      [this.stand, CRADLE.inner],
    ] as const) {
      shape.show(visible && open > 0);
      if (visible) shape.set("d", cradlePath(open)).set("stroke-width", width).put(x, y, 0, k);
    }
  }

  private drawBase(g: Geometry, s: number, stroke: number, frame: Rect, shake: Point): void {
    const { box } = this;
    const visible = s < BEATS.leave[1] || s >= BEATS.screen[0];
    this.base.show(visible);
    if (!visible) return;
    if (s < BEATS.leave[1]) {
      Object.assign(box, placed(BASE, this.mic));
    } else {
      const rise = 1 - spring(s, BEATS.screen[0] + 0.1, BEATS.screen[1] + 0.05, 0.25);
      Object.assign(box, g.deck);
      // It comes up under the screen, which may still be on its way, and never behind it.
      const bottom = between(frame.y + frame.h - g.screen.y - g.screen.h, 0, ramp(s, ...BEATS.screen));
      box.y += Math.max(bottom, rise * (g.height - g.deck.y + g.deck.h)) + shake.y;
      box.x += shake.x;
      blendRect(box, placed(BASE, g.finish), ramp(s, ...BEATS.finish));
    }
    this.base.rect(box, box.h / 2, stroke);
  }

  /** The capsule rises and falls with the voice; its foot stays in the stand. */
  private lift({ s, time, life, energy, intro }: Moment): number {
    const listening = ramp(s, ...BEATS.press) * (1 - ramp(s, ...BEATS.release));
    const calm = Math.max(1 - ramp(s, 0.5, 1.1), listening * 1.5, ramp(s, BEATS.finish[1] - 0.1, BEATS.finish[1]));
    const drop = s < 0.2 ? (1 - spring(intro, 0, 1, 2)) * 26 : 0;
    const height = voiceAt(time) * life * calm * 15 + energy * life * calm * 14;
    return Math.max(-8, height + drop) * this.mic.k;
  }

  private drawCapsule(g: Geometry, m: Moment, stroke: number, frame: Rect, shake: Point): void {
    const { s } = m;
    const { box } = this;
    Object.assign(box, placed(CAPSULE, this.mic));
    const [wide, screen, home] = [spring(s, BEATS.window[0] + 0.15, BEATS.window[1], 0.7), ramp(s, ...BEATS.screen), ramp(s, ...BEATS.finish)];
    let [radius, line] = [box.w / 2, stroke];
    if (s > BEATS.leave[1]) {
      const rise = ramp(s, BEATS.window[0], BEATS.window[0] + 0.32);
      const start = placed(CAPSULE, g.speak.mic);
      Object.assign(box, start);
      box.y = between(g.height + stroke, frame.y + frame.h / 2 - start.h / 2, rise);
      box.x = between(start.x, frame.x + frame.w / 2 - start.w / 2, rise);
      blendRect(box, frame, wide);
      blendRect(box, g.screen, screen);
      box.x += shake.x;
      box.y += shake.y;
      blendRect(box, placed(CAPSULE, g.finish), home);
      radius = between(between(start.w / 2, g.apps.radius, clamp01(wide)), (CAPSULE.w / 2) * g.finish.k, home);
      line = between(between(g.pen, g.pen * 2.2, screen), LOGO_STROKE * g.finish.k, home);
    }
    const lift = this.lift(m);
    if (s < BEATS.leave[1] || home >= 1) {
      box.y -= lift;
      box.h += lift;
    }
    this.capsule.rect(box, radius, line).set("fill", this.capsuleFill(s, home));
  }

  private capsuleFill(s: number, home: number): string {
    const { paint } = this;
    const white = s > BEATS.leave[1] ? clamp01(ramp(s, BEATS.window[0] + 0.3, BEATS.window[1]) - ramp(s, BEATS.finish[0] + 0.2, BEATS.finish[1])) : 0;
    // It takes over the yellow page of the note, which turns white on the way to the computer.
    const page = s >= BEATS.screen[0] && home <= 0 ? 1 - ramp(s, BEATS.screen[0], BEATS.screen[1]) : 0;
    return page > 0 ? mixColour(paint.white, paint.butter, page) : mixColour(paint.lavender, paint.white, white);
  }
}
