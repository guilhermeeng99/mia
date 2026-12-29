// The spoken words: bars of a sound wave, then pills, then plain text at a cursor, then pills again.
import type { Geometry } from "./geometry.ts";
import { placed } from "./geometry.ts";
import { Lettering, type WordMetrics } from "./lettering.ts";
import { CAPSULE, type Placement } from "./logo.ts";
import type { Moment } from "./moment.ts";
import { blendPose, blendRect, type Colour, mixColour, Shape } from "./shape.ts";
import { BEATS, lerp, progress, ramp, spring } from "./timeline.ts";
import type { Point, Pose, Rect } from "./types.ts";
import { flightOf, lettersOf, typedOf } from "./typing.ts";
import type { WindowNow } from "./window-now.ts";
import { DROPPED, type Fill, FIRST, KEPT, MARK, WORDS } from "./words.ts";

/**
 * The pill on the line, in font sizes. `edge` is where its cut side stands after the last letter that
 * is out, so neither that side nor the cursor ever touches a letter.
 */
const SLOT = { pad: 0.11, edge: 0.05, height: 1.3, drop: 0.06, corner: 0.28, cut: 0.07 };
/** How much further along the letters still in the pill stand, so they are in the middle of it. */
const GAP = SLOT.pad + SLOT.edge / 2;
/** From the last letter to the cursor. */
const CURSOR = 0.11;
/** The last word shares an edge with its mark, right between the two. */
const GLUED = 0.055;
/** How far a word hops on its way back to the capsule, in heights of the laptop's screen. */
const HOP = 0.1;

interface Pill {
  /** Place in `WORDS`, and among the kept words or the dropped ones. */
  index: number;
  kept: number;
  dropped: number;
  colour: Colour;
  shape: Shape;
  letters: Lettering;
  /** What moves with the pill, so a pill that passes in front hides the word behind it. */
  group: SVGElement;
  behind: boolean;
}

/** Everything a pill needs to know to find its place. */
interface Now {
  g: Geometry;
  m: Moment;
  metrics: WordMetrics;
  window: WindowNow;
  mic: Placement;
  shake: Point;
}

const nowhere = (): Pose => ({ x: 0, y: 0, w: 0, h: 0, a: 0 });

export class Pills {
  private readonly pills: Pill[];
  private readonly caret: Shape;
  private readonly front: SVGElement;
  /** Behind the microphone, for a pill that has not cleared it yet. */
  private readonly back: SVGElement;
  private readonly pose = nowhere();
  private readonly side = nowhere();
  private readonly slot = nowhere();
  private readonly room: Rect = { x: 0, y: 0, w: 0, h: 0 };
  /** The laptop's screen, which in the end shrinks into the capsule, and how much of its size is left. */
  private readonly screen: Rect = { x: 0, y: 0, w: 0, h: 0 };
  private screenSize = 1;
  private readonly at: Point = { x: 0, y: 0 };

  private readonly colours: Record<Fill, Colour>;

  constructor(parent: SVGElement, back: SVGElement, colours: Record<Fill, Colour>) {
    this.colours = colours;
    this.back = back;
    this.front = new Shape("g", parent).el;
    // The words that fall pass in front of everything.
    this.pills = [...KEPT, ...DROPPED].map((index) => this.build(index));
    this.caret = new Shape("rect", parent, "caret");
  }

  private build(index: number): Pill {
    const colour = this.colours[WORDS[index]?.fill ?? "white"];
    const group = new Shape("g", this.front).el;
    const shape = new Shape("rect", group, "ink pill");
    const place = { index, kept: KEPT.indexOf(index), dropped: DROPPED.indexOf(index) };
    return { ...place, colour, shape, letters: new Lettering(group, index), group, behind: false };
  }

  setFont(size: number): void {
    for (const { letters } of this.pills) letters.setFont(size);
  }

  render(now: Now): void {
    this.placeScreen(now);
    for (const pill of this.pills) this.draw(pill, now);
    this.drawCaret(now);
  }

