// The spoken words: bars of a sound wave, then pills, then the parts of a window, then pills again.
import type { Geometry } from "./geometry.ts";
import { placed } from "./geometry.ts";
import { CAPSULE } from "./logo.ts";
import type { Moment } from "./moment.ts";
import { blendPose, type Colour, mixColour, Shape } from "./shape.ts";
import { BEATS, clamp01, lerp, progress, ramp, spring } from "./timeline.ts";
import { pillWidth } from "./rows.ts";
import type { Point, Pose } from "./types.ts";
import { DROPPED, type Fill, FIRST, KEPT, MARK, WORDS } from "./words.ts";

/** The kept word whose pill becomes the box with the cursor: "meeting", the longest one. */
const FIELD = 4;

interface Pill {
  /** Place in `WORDS`, and among the kept words or the dropped ones. */
  index: number;
  kept: number;
  dropped: number;
  colour: Colour;
  shape: Shape;
  /** The word as heard and, when it changes, as typed. */
  word: Shape;
  typed: Shape | undefined;
  /** What moves with the pill, so a pill that passes in front hides the word behind it. */
  group: SVGElement;
}

export interface WordMetrics {
  /** Width at font size 1 of the letters the first word keeps when it gets its capital. */
  firstRest: number;
  heard: readonly number[];
  typed: readonly number[];
}

export class Pills {
  private readonly pills: Pill[];
  /** "can" and "Can" share everything but their first letter. */
  private readonly firstRest: Shape;
  private readonly caret: Shape;
  /** While the words are on the line they lie over every part of the window. */
  private readonly page: SVGElement;
  private onPage = false;
  private readonly pose: Pose = { x: 0, y: 0, w: 0, h: 0, a: 0 };
  private readonly side: Pose = { x: 0, y: 0, w: 0, h: 0, a: 0 };

  private readonly lavender: Colour;
  private readonly white: Colour;

  constructor(parent: SVGElement, colours: Record<Fill, Colour>) {
    this.lavender = colours.lavender;
    this.white = colours.white;
    // The field goes under the other parts, and the words that fall pass in front of everything.
    const order = [KEPT[FIELD] ?? 0, ...KEPT.filter((_, j) => j !== FIELD), ...DROPPED];
    this.pills = order.map((index) => this.build(parent, index, colours));
    this.page = new Shape("g", parent).el;
    const first = this.pills.find(({ index }) => index === FIRST)?.group ?? parent;
    this.firstRest = new Shape("text", first, "word word-end").text((WORDS[FIRST]?.raw ?? "").slice(1));
    this.caret = new Shape("rect", parent, "caret");
  }

  private build(parent: SVGElement, index: number, colours: Record<Fill, Colour>): Pill {
    const { raw, clean, fill } = WORDS[index] ?? { raw: "", clean: undefined, fill: "white" as const };
    const changes = clean !== undefined && clean !== raw;
    const cut = index === FIRST ? 1 : Infinity;
    const style = index === FIRST ? "word word-end" : "word";
    const group = new Shape("g", parent).el;
    const shape = new Shape("rect", group, "ink pill");
    const word = new Shape("text", group, style).text(raw.slice(0, cut));
    const typed = changes ? new Shape("text", group, style).text(clean.slice(0, cut)) : undefined;
    return { index, kept: KEPT.indexOf(index), dropped: DROPPED.indexOf(index), colour: colours[fill], shape, word, typed, group };
  }

  /** Lifts the words out of their pills when typing starts, and gives them back afterwards. */
  private turnPage(s: number): void {
    const wanted = s > BEATS.type[0] && s < BEATS.screen[0];
    if (wanted === this.onPage) return;
    this.onPage = wanted;
    for (const { kept, index, group, word, typed } of this.pills) {
      if (kept < 0) continue;
      const texts = [word, typed, index === FIRST ? this.firstRest : undefined];
      for (const text of texts) if (text) (wanted ? this.page : group).append(text.el);
    }
  }

  setFont(size: number): void {
    const texts = this.pills.flatMap(({ word, typed }) => (typed ? [word, typed] : [word]));
    for (const text of [...texts, this.firstRest]) text.set("font-size", size).set("dy", size * 0.33);
  }

  render(g: Geometry, m: Moment, metrics: WordMetrics, shake: Point): void {
    this.turnPage(m.s);
    for (const pill of this.pills) this.draw(pill, g, m, metrics, shake);
    this.drawCaret(g, m, metrics);
  }

