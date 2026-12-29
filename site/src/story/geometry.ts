// Where everything goes for one window size. Built once per size, then only read.
import { type Apps, buildApps } from "./apps.ts";
import { LOGO_BOUNDS, MIC_BOUNDS, type Placement } from "./logo.ts";
import { bakeFall, bakeTumble, type Track } from "./physics.ts";
import { PILL, type PillRows, pillRows } from "./rows.ts";
import type { SceneId } from "./timeline.ts";
import { DROPPED, KEPT, WORDS } from "./words.ts";
import type { Pose, Rect } from "./types.ts";

/** What the page tells the drawing: its size and the space each caption leaves free. */
export interface Box {
  width: number;
  height: number;
  /** Bottom edge of the drawing. Lower than `height` on a phone that can hide its address bar. */
  floor: number;
  free: Record<SceneId, Rect>;
  /** Width at font size 1 of every word as heard, and as typed (in reading order). */
  heard: readonly number[];
  typed: readonly number[];
  /** Only the resting picture of one scene is drawn, so nothing has to wait under the window. */
  still?: boolean;
}

/** The two keys with the microphone between or above them. */
export interface Desk {
  left: Rect;
  right: Rect;
  mic: Placement;
  /** How far the keys can be pressed. */
  depth: number;
  radius: number;
  stroke: number;
}

export interface Geometry {
  width: number;
  /** What leaves the screen goes below this line. */
  floor: number;
  pen: number;
  hero: Placement;
  finish: Placement;
  hold: Desk;
  speak: Desk;
  away: Desk;
  /** Font size of the words in their pills: as heard, tidied up, and inside the computer. */
  fonts: { heard: number; clean: number; kept: number };
  bars: Pose[];
  /** The bars of the wave at rest, low, before each opens into its word. */
  sunk: Pose[];
  heard: Pose[];
  clean: Pose[];
  fall: Track;
  apps: Apps;
  screen: Rect;
  deck: Rect;
  /** The words back in their pills, before they are thrown at the walls. */
  ready: Pose[];
  tumble: Track;
}

const shrink = ({ x, y, w, h }: Rect, by: number): Rect => ({ x: x + by, y: y + by, w: w - by * 2, h: h - by * 2 });

/** Puts something of size `bounds` (in logo units) in the middle of `room`. */
function placeIn(room: Rect, bounds: Rect, largest: number): Placement {
  const k = Math.min(largest, room.w / bounds.w, room.h / bounds.h);
  return {
    k,
    x: room.x + (room.w - bounds.w * k) / 2 - bounds.x * k,
    y: room.y + (room.h - bounds.h * k) / 2 - bounds.y * k,
  };
}

export const placed = (rect: Rect, at: Placement): Rect => ({
  x: at.x + rect.x * at.k,
  y: at.y + rect.y * at.k,
  w: rect.w * at.k,
  h: rect.h * at.k,
});

/** Key, microphone, key in one row, like the logo they come from. Sizes are in key heights. */
function deskInRow(room: Rect, stroke: number, largest: number): Desk {
  const [ctrl, space, gap, mic] = [1.3, 2.05, 0.22, 2];
  const micK = mic / MIC_BOUNDS.h;
  const total = ctrl + space + gap * 2 + MIC_BOUNDS.w * micK;
  const unit = Math.min(largest, room.w / total, room.h / mic);
  const x = room.x + (room.w - total * unit) / 2;
  const floor = room.y + (room.h + mic * unit) / 2;
  const middle = x + (ctrl + gap) * unit;
  return {
    left: { x, y: floor - unit, w: ctrl * unit, h: unit * 0.84 },
    right: { x: middle + (MIC_BOUNDS.w * micK + gap) * unit, y: floor - unit, w: space * unit, h: unit * 0.84 },
    mic: micAt(middle, floor, micK * unit),
    depth: unit * 0.16,
    radius: unit * 0.2,
    stroke,
  };
}

/** The microphone stands above the keys, for tall windows. */
function deskStacked(room: Rect, stroke: number): Desk {
  const [ctrl, space, gap] = [1.35, 1.75, 0.16];
  const total = ctrl + space + gap;
  const unit = Math.min(room.w / total, room.h * 0.34);
  const x = room.x + (room.w - total * unit) / 2;
  const micK = Math.min((room.h - unit * 1.2) / MIC_BOUNDS.h, (unit * 2.3) / MIC_BOUNDS.h);
  const height = unit * 1.2 + MIC_BOUNDS.h * micK;
  const top = room.y + (room.h - height) / 2;
  const y = top + height - unit;
  return {
    left: { x, y, w: ctrl * unit, h: unit * 0.84 },
    right: { x: x + (ctrl + gap) * unit, y, w: space * unit, h: unit * 0.84 },
    mic: micAt(room.x + room.w / 2 - (MIC_BOUNDS.w * micK) / 2, top + MIC_BOUNDS.h * micK, micK),
    depth: unit * 0.16,
    radius: unit * 0.2,
    stroke,
  };
}

const micAt = (left: number, floor: number, k: number): Placement => ({
  k,
  x: left - MIC_BOUNDS.x * k,
  y: floor - (MIC_BOUNDS.y + MIC_BOUNDS.h) * k,
});

const lowered = (desk: Desk, by: number): Desk => ({
  ...desk,
  left: { ...desk.left, y: desk.left.y + by },
  right: { ...desk.right, y: desk.right.y + by },
  mic: { ...desk.mic, y: desk.mic.y + by },
});