  private placeScreen({ g, m: { s } }: Now): void {
    const { screen } = this;
    Object.assign(screen, g.screen);
    this.screenSize = 1;
    if (s <= BEATS.finish[0]) return;
    blendRect(screen, placed(CAPSULE, g.finish), ramp(s, ...BEATS.finish));
    this.screenSize = Math.min(screen.w / g.screen.w, screen.h / g.screen.h);
  }

  private draw(pill: Pill, now: Now): void {
    const { g, m } = now;
    const { s } = m;
    const { pose } = this;
    const left = ramp(s, ...this.step(BEATS.emit, pill.index));
    const gone = pill.kept >= 0 ? this.gathered(pill.kept, s) : progress(s, ...BEATS.fall);
    const visible = left > 0 && gone < 1;
    const unwrapped = pill.kept >= 0 && typedOf(pill.kept, s) >= 1 && s <= BEATS.wrap[0];
    pill.shape.show(visible && !unwrapped);
    pill.letters.show(visible);
    if (!visible) return;
    this.speak(pill, now, left);
    if (pill.kept < 0) {
      if (gone > 0) g.fall.read(pill.dropped, gone, pose);
    } else {
      this.tidy(pill, g, s);
      this.toCursor(pill.kept, now);
      this.staysInside(pill.kept, now);
    }
    if (s < BEATS.fall[0]) this.bob(pill.index, g, m);
    this.paint(pill, g, s, left);
    this.write(pill, now);
  }

  /** Start and end of a beat that comes to one word after the other. */
  private step([start, delay, length]: readonly [number, number, number], i: number): [number, number] {
    return [start + delay * i, start + delay * i + length];
  }

  /** From the capsule to a bar of the wave, and from a bar to a pill. */
  private speak(pill: Pill, { g, m, mic }: Now, left: number): void {
    const { pose } = this;
    const { index } = pill;
    const [bar, sunk, heard] = [g.bars[index], g.sunk[index], g.heard[index]];
    if (!bar || !sunk || !heard) return;
    const from = placed(CAPSULE, mic);
    Object.assign(pose, { x: from.x + from.w / 2, y: from.y + from.h / 2, w: from.w, h: from.h, a: 0 });
    blendPose(pose, bar, left);
    this.layer(pill, left < 1 && this.touches(from));
    blendPose(pose, sunk, ramp(m.s, BEATS.sink[0] + index * 0.006, BEATS.sink[1] + index * 0.006));
    const open = progress(m.s, ...this.step(BEATS.open, index));
    const wave = left * (1 - open);
    pose.h *= 1 + wave * (0.18 * Math.sin(m.s * 7 + index * 0.95) + m.life * 0.16 * Math.sin(m.time * 7 + index * 1.15));
    // It shrinks to a drop first and stretches after, so it never swells into a big ball.
    const height = lerp(pose.h, heard.h, ramp(open, 0, 0.5));
    const width = lerp(pose.w, heard.w, spring(open, 0.38, 1, 1.1));
    // Sideways first: it comes up right under its place, clear of the word that is already there.
    const y = lerp(pose.y, heard.y, ramp(open, 0.06, 0.86));
    blendPose(pose, heard, ramp(open, 0, 0.6));
    Object.assign(pose, { y, w: width, h: height });
  }

  private touches({ x, y, w, h }: Rect): boolean {
    const { pose } = this;
    return Math.abs(pose.x - x - w / 2) < (pose.w + w) / 2 && Math.abs(pose.y - y - h / 2) < (pose.h + h) / 2;
  }

  /** A word comes out from behind the microphone, then takes its place among the others again. */
  private layer(pill: Pill, behind: boolean): void {
    if (behind === pill.behind) return;
    pill.behind = behind;
    if (behind) {
      this.back.append(pill.group);
      return;
    }
    const next = this.pills.slice(this.pills.indexOf(pill) + 1).find((other) => !other.behind);
    this.front.insertBefore(pill.group, next?.group ?? null);
  }