  private draw(pill: Pill, g: Geometry, m: Moment, metrics: WordMetrics, shake: Point): void {
    const { s } = m;
    const { pose } = this;
    const left = ramp(s, ...this.step(BEATS.emit, pill.index));
    const gone = pill.kept >= 0 ? this.gathered(pill.kept, s) : progress(s, ...BEATS.fall);
    const visible = left > 0 && gone < 1;
    for (const shape of [pill.shape, pill.word, pill.typed]) shape?.show(visible);
    if (pill.index === FIRST) this.firstRest.show(visible);
    if (!visible) return;
    this.speak(pill, g, m, left);
    if (pill.kept < 0) {
      if (gone > 0) g.fall.read(pill.dropped, gone, pose);
    } else {
      this.tidy(pill, g, s);
      this.wait(pill.kept, g, s);
      this.becomePart(pill.kept, g, s);
      this.wrap(pill.kept, g, s, metrics);
      this.staysInside(pill.kept, g, s, shake);
    }
    if (s < BEATS.fall[0]) this.bob(pill.index, g, m);
    this.paint(pill, g, s, left);
    this.write(pill, g, s, metrics);
  }

  /** Start and end of a beat that comes to one word after the other. */
  private step([start, delay, length]: readonly [number, number, number], i: number): [number, number] {
    return [start + delay * i, start + delay * i + length];
  }

  /** From the capsule to a bar of the wave, and from a bar to a pill. */
  private speak({ index }: Pill, g: Geometry, m: Moment, left: number): void {
    const { pose } = this;
    const [bar, heard] = [g.bars[index], g.heard[index]];
    if (!bar || !heard) return;
    const from = placed(CAPSULE, g.speak.mic);
    Object.assign(pose, { x: from.x + from.w / 2, y: from.y + from.h / 2, w: from.w, h: from.h, a: 0 });
    blendPose(pose, bar, left);
    pose.y -= Math.sin(Math.PI * left) * bar.h * 0.2;
    const open = progress(m.s, ...this.step(BEATS.open, index));
    const wave = left * (1 - open);
    pose.h *= 1 + wave * (0.18 * Math.sin(m.s * 7 + index * 0.95) + m.life * 0.16 * Math.sin(m.time * 7 + index * 1.15));
    // It shrinks to a drop first and stretches after, so it never swells into a big ball.
    const height = lerp(pose.h, heard.h, ramp(open, 0, 0.5));
    const width = lerp(pose.w, heard.w, spring(open, 0.38, 1, 1.1));
    blendPose(pose, heard, ramp(open, 0, 0.8));
    pose.w = width;
    pose.h = height;
  }

  /** While the words are being said they never quite hold still. */
  private bob(index: number, g: Geometry, { s, time, life }: Moment): void {
    const free = ramp(s, ...this.step(BEATS.open, index)) * (1 - ramp(s, BEATS.fall[0] - 0.3, BEATS.fall[0]));
    this.pose.y += Math.sin(time * 2.6 + index * 0.9) * g.fonts.heard * 0.1 * life * free;
  }

  private tidy({ index, kept }: Pill, g: Geometry, s: number): void {
    const { pose, side } = this;
    const clean = g.clean[kept];
    if (!clean) return;
    g.fall.read(DROPPED.length + kept, progress(s, ...BEATS.fall), side);
    pose.y += side.y;
    if (index === MARK) pose.w = lerp(pose.w, pose.h, spring(s, ...BEATS.mark, 0.8));
    blendPose(pose, clean, spring(s, BEATS.close[0] + kept * 0.012, BEATS.close[1] + kept * 0.012, 0.9));
    if (index === FIRST) pose.y -= Math.sin(Math.PI * progress(s, ...BEATS.capital)) * g.fonts.clean * 0.35;
  }

  /** The window opens around the sentence. */
  private wait(kept: number, g: Geometry, s: number): void {
    const place = g.waiting[kept];
    if (place) blendPose(this.pose, place, ramp(s, BEATS.wait[0] + kept * 0.01, BEATS.wait[1] + kept * 0.01));
  }

  /** How far one part has gone from its place in one window to its place in the next. */
  private turned = ([start, end]: readonly [number, number], s: number, kept: number) => spring(s, start, end + kept * 0.01, 0.6);

