// The three windows the sentence is typed in, and the place where its words wait for their turn.
import { lineWidth, type PillRows, pillRows, rowsHeight, rowsOf, sentence, type TextStyle } from "./rows.ts";
import type { Point, Pose, Rect } from "./types.ts";

export interface AppWindow {
  title: string;
  frame: Rect;
  /** The box with the cursor. */
  field: Rect;
  /** Corner of that box. */
  corner: number;
  /** The coloured parts, in the order of `PART`, and what is written on them. */
  parts: Rect[];
  labels: readonly Label[];
  /** Size of the sentence, and the centre of each of its words. */
  font: number;
  words: Point[];
}

export interface Label {
  text: string;
  centred?: boolean;
}

export interface Apps {
  /** Height of the bar with the title. */
  bar: number;
  radius: number;
  windows: AppWindow[];
  /** Under the window, in their pills, the words that are still to be typed. */
  queue: PillRows;
  /** How much higher the first window stands while they wait there. */
  lift: number;
}

/** The parts a window is made of. They are the same four in every app and only change place. */
export const PART = { wide: 0, middle: 1, small: 2, action: 3 };

/** Made-up words that say which app this is. Clearly an example: no names, no real product. */
const LABELS = {
  mail: [{ text: "Subject: this afternoon" }, { text: "To: the team" }, { text: "Aa", centred: true }, { text: "Send", centred: true }],
  chat: [{ text: "Stuck in traffic, sorry!" }, { text: "No worries." }, { text: "Be there soon" }, { text: "\u2191", centred: true }],
  notes: [{ text: "Today" }, { text: "Ideas" }, { text: "Home" }, { text: "+", centred: true }],
} satisfies Record<string, readonly Label[]>;

const TEXT: TextStyle = { font: 1, line: 1.52, space: 0.28, mark: 0.03 };
/** The windows are drawn in units of the sentence's own size, so its words always fill them. */
const UNIT = {
  bar: 0.84,
  radius: 0.42,
  pad: 0.42,
  row: 0.72,
  gap: 0.2,
  /** Air between the box and the words in it. */
  inset: { x: 0.56, y: 0.4 },
  /** The longest line plus the cursor at its end. */
  cursor: 0.24,
  /** From the window to the words under it. */
  queue: 0.5,
};

/** The words that wait are a little smaller than the ones that are typed. */
const QUEUED = 0.82;

/** Everything one way of breaking the sentence into lines decides, in font sizes. */
interface Setting {
  lines: number[][];
  /** Width of the longest line, height of the box around the sentence, width of the window. */
  wide: number;
  text: number;
  across: number;
  /** Height of the mail, and of the mail with the words that wait under it. */
  mail: number;
  down: number;
}

function settingFor(count: number, widths: readonly number[], still: boolean): Setting {
  const lines = linesOf(widths, count);
  const wide = Math.max(...lines.map((line) => lineWidth(line, widths, TEXT))) + UNIT.cursor;
  const across = wide + (UNIT.inset.x + UNIT.pad) * 2;
  const text = lines.length * TEXT.line + UNIT.inset.y * 2;
  const mail = UNIT.bar + UNIT.pad * 2 + UNIT.row * 2 + UNIT.gap * 2.4 + text;
  const queue = rowsHeight(count) * QUEUED + UNIT.queue;
  return { lines, wide, text, across, mail, down: mail + (still ? 1 : queue + 0.1) };
}

export function buildApps(room: Rect, widths: readonly number[], pen: number, still: boolean): Apps {
  const sizeOf = ({ across, down }: Setting) => Math.min(84, room.w / across, room.h / down);
  // Two lines on a wide screen, three on a narrow one: whichever lets the words be larger.
  const [two, three] = [settingFor(2, widths, still), settingFor(3, widths, still)];
  const setting = sizeOf(three) > sizeOf(two) ? three : two;
  const font = sizeOf(setting);
  const inside: Inside = { ...setting, room, font, widths, w: Math.min(room.w, setting.across * font * 1.04) };
  const windows = [mail(inside), chat(inside), notes(inside)];
  const { queue, lift } = queueUnder(windows[0]?.frame ?? room, inside, pen);
  return { bar: UNIT.bar * font, radius: font * UNIT.radius, windows, queue, lift };
}

/** The sentence in `count` lines about as long as each other. The mark stays with its word. */
function linesOf(widths: readonly number[], count: number): number[][] {
  const mark = widths.length - 1;
  const spans = widths.slice(0, mark).map((w, i) => w + (i === mark - 1 ? (widths[mark] ?? 0) : 0));
  const whole = spans.reduce((sum, w) => sum + w + TEXT.space, 0);
  let limit = Math.max(whole / count, ...spans);
  while (rowsOf(spans, limit, TEXT.space).length > count) limit *= 1.02;
  const rows = rowsOf(spans, limit, TEXT.space);
  rows.at(-1)?.push(mark);
  return rows;
}

/** The pills under the first window, and how far up it goes so both are in the middle together. They
 * wait in the lines they will be typed in, so no word has to pass another on its way up. */
