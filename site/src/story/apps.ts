// The three windows the sentence is typed in. The emptied pills become their parts.
import { lineWidth, textRows, type TextRows, type TextStyle } from "./rows.ts";
import { KEPT } from "./words.ts";
import type { Pose, Rect } from "./types.ts";

export interface AppWindow {
  title: string;
  /** Where each kept word's pill goes, in reading order, and what is written on it. */
  parts: Pose[];
  labels: readonly Label[];
  text: TextRows;
}

interface Label {
  part: number;
  text: string;
  centred?: boolean;
}

export interface Apps {
  frame: Rect;
  /** Height of the bar with the title. */
  bar: number;
  radius: number;
  style: TextStyle;
  windows: AppWindow[];
  /** Where the pills wait inside the window before their words are typed: under the first lines. */
  waiting: Rect;
}

/** The parts by the kept word that plays them: "Can we move the meeting to three ?". */
const PART = { action: 0, dotA: 1, wide: 2, middle: 3, field: 4, dotB: 5, small: 6, dotC: 7 };

/** Made-up words that say which app this is. Clearly an example: no names, no real product. */
const LABELS = {
  mail: [
    { part: PART.middle, text: "To: the team" },
    { part: PART.wide, text: "Subject: this afternoon" },
    { part: PART.action, text: "Send", centred: true },
    { part: PART.small, text: "Aa", centred: true },
  ],
  chat: [
    { part: PART.wide, text: "Stuck in traffic, sorry!" },
    { part: PART.middle, text: "No worries." },
    { part: PART.small, text: "Be there soon" },
    { part: PART.action, text: "\u2191", centred: true },
  ],
  notes: [
    { part: PART.wide, text: "Today" },
    { part: PART.middle, text: "Ideas" },
    { part: PART.small, text: "Home" },
    { part: PART.action, text: "Ask the team" },
  ],
} satisfies Record<string, readonly Label[]>;

const pose = (x: number, y: number, w: number, h: number): Pose => ({ x: x + w / 2, y: y + h / 2, w, h, a: 0 });

const SPACE = 0.28;

export function buildApps(room: Rect, widths: readonly number[]): Apps {
  const w = Math.min(room.w, 960, room.h * 1.5);
  const h = Math.min(room.h, w * (w < 480 ? 1.36 : 0.74), 680);
  const frame = { x: room.x + (room.w - w) / 2, y: room.y + (room.h - h) / 2, w, h };
  const bar = Math.min(56, Math.max(36, w * 0.085));
  // One line if the chat box can hold it at a size people can read, two if not.
  const oneLine = (w * 0.76) / lineWidth(widths, SPACE);
  const style = { font: oneLine > 20 ? Math.min(36, oneLine) : Math.min(24, Math.max(18, w * 0.062)), line: 1.5, space: SPACE };
  const inside = { frame, bar, pad: Math.max(14, bar * 0.5), style, widths };
  const windows = [mail(inside), chat(inside), notes(inside)];
  const under = (windows[0]?.text.words.at(-1)?.y ?? frame.y) + style.font * 0.9;
  const waiting = { x: frame.x + w * 0.05, y: under, w: w * 0.9, h: frame.y + h - under - inside.pad };
  return { frame, bar, radius: Math.min(28, w * 0.05), style, windows, waiting };
}

interface Inside {
  frame: Rect;
  bar: number;
  pad: number;
  style: TextStyle;
  widths: readonly number[];
}

/** A window from its parts: `field` is the box with the cursor, the rest are flat shapes. */
function windowFrom(title: string, labels: readonly Label[], { frame, bar, pad, style, widths }: Inside, field: Rect, rest: Record<string, Pose>): AppWindow {
  const parts: Pose[] = KEPT.map(() => pose(0, 0, 0, 0));
  const dot = bar * 0.3;
  [PART.dotA, PART.dotB, PART.dotC].forEach((part, i) => {
    parts[part] = pose(frame.x + pad + i * dot * 1.55, frame.y + (bar - dot) / 2, dot, dot);
  });
  parts[PART.field] = pose(field.x, field.y, field.w, field.h);
  for (const [name, part] of Object.entries(rest)) parts[PART[name as keyof typeof PART]] = part;
  const inset = textInset(style);
  const text = textRows(widths, { ...field, x: field.x + inset.x, y: field.y + inset.y, w: field.w - inset.x * 2 }, style);
  return { title, parts, labels, text };
}

const textInset = ({ font }: TextStyle) => ({ x: font * 0.8, y: font * 0.45 });

function mail(inside: Inside): AppWindow {
  const { frame, bar, pad } = inside;
  const [x, w, row] = [frame.x + pad, frame.w - pad * 2, bar * 0.66];
  const top = frame.y + bar + pad;
  const under = frame.y + frame.h - pad - row;
  const body = top + (row + pad * 0.6) * 2;
  return windowFrom("New mail", LABELS.mail, inside, { x, y: body, w, h: under - pad * 0.7 - body }, {
    middle: pose(x, top, w * 0.46, row),
    wide: pose(x, top + row + pad * 0.6, w * 0.74, row),
    action: pose(x + w - row * 3.1, under, row * 3.1, row),
    small: pose(x, under, row * 1.7, row),
  });
}

function chat(inside: Inside): AppWindow {
  const { frame, bar, pad, style, widths } = inside;
  const [x, w] = [frame.x + pad, frame.w - pad * 2];
  const inset = textInset(style);
  const send = style.font * 2.4;
  const fieldW = w - send - pad * 0.6;
  const probe = textRows(widths, { x: 0, y: 0, w: fieldW - inset.x * 2, h: 0 }, style);
  const h = probe.height + inset.y * 2;
  const y = frame.y + frame.h - pad - h;
  const top = frame.y + bar + pad;
  const bubble = Math.min(bar * 1.05, (y - top - pad) / 3.7);
  const at = (i: number) => top + i * bubble * 1.3;
  return windowFrom("Chat", LABELS.chat, inside, { x, y, w: fieldW, h }, {
    wide: pose(x, at(0), w * 0.58, bubble),
    middle: pose(x + w * 0.52, at(1), w * 0.48, bubble),
    small: pose(x, at(2), w * 0.36, bubble),
    action: pose(x + w - send, y + (h - send) / 2, send, send),
  });
}

function notes(inside: Inside): AppWindow {
  const { frame, bar, pad } = inside;
  const side = frame.w * 0.27;
  const [x, w, row] = [frame.x + pad, frame.w - pad * 2 - side, bar * 0.66];
  const top = frame.y + bar + pad;
  const page = x + side;
  const item = side - pad;
  const body = top + row + pad * 0.6;
  return windowFrom("Notes", LABELS.notes, inside, { x: page, y: body, w, h: frame.y + frame.h - pad - body }, {
    action: pose(page, top, w * 0.52, row),
    wide: pose(x, top, item, row),
    middle: pose(x, top + row + pad * 0.5, item, row),
    small: pose(x, top + (row + pad * 0.5) * 2, item * 0.7, row),
  });
}
