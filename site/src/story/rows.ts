// Setting words in rows: as pills, and as a plain sentence inside a window.
import type { Point, Pose, Rect } from "./types.ts";

export const PILL = {
  /** Height of a pill and air between its edge and the word, in font sizes. */
  height: 1.72,
  pad: 0.62,
  gap: 0.26,
  rowGap: 0.4,
};

/** Splits widths into the fewest rows that fit, then evens the rows out. */
export function rowsOf(widths: readonly number[], room: number, gap: number): number[][] {
  const pack = (limit: number) => {
    const rows: number[][] = [];
    let used = Infinity;
    widths.forEach((w, i) => {
      if (used + gap + w > limit) {
        rows.push([]);
        used = -gap;
      }
      rows[rows.length - 1]?.push(i);
      used += gap + w;
    });
    return rows;
  };
  const fewest = pack(room).length;
  let low = Math.max(...widths);
  let high = room;
  while (high - low > 1) {
    const middle = (low + high) / 2;
    if (pack(middle).length > fewest) low = middle;
    else high = middle;
  }
  return pack(high);
}

/** Words that must stay together (the mark and the word before it) count as one. */
interface Unit {
  words: number[];
  width: number;
}

export interface PillText {
  /** Width of each word at font size 1. */
  widths: readonly number[];
  /** The last word is set against the one before it, sharing an outline. */
  joined: boolean;
}

export const pillWidth = (word: number, font: number) => Math.max(PILL.height, word + PILL.pad * 2) * font;

function unitsOf({ widths, joined }: PillText, font: number, overlap: number): Unit[] {
  const units: Unit[] = widths.map((w, i) => ({ words: [i], width: pillWidth(w, font) }));
  if (!joined) return units;
  const [last, before] = [units.pop(), units[units.length - 1]];
  if (last && before) {
    before.words.push(...last.words);
    before.width += last.width - overlap;
  }
  return units;
}

export interface PillRows {
  poses: Pose[];
  font: number;
}

/** Sets the pills in centred rows inside `room`, in the largest font up to `largest` that fits. */
export function pillRows(text: PillText, room: Rect, largest: number, pen: number): PillRows {
  let font = largest;
  let units = unitsOf(text, font, pen);
  const fits = () => {
    const rows = rowsOf(units.map((u) => u.width), room.w, font * PILL.gap);
    const height = (rows.length * (PILL.height + PILL.rowGap) - PILL.rowGap) * font;
    return units.every((u) => u.width <= room.w) && height <= room.h;
  };
  while (font > 12 && !fits()) {
    font -= 1;
    units = unitsOf(text, font, pen);
  }
  return { font, poses: placeUnits(units, text, room, font, pen) };
}

function placeUnits(units: Unit[], text: PillText, room: Rect, font: number, pen: number): Pose[] {
  const gap = font * PILL.gap;
  const rows = rowsOf(units.map((u) => u.width), room.w, gap);
  const step = (PILL.height + PILL.rowGap) * font;
  const top = room.y + (room.h - (rows.length - 1) * step) / 2;
  const poses: Pose[] = [];
  rows.forEach((row, line) => {
    const width = row.reduce((sum, i) => sum + (units[i]?.width ?? 0) + gap, -gap);
    let x = room.x + (room.w - width) / 2;
    for (const word of row.flatMap((i) => units[i]?.words ?? [])) {
      const w = pillWidth(text.widths[word] ?? 0, font);
      const glued = text.joined && word === text.widths.length - 2;
      poses[word] = { x: x + w / 2, y: top + line * step, w, h: PILL.height * font, a: 0 };
      x += w + (glued ? -pen : gap);
    }
  });
  return poses;
}

export interface TextRows {
  /** Centre of each word, on its line's middle. */
  words: Point[];
  height: number;
}

export interface TextStyle {
  font: number;
  /** Line height and space between words, in font sizes. */
  line: number;
  space: number;
}

/** Sets the sentence as text, left aligned from the top left of `room`. The mark follows its word. */
export function textRows(widths: readonly number[], room: Rect, { font, line, space }: TextStyle): TextRows {
  const words: Point[] = [];
  const mark = widths.length - 1;
  const spans = widths.slice(0, mark).map((w, i) => (w + (i === mark - 1 ? (widths[mark] ?? 0) : 0)) * font);
  const rows = rowsOf(spans, room.w, space * font);
  rows.forEach((row, at) => {
    let x = room.x;
    for (const i of row) {
      const w = (widths[i] ?? 0) * font;
      words[i] = { x: x + w / 2, y: room.y + (at + 0.5) * line * font };
      x += w + space * font;
    }
  });
  const last = words[mark - 1] ?? { x: room.x, y: room.y };
  words[mark] = { x: last.x + (((widths[mark - 1] ?? 0) + (widths[mark] ?? 0)) * font) / 2, y: last.y };
  return { words, height: rows.length * line * font };
}

/** Width of the whole sentence on one line, at font size 1. */
export const lineWidth = (widths: readonly number[], space: number) =>
  widths.reduce((sum, w) => sum + w, 0) + space * (widths.length - 2);