function queueUnder(frame: Rect, { room, widths, font, lines }: Inside, pen: number): { queue: PillRows; lift: number } {
  const gap = UNIT.queue * font;
  const space = { x: frame.x, y: 0, w: frame.w, h: Math.max(60, room.h - frame.h - gap) };
  const queue = pillRows({ widths, joined: true, lines }, space, font * QUEUED, pen);
  const ends = queue.poses.flatMap(({ y, h }) => [y - h / 2, y + h / 2]);
  const [top, height] = [Math.min(...ends), Math.max(...ends) - Math.min(...ends)];
  const lift = Math.min((height + gap) / 2, frame.y - room.y);
  const under = frame.y - lift + frame.h + gap;
  return { lift, queue: { ...queue, poses: queue.poses.map((pose) => ({ ...pose, y: pose.y - top + under })) } };
}

interface Inside extends Setting {
  room: Rect;
  font: number;
  widths: readonly number[];
  /** Width of the window, in px. */
  w: number;
}

const centred = (room: Rect, w: number, h: number): Rect => ({ x: room.x + (room.w - w) / 2, y: room.y + (room.h - h) / 2, w, h });

/** The sentence at the top left of a box. */
function textIn(field: Rect, { lines, widths }: Inside, font: number): { font: number; words: Point[] } {
  const start = { x: field.x + UNIT.inset.x * font, y: field.y + UNIT.inset.y * font };
  return { font, words: sentence(widths, lines, start, { ...TEXT, font }) };
}

/** Everything between the title bar and the edges of a window. */
function contents(frame: Rect, font: number): Rect {
  const [bar, pad] = [UNIT.bar * font, UNIT.pad * font];
  return { x: frame.x + pad, y: frame.y + bar + pad, w: frame.w - pad * 2, h: frame.h - bar - pad * 2 };
}

function mail(inside: Inside): AppWindow {
  const { room, font } = inside;
  const text = inside.text * font;
  const [row, gap] = [UNIT.row * font, UNIT.gap * font];
  const frame = centred(room, inside.w, inside.mail * font);
  const { x, y, w } = contents(frame, font);
  const field = { x, y: y + row * 2 + gap * 2.4, w, h: text };
  const second = y + row + gap;
  return {
    title: "New mail",
    frame,
    field,
    corner: font * 0.36,
    parts: [
      { x, y: second, w: w - row * 1.5 - gap, h: row },
      { x, y, w: w - row * 3 - gap, h: row },
      { x: x + w - row * 1.5, y: second, w: row * 1.5, h: row },
      { x: x + w - row * 3, y, w: row * 3, h: row },
    ],
    labels: LABELS.mail,
    ...textIn(field, inside, font),
  };
}

function chat(inside: Inside): AppWindow {
  const { room, font, wide } = inside;
  const [row, gap] = [UNIT.row * 1.06 * font, UNIT.gap * font];
  const frame = centred(room, inside.w, Math.min(room.h, font * (UNIT.bar + UNIT.pad * 2) + row * 3 + gap * 4 + inside.text * font));
  const { x, y, w, h } = contents(frame, font);
  // The button to send stands beside the box, so the sentence gets a little smaller here.
  const size = (w - gap) / (wide + UNIT.inset.x * 2 + 1.5);
  const tall = inside.text * size;
  const send = size * 1.5;
  const bubble = Math.min(row, (h - tall - gap * 4) / 3);
  const at = (i: number) => y + i * (bubble + gap);
  const field = { x, y: y + h - tall, w: w - send - gap, h: tall };
  return {
    title: "Chat",
    frame,
    field,
    corner: size * 0.7,
    parts: [
      { x, y: at(0), w: w * 0.62, h: bubble },
      { x: x + w * 0.56, y: at(1), w: w * 0.44, h: bubble },
      { x, y: at(2), w: w * 0.42, h: bubble },
      { x: x + w - send, y: field.y + (tall - send) / 2, w: send, h: send },
    ],
    labels: LABELS.chat,
    ...textIn(field, inside, size),
  };
}

function notes(inside: Inside): AppWindow {
  const { room, font } = inside;
  const [row, gap] = [UNIT.row * font, UNIT.gap * font];
  const top = UNIT.bar * font + UNIT.pad * font * 2 + row;
  const frame = centred(room, inside.w, Math.min(room.h, top + (inside.text + 1.1) * font));
  const { x, y, w } = contents(frame, font);
  // The page of a note goes from edge to edge, under the tabs.
  const field = { x: frame.x, y: frame.y + top, w: frame.w, h: frame.h - top };
  const tab = (w - row - gap * 3) / 3.5;
  return {
    title: "Notes",
    frame,
    field,
    corner: font * UNIT.radius,
    parts: [
      { x, y, w: tab, h: row },
      { x: x + tab + gap, y, w: tab, h: row },
      { x: x + (tab + gap) * 2, y, w: tab, h: row },
      { x: x + w - row, y, w: row, h: row },
    ],
    labels: LABELS.notes,
    ...textIn({ ...field, x, y: field.y + font * 0.2 }, inside, font),
  };
}