  /** While the words are being said they never quite hold still. */
  private bob(index: number, g: Geometry, { s, time, life }: Moment): void {
    const free = ramp(s, ...this.step(BEATS.open, index)) * (1 - ramp(s, BEATS.fall[0] - 0.3, BEATS.fall[0]));
    this.pose.y += Math.sin(time * 2.6 + index * 0.9) * g.fonts.heard * 0.1 * life * free;
  }

  /** The gaps close, the mark shrinks, and the sentence goes to wait under the window. */
  private tidy({ index, kept }: Pill, g: Geometry, s: number): void {
    const { pose, side } = this;
    const [clean, queued] = [g.clean[kept], g.apps.queue.poses[kept]];
    if (!clean || !queued) return;
    g.fall.read(DROPPED.length + kept, progress(s, ...BEATS.fall), side);
    pose.y += side.y;
    if (index === MARK) pose.w = lerp(pose.w, pose.h, spring(s, ...BEATS.mark, 0.8));
    blendPose(pose, clean, spring(s, BEATS.close[0] + kept * 0.012, BEATS.close[1] + kept * 0.012, 0.9));
    if (index === FIRST) pose.y -= Math.sin(Math.PI * progress(s, ...BEATS.capital)) * g.fonts.clean * 0.35;
    // It gets small before it moves, so the words have room to pass each other.
    const down = this.queued(kept, s);
    const { w, h } = pose;
    blendPose(pose, queued, ramp(down, 0.1, 1));
    pose.w = lerp(w, queued.w, ramp(down, 0, 0.6));
    pose.h = lerp(h, queued.h, ramp(down, 0, 0.6));
  }

  private queued = (kept: number, s: number) => progress(s, ...this.step(BEATS.wait, KEPT.length - 1 - kept));

  /**
   * The tight pill around word `j` on its line. Until the word is typed, the pill starts at the cursor
   * and holds the word that much further along.
   */
  private slotOf(j: number, { m, window, metrics }: Now, out: Pose): void {
    const { font } = window;
    const done = typedOf(j, m.s) >= 1;
    const [before, after] = done
      ? [j === KEPT.length - 1 ? GLUED : SLOT.pad, j === KEPT.length - 2 ? GLUED : SLOT.pad]
      : [-SLOT.edge, SLOT.pad * 2];
    window.word(j, out);
    // A little low, because a "g" reaches further down than a "C" reaches up.
    out.y += SLOT.drop * font;
    out.x += ((after - before) / 2) * font;
    out.w = ((metrics.typed[j] ?? 0) + before + after) * font;
    out.h = SLOT.height * font;
    out.a = 0;
  }

  /**
   * The pill comes up to the cursor from below, where nothing is typed yet: it is over its place on
   * the line before it reaches that height. There the letters come out of it one by one.
   */
  private toCursor(j: number, now: Now): void {
    const { pose, slot } = this;
    const flight = flightOf(j, now.m.s);
    if (flight <= 0) return;
    this.slotOf(j, now, slot);
    const [along, up] = [ramp(flight, 0, 0.74), ramp(flight, 0, 1)];
    Object.assign(pose, { x: lerp(pose.x, slot.x, along), w: lerp(pose.w, slot.w, along) });
    Object.assign(pose, { y: lerp(pose.y, slot.y, up), h: lerp(pose.h, slot.h, along) });
    const typed = typedOf(j, now.m.s);
    if (typed <= 0 || typed >= 1) return;
    const right = pose.x + pose.w / 2;
    const edge = this.edgeOf(j, typed, now);
    pose.x = (edge + right) / 2;
    pose.w = right - edge;
  }

  /** Where the pill around word `j` starts once part of the word is typed. */
  private edgeOf(j: number, typed: number, { window, metrics }: Now): number {
    const letters = metrics.letters[j] ?? [];
    const out = letters[lettersOf(typed, letters.length - 1)] ?? 0;
    window.word(j, this.at);
    return this.at.x + (out + SLOT.edge - (metrics.typed[j] ?? 0) / 2) * window.font;
  }