  /** The word has left for the cursor, so its pill becomes a button, a bubble, a dot. */
  private becomePart(kept: number, g: Geometry, s: number): void {
    const [start] = this.step(BEATS.type, kept);
    const windows = g.apps.windows;
    const turns = [
      spring(s, start + 0.04, start + 0.4, 0.5),
      this.turned(BEATS.chat, s, kept),
      this.turned(BEATS.notes, s, kept),
    ];
    turns.forEach((k, i) => {
      const part = windows[i]?.parts[kept];
      if (part) blendPose(this.pose, part, k);
    });
  }

  /** The pill comes back around its word, right where it was typed. */
  private wrap(kept: number, g: Geometry, s: number, { typed }: WordMetrics): void {
    const { windows, style } = g.apps;
    const at = windows[2]?.text.words[kept];
    const k = ramp(s, ...this.step(BEATS.wrap, kept));
    if (!at || k <= 0) return;
    Object.assign(this.side, { x: at.x, y: at.y, w: ((typed[kept] ?? 0) + 0.24) * style.font, h: style.font * 1.3, a: 0 });
    blendPose(this.pose, this.side, k);
  }

  private staysInside(kept: number, g: Geometry, s: number, shake: Point): void {
    const { pose } = this;
    const ready = g.ready[kept];
    if (!ready || s < BEATS.screen[0]) return;
    blendPose(pose, ready, this.backInside(kept, s));
    if (s >= BEATS.bounce[0]) {
      g.tumble.read(kept, progress(s, ...BEATS.bounce), pose);
      pose.x += shake.x;
      pose.y += shake.y;
    }
    const home = placed(CAPSULE, g.finish);
    const k = this.gathered(kept, s);
    pose.x = lerp(pose.x, home.x + home.w / 2, k);
    pose.y = lerp(pose.y, home.y + home.h / 2, k) - Math.sin(Math.PI * k) * home.h * 0.25;
    pose.w *= 1 - k;
    pose.h *= 1 - k;
  }

  /** How far a word, in its pill again, has gone to its place in the screen. */
  private backInside = (kept: number, s: number) => ramp(s, BEATS.screen[0], BEATS.screen[1] - 0.05);

  /** How far a word has gone back into the capsule. */
  private gathered = (kept: number, s: number) => ramp(s, BEATS.gather[0] + kept * 0.03, BEATS.gather[1] + kept * 0.03);

  /** 1 while the pill is the box with the cursor. */
  private asField = (kept: number, s: number) =>
    kept === FIELD ? ramp(s, ...this.step(BEATS.type, kept)) * (1 - ramp(s, ...this.step(BEATS.wrap, kept))) : 0;

  private paint({ shape, colour, kept }: Pill, g: Geometry, s: number, left: number): void {
    const { x, y, w, h, a } = this.pose;
    const field = this.asField(kept, s);
    const size = kept >= 0 ? 1 - this.gathered(kept, s) : 1;
    const radius = lerp(Math.min(w, h) / 2, Math.min(h / 2, g.apps.style.font * 0.95), field);
    shape.rect({ x: -w / 2, y: -h / 2, w, h }, radius, g.pen * size).put(x, y, a);
    shape.set("fill", field > 0 ? mixColour(colour, this.white, field) : mixColour(this.lavender, colour, ramp(left, 0.1, 0.8)));
  }

  /** The words: in their pill, on the line at the cursor, and in their pill again. */
  private write(pill: Pill, g: Geometry, s: number, metrics: WordMetrics): void {
    const { pose, side } = this;
    const { kept, index } = pill;
    const opened = ramp(progress(s, ...this.step(BEATS.open, index)), 0.3, 0.85);
    side.x = pose.x;
    side.y = pose.y;
    side.a = pose.a;
    side.w = opened;
    if (kept >= 0) {
      const { heard, clean, waiting } = g.fonts;
      side.w = opened * lerp(lerp(1, clean / heard, ramp(s, ...BEATS.close)), waiting / heard, ramp(s, ...BEATS.wait));
      this.goToLine(kept, g, s);
    }
    this.letters(pill, g, s, metrics);
  }