/** The sound wave: one upright bar per word, as tall as the word was loud. */
function buildBars(room: Rect): Pose[] {
  const step = Math.min(room.w / WORDS.length, 104);
  const w = step * 0.62;
  const tallest = Math.min(room.h * 0.74, 380);
  const left = room.x + room.w / 2 - (step * (WORDS.length - 1)) / 2;
  return WORDS.map(({ loud }, i) => ({
    x: left + i * step,
    y: room.y + room.h / 2,
    w,
    h: Math.max(w * 1.2, tallest * loud),
    a: 0,
  }));
}

/** The wave gone quiet: low bars on the line of the last words, the only one that fills up last. */
function sink(bars: readonly Pose[], { poses, font }: PillRows): Pose[] {
  const y = Math.max(...poses.map((pose) => pose.y));
  return bars.map((bar) => ({ ...bar, y, h: Math.max(bar.w, Math.min(bar.h * 0.32, font * PILL.height * 0.9)) }));
}

/** People do not talk in straight lines: the words as heard sit a little crooked. */
function crooked(poses: readonly Pose[], font: number): Pose[] {
  return poses.map((pose, i) => ({
    ...pose,
    y: pose.y + Math.sin(i * 2.4) * font * 0.08,
    // Long words turn less, or their ends would reach the row above.
    a: Math.sin(i * 1.9 + 0.7) * 0.055 * Math.min(1, (font * 3.4) / pose.w),
  }));
}

function buildLaptop(room: Rect, pen: number): { screen: Rect; deck: Rect } {
  const ratio = Math.min(1.5, Math.max(room.w < 480 ? 1.12 : 1.36, room.w / room.h));
  const w = Math.min(room.w / 1.17, (room.h * 0.86) * ratio, 780);
  const h = w / ratio;
  const thick = Math.max(18, w * 0.062);
  const y = room.y + (room.h - h - thick - pen) / 2;
  const x = room.x + (room.w - w) / 2;
  return { screen: { x, y, w, h }, deck: { x: x - w * 0.085, y: y + h + pen * 1.6, w: w * 1.17, h: thick } };
}

/** The strip at the bottom that the keys and the microphone keep while the words are spoken. */
function stripUnder(room: Rect): { words: Rect; desk: Rect } {
  const strip = Math.min(210, Math.max(96, room.h * 0.32));
  const words = { ...room, h: room.h - strip - 26 };
  return { words, desk: { x: room.x, y: room.y + room.h - strip, w: room.w, h: strip } };
}

/** The part two scenes share, so nothing jumps between them. */
function overlap(a: Rect, b: Rect): Rect {
  const [x, y] = [Math.max(a.x, b.x), Math.max(a.y, b.y)];
  return { x, y, w: Math.min(a.x + a.w, b.x + b.w) - x, h: Math.min(a.y + a.h, b.y + b.h) - y };
}

export function buildGeometry(box: Box): Geometry {
  const { width, height, floor, free } = box;
  const pen = Math.min(5.5, Math.max(3, Math.min(width, height) * 0.0058));
  const hold = free.hold.w > free.hold.h * 1.3 ? deskInRow(free.hold, pen * 1.5, 235) : deskStacked(free.hold, pen * 1.4);
  const strip = stripUnder(overlap(free.speak, free.clean));
  const speak = deskInRow(strip.desk, pen, 120);
  const inside = buildInside(box, pen);
  const { fonts, ...words } = buildWords(box, strip.words, pen);
  return {
    width,
    floor,
    pen,
    hero: placeIn(free.hero, LOGO_BOUNDS, 2.1),
    finish: placeIn(shrink(free.download, Math.min(width, height) * 0.02), LOGO_BOUNDS, 1.8),
    hold,
    speak,
    away: lowered(speak, floor - speak.mic.y),
    fonts: { ...fonts, kept: inside.font },
    ...words,
    apps: buildApps(free.type, box.typed, pen, box.still ?? false),
    screen: inside.screen,
    deck: inside.deck,
    ready: inside.ready,
    tumble: inside.tumble,
  };
}

function buildWords({ width, height, floor, free, heard, typed }: Box, room: Rect, pen: number) {
  const said = pillRows({ widths: heard, joined: false }, room, Math.min(width * 0.095, Math.max(68, width * 0.047)), pen);
  const tidy = { ...free.clean, h: free.clean.h * 0.86 };
  const clean = pillRows({ widths: typed, joined: true }, tidy, said.font * 1.3, pen);
  const loose = crooked(said.poses, said.font);
  const bars = buildBars(room);
  return {
    fonts: { heard: said.font, clean: clean.font },
    bars,
    sunk: sink(bars, said),
    heard: loose,
    clean: clean.poses,
    fall: bakeFall(pick(loose, DROPPED), pick(loose, KEPT), floor, height * 2.7).track,
  };
}

const pick = (poses: readonly Pose[], which: readonly number[]) => which.flatMap((i) => poses[i] ?? []);

/** The laptop, with the words afloat in its screen and everything that happens when they are thrown. */
function buildInside({ free, typed }: Box, pen: number) {
  const { screen, deck } = buildLaptop(free.local, pen);
  const inner = shrink(screen, pen * 2.2);
  const upper = { x: inner.x + inner.w * 0.06, y: inner.y + inner.h * 0.06, w: inner.w * 0.88, h: inner.h * 0.7 };
  const { font, poses } = pillRows({ widths: typed, joined: false }, upper, screen.w * 0.078, pen);
  return { screen, deck, font, ready: poses, tumble: bakeTumble(poses, inner, screen.h * 5).track };
}
