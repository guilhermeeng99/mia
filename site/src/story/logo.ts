// The logo as vector shapes, redrawn over public/logo.png in that picture's own units (0 to 512).
// The M and the A share their number of curves with a rounded key, so one can turn into the other.
import type { Rect } from "./types.ts";

/** A closed outline of cubic curves: start x, y, then c1x, c1y, c2x, c2y, x, y for each curve. */
export type Outline = readonly number[];

/** Places logo units on the page: `x + k * unit`. */
export interface Placement {
  x: number;
  y: number;
  k: number;
}

export const LOGO_STROKE = 7.7;
export const LOGO_BOUNDS: Rect = { x: 71, y: 124, w: 368, h: 250 };
export const CAPSULE: Rect = { x: 238.75, y: 131.75, w: 61.5, h: 169.5 };
export const BASE: Rect = { x: 228.75, y: 348, w: 81.5, h: 18 };
/** The arc that holds the capsule, and the short stem under it. */
export const CRADLE = { x: 269.5, y: 277, r: 50, half: 1.265, inner: 9, stem: 348 };
/** The capsule with its stand, for when the microphone is placed on its own. */
export const MIC_BOUNDS: Rect = { x: 209, y: 124, w: 121, h: 250 };

class Pen {
  readonly points: number[];
  constructor(x: number, y: number) {
    this.points = [x, y];
  }
  curve(...to: [number, number, number, number, number, number]): this {
    this.points.push(...to);
    return this;
  }
  line(x: number, y: number): this {
    const [px = 0, py = 0] = this.points.slice(-2);
    return this.curve(px + (x - px) / 3, py + (y - py) / 3, x - (x - px) / 3, y - (y - py) / 3, x, y);
  }
}

export const LETTER_M: Outline = new Pen(75.75, 318)
  .line(75.75, 210)
  .curve(75.75, 192.2, 90, 177.75, 107.5, 177.75)
  .curve(118, 177.75, 127, 182.5, 134, 191.5)
  .curve(140, 199.2, 141.6, 207.3, 146, 207.3)
  .curve(150.4, 207.3, 152, 199.2, 158, 191.5)
  .curve(165, 182.5, 174, 177.75, 184.5, 177.75)
  .curve(202, 177.75, 216.25, 192.2, 216.25, 210)
  .line(216.25, 318)
  .curve(216.25, 330.8, 206.2, 341.25, 193.4, 341.25)
  .curve(180.6, 341.25, 170.5, 330.8, 170.5, 318)
  .line(170.5, 264.5)
  .curve(170.5, 257.4, 164.6, 256.4, 161.5, 261.5)
  .curve(156.5, 269.6, 152.5, 276.2, 146, 276.2)
  .curve(139.5, 276.2, 135.5, 269.6, 130.5, 261.5)
  .curve(127.4, 256.4, 121.5, 257.4, 121.5, 264.5)
  .line(121.5, 318)
  .curve(121.5, 330.8, 111.4, 341.25, 98.6, 341.25)
  .curve(85.8, 341.25, 75.75, 330.8, 75.75, 318).points;

export const LETTER_A: Outline = new Pen(323.5, 318)
  .curve(324, 300, 327, 258, 331, 238)
  .curve(333.5, 221.5, 338.5, 206.75, 346.6, 195.9)
  .curve(354.8, 184.4, 365.4, 177, 378.75, 177)
  .curve(392.1, 177, 402.8, 184.4, 411, 195.9)
  .curve(419, 206.75, 424, 221.5, 426.5, 238)
  .curve(430.5, 258, 433.5, 300, 434, 318)
  .curve(434.3, 331, 424.8, 341.25, 412, 341.25)
  .curve(399.4, 341.25, 390, 331, 390, 318)
  .line(390, 273.5)
  .curve(390, 266.8, 385, 262, 378.5, 262)
  .curve(372, 262, 367, 266.8, 367, 273.5)
  .line(367, 318)
  .curve(367, 331, 357.6, 341.25, 345, 341.25)
  .curve(332.2, 341.25, 323.2, 331, 323.5, 318).points;

interface KeyStops {
  /** Where each of the letter's curves ends along the key's top edge, 0 to 1 from the left. */
  top: readonly number[];
  /** The same along the bottom edge. The letter's legs close towards these points. */
  bottom: readonly number[];
}

export const KEY_FROM_M: KeyStops = { top: [0.3, 0.5, 0.7], bottom: [0.76, 0.72, 0.62, 0.5, 0.38, 0.28, 0.24] };
export const KEY_FROM_A: KeyStops = { top: [0.5], bottom: [0.7, 0.66, 0.5, 0.34, 0.3] };