  private goToLine(kept: number, g: Geometry, s: number): void {
    const { pose, side } = this;
    const to = ramp(s, ...this.step(BEATS.type, kept));
    if (to <= 0) return;
    const { windows, style } = g.apps;
    const line = { ...(windows[0]?.text.words[kept] ?? side) };
    // The text travels with the box it is in.
    for (const [k, app] of [[this.turned(BEATS.chat, s, FIELD), 1], [this.turned(BEATS.notes, s, FIELD), 2]] as const) {
      const next = windows[app]?.text.words[kept] ?? line;
      line.x = lerp(line.x, next.x, k);
      line.y = lerp(line.y, next.y, k);
    }
    // Once the pill is back around it, the word goes wherever the pill goes.
    const inPill = this.backInside(kept, s);
    const out = inPill > 0 ? 0 : to;
    side.x = lerp(pose.x, line.x, out);
    side.y = lerp(pose.y, line.y, out) - Math.sin(Math.PI * to) * g.fonts.waiting * 0.4;
    const size = lerp(style.font, g.fonts.kept, inPill) * (1 - this.gathered(kept, s));
    side.w = lerp(side.w, size / g.fonts.heard, to);
    side.a = pose.a * (1 - out);
  }

  private letters({ index, word, typed }: Pill, g: Geometry, s: number, metrics: WordMetrics): void {
    const { x, y, w: size, a } = this.side;
    if (index === FIRST) return this.capital(word, typed, g, s, metrics);
    if (!typed) {
      word.put(x, y, a, size);
      return;
    }
    // "question mark" is squeezed by its pill until only the sign is left.
    const k = progress(s, ...BEATS.mark);
    const full = pillWidth(metrics.heard[index] ?? 0, g.fonts.heard);
    const squeeze = clamp01((this.pose.w - this.pose.h * 0.7) / (full - this.pose.h * 0.7));
    word.show(k < 0.5).put(x, y, a, size * (k > 0 ? squeeze : 1));
    typed.show(k >= 0.5).put(x, y, a, size * spring(k, 0.5, 1, 2));
  }

  /** "c" grows until it is a "C". They are the same shape, so the change does not show. */
  private capital(small: Shape, big: Shape | undefined, g: Geometry, s: number, { firstRest, heard, typed }: WordMetrics): void {
    const { x, y, w: size, a } = this.side;
    const k = progress(s, ...BEATS.capital);
    const width = lerp(heard[FIRST] ?? 0, typed[0] ?? 0, ramp(k, 0, 1));
    const right = (width / 2) * g.fonts.heard * size;
    const joint = right - firstRest * g.fonts.heard * size;
    const [cos, sin] = [Math.cos(a), Math.sin(a)];
    this.firstRest.put(x + cos * right, y + sin * right, a, size);
    small.show(k < 0.4).put(x + cos * joint, y + sin * joint, a, size * lerp(1, 1.2, ramp(k, 0, 0.4)));
    big?.show(k >= 0.4).put(x + cos * joint, y + sin * joint, a, size * lerp(0.88, 1, spring(k, 0.4, 1, 6)));
  }

  private drawCaret(g: Geometry, { s, time, life }: Moment, { typed }: WordMetrics): void {
    const { windows, style } = g.apps;
    const shown = s > BEATS.type[0] - 0.05 && s < BEATS.wrap[0] + 0.08;
    const blink = life < 0.3 || Math.sin(time * 5) > -0.35;
    this.caret.show(shown && blink);
    if (!shown) return;
    const ends = (app: number, j: number): Point => {
      const at = windows[app]?.text.words[j] ?? { x: 0, y: 0 };
      return { x: at.x + ((typed[j] ?? 0) * style.font) / 2 + style.font * 0.12, y: at.y };
    };
    const first = windows[0]?.text.words[0] ?? { x: 0, y: 0 };
    const at = { x: first.x - ((typed[0] ?? 0) * style.font) / 2, y: first.y };
    KEPT.forEach((_, j) => {
      const k = ramp(s, ...this.step(BEATS.type, j));
      const next = ends(0, j);
      const sameLine = Math.abs(next.y - at.y) < 1;
      at.x = sameLine ? lerp(at.x, next.x, k) : k > 0.5 ? next.x : at.x;
      at.y = sameLine || k <= 0.5 ? at.y : next.y;
    });
    for (const [k, app] of [[this.turned(BEATS.chat, s, FIELD), 1], [this.turned(BEATS.notes, s, FIELD), 2]] as const) {
      const next = ends(app, KEPT.length - 1);
      at.x = lerp(at.x, next.x, k);
      at.y = lerp(at.y, next.y, k);
    }
    const [w, h] = [Math.max(3, style.font * 0.09), style.font * 1.1];
    this.caret.rect({ x: at.x, y: at.y - h / 2, w, h }, w / 2, 0);
  }
}