  /** The window becomes the screen, and carries the word along to its new place in it. */
  private carry(kept: number, { g, m: { s }, window: { frame } }: Now, ready: Pose): void {
    const { pose, room } = this;
    Object.assign(room, frame);
    blendRect(room, g.screen, ramp(s, ...BEATS.screen));
    const k = ramp(this.inside(kept, s), 0.2, 1);
    const [x, y] = [(pose.x - frame.x) / frame.w, (pose.y - frame.y) / frame.h];
    pose.x = room.x + room.w * lerp(x, (ready.x - g.screen.x) / g.screen.w, k);
    pose.y = room.y + room.h * lerp(y, (ready.y - g.screen.y) / g.screen.h, k);
    pose.w = lerp(pose.w, ready.w, this.backInside(kept, s));
    pose.h = lerp(pose.h, ready.h, this.backInside(kept, s));
  }

  /** In its pill again, the word flies around the computer. */
  private staysInside(kept: number, now: Now): void {
    const { pose } = this;
    const { g, m: { s }, shake } = now;
    const ready = g.ready[kept];
    if (!ready || s < BEATS.screen[0]) return;
    this.carry(kept, now, ready);
    if (s >= BEATS.bounce[0]) {
      g.tumble.read(kept, progress(s, ...BEATS.bounce), pose);
      pose.x += shake.x;
      pose.y += shake.y;
    }
    if (s > BEATS.gather[0]) this.goHome(kept, g, s);
  }

  /** The screen shrinks into the capsule with the words in it: each one goes to the middle of the
   * screen, wherever that is by then, so its edge never reaches a word. */
  private goHome(kept: number, g: Geometry, s: number): void {
    const { pose, screen } = this;
    const k = this.gathered(kept, s);
    pose.x = screen.x + screen.w * lerp((pose.x - g.screen.x) / g.screen.w, 0.5, k);
    pose.y = screen.y + screen.h * (lerp((pose.y - g.screen.y) / g.screen.h, 0.5, k) - Math.sin(Math.PI * k) * HOP);
    pose.w *= this.sizeLeft(kept, s);
    pose.h *= this.sizeLeft(kept, s);
  }

  /** A word shrinks on its own, and with the screen around it. */
  private sizeLeft = (kept: number, s: number) => (1 - this.gathered(kept, s)) * this.screenSize;

  /** How far a word, in its pill again, has gone up to its place in the screen, line after line. */
  private inside = (kept: number, s: number) => progress(s, ...this.step(BEATS.inside, kept));

  /** Its size is there sooner, so the words have room to pass each other. */
  private backInside = (kept: number, s: number) => ramp(this.inside(kept, s), 0, 0.6);

  /** How far a word has gone back into the capsule. */
  private gathered = (kept: number, s: number) => ramp(s, BEATS.gather[0] + kept * 0.03, BEATS.gather[1] + kept * 0.03);

  /** 1 while a pill has the square corners it needs on the line. */
  private squared = (kept: number, s: number) => (kept < 0 ? 0 : ramp(flightOf(kept, s), 0, 0.74) * (1 - this.backInside(kept, s)));

  private paint({ shape, colour, kept }: Pill, g: Geometry, s: number, left: number): void {
    const { x, y, w, h, a } = this.pose;
    const { lavender, white } = this.colours;
    const round = Math.min(w, h) / 2;
    // While the cursor cuts through a pill its corners are sharp, or they would clip a letter.
    const sharp = kept >= 0 && typedOf(kept, s) < 1 ? ramp(flightOf(kept, s), 0.8, 1) : 0;
    const corner = (h * lerp(SLOT.corner, SLOT.cut, sharp)) / SLOT.height;
    const radius = lerp(round, Math.min(round, corner), this.squared(kept, s));
    // Once typed, the pill comes back as ink that soaks through behind the word.
    const inked = kept >= 0 && typedOf(kept, s) >= 1 ? ramp(s, ...this.step(BEATS.wrap, kept)) : 1;
    const size = kept >= 0 ? this.sizeLeft(kept, s) * inked : 1;
    shape.rect({ x: -w / 2, y: -h / 2, w, h }, radius, g.pen * size).put(x, y, a);
    shape.set("fill", inked < 1 ? mixColour(this.colours.butter, colour, inked) : mixColour(lavender, colour, ramp(left, 0.1, 0.8)));
  }