/** How far a control point sits along a quarter circle's tangent. */
const ROUND = 0.4477;

/** A rounded rectangle with the same number of curves as the letter it comes from. */
export function keyOutline(rect: Rect, r: number, stops: KeyStops, letter: Outline): number[] {
  return matchHandles(roundedRect(rect, r, stops), letter);
}

function roundedRect({ x, y, w, h }: Rect, r: number, { top, bottom }: KeyStops): number[] {
  const [right, base, c] = [x + w, y + h, r * ROUND];
  const pen = new Pen(x, base - r).line(x, y + r).curve(x, y + c, x + c, y, x + r, y);
  for (const at of top) pen.line(x + r + (w - 2 * r) * at, y);
  pen.line(right - r, y).curve(right - c, y, right, y + c, right, y + r);
  pen.line(right, base - r).curve(right, base - c, right - c, base, right - r, base);
  for (const at of bottom) pen.line(x + r + (w - 2 * r) * at, base);
  return pen.line(x + r, base).curve(x + c, base, x, base - c, x, base - r).points;
}

const span = (p: readonly number[], a: number, b: number) =>
  Math.hypot((p[b] ?? 0) - (p[a] ?? 0), (p[b + 1] ?? 0) - (p[a + 1] ?? 0));

/** Whether the curve that starts at index `from` is a straight edge. */
const isEdge = (p: readonly number[], from: number) =>
  Math.abs(span(p, from, from + 2) + span(p, from + 2, from + 6) - span(p, from, from + 6)) < 0.01;

/** Moves the handle at `handle` so it sits `length` from `joint`, on the straight way to `end`. */
function reach(p: number[], joint: number, end: number, handle: number, length: number): void {
  const edge = span(p, joint, end);
  if (edge < 0.01) return;
  const k = Math.min(0.8, length / edge);
  p[handle] = (p[joint] ?? 0) + ((p[end] ?? 0) - (p[joint] ?? 0)) * k;
  p[handle + 1] = (p[joint + 1] ?? 0) + ((p[end + 1] ?? 0) - (p[joint + 1] ?? 0)) * k;
}

/**
 * Two smooth outlines blend into a smooth one only if the handles around each joint have the same
 * proportion in both. A straight edge stays straight whatever its handles, so those are the ones
 * moved. Without this the letters show corners halfway to a key.
 */
function matchHandles(key: number[], letter: Outline): number[] {
  for (let joint = 6; joint + 6 < key.length; joint += 6) {
    const ratio = span(letter, joint, joint + 2) / Math.max(0.01, span(letter, joint - 2, joint));
    if (isEdge(key, joint)) reach(key, joint, joint + 6, joint + 2, span(key, joint - 2, joint) * ratio);
    else if (isEdge(key, joint - 6)) reach(key, joint, joint - 6, joint - 2, span(key, joint, joint + 2) / ratio);
  }
  return key;
}

/** Writes the outline `k` of the way from a placed letter to a key, as SVG path data. */
export function morphPath(letter: Outline, at: Placement, key: readonly number[], k: number): string {
  let path = "";
  for (let i = 0; i < letter.length; i += 2) {
    const [px = 0, py = 0, kx = 0, ky = 0] = [letter[i], letter[i + 1], key[i], key[i + 1]];
    const x = at.x + px * at.k;
    const y = at.y + py * at.k;
    path += `${i === 0 ? "M" : i === 2 ? "C" : " "}${(x + (kx - x) * k).toFixed(1)} ${(y + (ky - y) * k).toFixed(1)}`;
  }
  return `${path}Z`;
}

/** The arc and the stem. `open` from 0 to 1 raises the stem and spreads the arms. */
export function cradlePath(open: number): string {
  const { x, y, r, half, stem } = CRADLE;
  const angle = half * Math.min(1, Math.max(0, open * 1.6 - 0.6));
  const top = stem - (stem - y - r) * Math.min(1, open * 2.2);
  const [dx, dy] = [Math.sin(angle) * r, Math.cos(angle) * r - r];
  const stemPath = `M${x} ${stem}L${x} ${top.toFixed(2)}`;
  if (angle <= 0) return stemPath;
  const end = (top + dy).toFixed(2);
  return `${stemPath}M${(x - dx).toFixed(2)} ${end}A${r} ${r} 0 0 0 ${(x + dx).toFixed(2)} ${end}`;
}
