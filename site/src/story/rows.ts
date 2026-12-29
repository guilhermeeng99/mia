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
  /** The words of each row, when the rows must be the lines of the sentence. */
  lines?: readonly number[][];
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

/** Height of so many rows of pills, in font sizes. */
export const rowsHeight = (rows: number) => rows * (PILL.height + PILL.rowGap) - PILL.rowGap;

/** The units of each row. */
function rowsIn(units: readonly Unit[], { lines }: PillText, room: number, gap: number): Unit[][] {
  if (lines) return lines.map((line) => units.filter(({ words }) => line.includes(words[0] ?? -1)));
  return rowsOf(units.map((u) => u.width), room, gap).map((row) => row.flatMap((i) => units[i] ?? []));
}

const widthOfRow = (row: readonly Unit[], gap: number) => row.reduce((sum, { width }) => sum + width + gap, -gap);

export interface PillRows {
  poses: Pose[];
  font: number;
}

/** Sets the pills in centred rows inside `room`, in the largest font up to `largest` that fits. */
export function pillRows(text: PillText, room: Rect, largest: number, pen: number): PillRows {
  let font = largest;
  let units = unitsOf(text, font, pen);
  const fits = () => {
    const rows = rowsIn(units, text, room.w, font * PILL.gap);
    return rows.every((row) => widthOfRow(row, font * PILL.gap) <= room.w) && rowsHeight(rows.length) * font <= room.h;
  };
  while (font > 12 && !fits()) {
    font -= 1;
    units = unitsOf(text, font, pen);
  }
  return { font, poses: placeUnits(units, text, room, font, pen) };
}

function placeUnits(units: Unit[], text: PillText, room: Rect, font: number, pen: number): Pose[] {
  const gap = font * PILL.gap;
  const rows = rowsIn(units, text, room.w, gap);
  const step = (PILL.height + PILL.rowGap) * font;
  const top = room.y + (room.h - (rows.length - 1) * step) / 2;
  const poses: Pose[] = [];
  rows.forEach((row, line) => {
    let x = room.x + (room.w - widthOfRow(row, gap)) / 2;
    for (const word of row.flatMap(({ words }) => words)) {
      const w = pillWidth(text.widths[word] ?? 0, font);
      const glued = text.joined && word === text.widths.length - 2;
      poses[word] = { x: x + w / 2, y: top + line * step, w, h: PILL.height * font, a: 0 };
      x += w + (glued ? -pen : gap);
    }
  });
  return poses;
}

export interface TextStyle {
  font: number;
  /** Line height, space between words, and between the last word and its mark, in font sizes. */
  line: number;
  space: number;
  mark: number;
}

/** Air before word `i` of the sentence. The mark, the last of them, stands close to its word. */
const before = (i: number, total: number, { space, mark }: TextStyle) => (i === total - 1 ? mark : space);

/** Width of one line of the sentence at font size 1. */
export const lineWidth = (line: readonly number[], widths: readonly number[], style: TextStyle) =>
  line.reduce((sum, i, at) => sum + (at > 0 ? before(i, widths.length, style) : 0) + (widths[i] ?? 0), 0);

/** Sets the sentence as text from the top left corner `start`. Gives the middle of each word. */
export function sentence(widths: readonly number[], lines: readonly number[][], start: Point, style: TextStyle): Point[] {
  const { font, line: height } = style;
  const words: Point[] = [];
  lines.forEach((line, row) => {
    let x = start.x;
    line.forEach((i, at) => {
      if (at > 0) x += before(i, widths.length, style) * font;
      const w = (widths[i] ?? 0) * font;
      words[i] = { x: x + w / 2, y: start.y + (row + 0.5) * height * font };
      x += w;
    });
  });
  return words;
}