  /** The words: in their pill, on the line at the cursor, and in their pill again. */
  private write(pill: Pill, now: Now): void {
    const { pose, side } = this;
    const { g, m: { s }, metrics } = now;
    const { kept, index } = pill;
    side.x = pose.x;
    side.y = pose.y;
    side.a = pose.a;
    side.w = ramp(progress(s, ...this.step(BEATS.open, index)), 0.3, 0.85);
    if (kept >= 0) {
      const { heard, clean } = g.fonts;
      side.w *= lerp(lerp(1, clean / heard, ramp(s, ...BEATS.close)), g.apps.queue.font / heard, ramp(this.queued(kept, s), 0, 0.6));
      this.onLine(kept, now);
    }
    const passed = this.passed(kept, s, metrics);
    pill.letters.write({ s, at: side, pill: pose, font: g.fonts.heard, metrics, passed, gap: GAP });
  }

  /** The size and the place of a word from the moment it leaves for the cursor. */
  private onLine(kept: number, { g, m: { s }, window }: Now): void {
    const { side, slot } = this;
    const flight = flightOf(kept, s);
    if (flight <= 0) return;
    const along = ramp(flight, 0, 0.74);
    const inPill = this.backInside(kept, s);
    const size = lerp(window.font, g.fonts.kept, inPill) * this.sizeLeft(kept, s);
    side.w = lerp(side.w, size / g.fonts.heard, along);
    window.word(kept, this.at);
    if (flight >= 1 && s < BEATS.screen[0]) {
      side.x = this.at.x;
      side.y = this.at.y;
    } else {
      // On the line a word is a hair off the middle of its pill.
      if (typedOf(kept, s) >= 1) side.x += (this.at.x - slot.x) * (1 - inPill);
      side.y += (this.at.y - slot.y) * along * (1 - inPill);
    }
  }

  /** How many letters of a word the cursor has passed, or -1 when it is not at the word. */
  private passed(kept: number, s: number, { letters }: WordMetrics): number {
    if (kept < 0 || flightOf(kept, s) < 1) return -1;
    const count = (letters[kept]?.length ?? 1) - 1;
    const passed = lettersOf(typedOf(kept, s), count);
    return passed < count ? passed : -1;
  }

  private drawCaret(now: Now): void {
    const { m: { s, time, life }, window } = now;
    const shown = s > BEATS.window[1] + 0.02 && s < BEATS.wrap[0];
    const busy = KEPT.some((_, j) => typedOf(j, s) > 0 && typedOf(j, s) < 1);
    this.caret.show(shown && (busy || life < 0.3 || Math.sin(time * 5) > -0.35));
    if (!shown) return;
    const { x, y } = this.cursorAt(now);
    // As tall as the pill it goes through, so it covers that whole edge.
    const [w, h] = [Math.max(3, window.font * 0.075), window.font * SLOT.height + now.g.pen];
    this.caret.rect({ x: x - w / 2, y: y + SLOT.drop * window.font - h / 2, w, h }, w / 2, 0);
  }

  /** After the last letter that is out, or already at the place of the word that is coming. */
  private cursorAt(now: Now): Point {
    const { at } = this;
    const { s } = now.m;
    let j = KEPT.length - 1;
    while (j > 0 && typedOf(j - 1, s) < 1) j -= 1;
    const typed = typedOf(j, s);
    const edge = this.edgeOf(j, typed, now);
    now.window.word(j, at);
    at.x = typed < 1 ? edge : at.x + ((now.metrics.typed[j] ?? 0) / 2 + CURSOR) * now.window.font;
    return at;
  }
}
