// Writes public/logo.svg and public/favicon.svg from the shapes the story uses (src/story/logo.ts),
// so the picture in the header and the one that moves are the same drawing.
import { writeFileSync } from "node:fs";
import { fileURLToPath } from "node:url";
import {
  BASE,
  CAPSULE,
  CRADLE,
  cradlePath,
  LETTER_A,
  LETTER_M,
  LOGO_BOUNDS,
  LOGO_STROKE,
  MIC_BOUNDS,
  morphPath,
} from "../src/story/logo.ts";
import type { Rect } from "../src/story/types.ts";

const FILL = { canvas: "#f6e0db", mint: "#bde7da", lavender: "#e9a2ff", orange: "#fe6028", butter: "#fee679" };
const HERE = { x: 0, y: 0, k: 1 };

const letter = (outline: typeof LETTER_M, fill: string) =>
  `<path d="${morphPath(outline, HERE, outline, 0)}" fill="${fill}"/>`;
const pill = ({ x, y, w, h }: Rect, fill: string) =>
  `<rect x="${x}" y="${y}" width="${w}" height="${h}" rx="${Math.min(w, h) / 2}" fill="${fill}"/>`;
const stand = (width: number, colour: string) =>
  `<path d="${cradlePath(1)}" fill="none" stroke="${colour}" stroke-width="${width}" stroke-linecap="round"/>`;

const mic = [
  stand(CRADLE.inner + LOGO_STROKE * 2, "#000"),
  stand(CRADLE.inner, FILL.mint),
  pill(BASE, FILL.butter),
  pill(CAPSULE, FILL.lavender),
].join("");

function svg(view: string, body: string): string {
  const open = `<svg xmlns="http://www.w3.org/2000/svg" viewBox="${view}" stroke="#000" stroke-width="${LOGO_STROKE}" stroke-linejoin="round">`;
  return `${open}${body}</svg>\n`;
}

function logo(): string {
  const { x, y, w, h } = LOGO_BOUNDS;
  return svg(`${x} ${y} ${w} ${h}`, letter(LETTER_M, FILL.mint) + letter(LETTER_A, FILL.orange) + mic);
}

/** Sixteen pixels cannot hold three letters: the tab shows the microphone alone, on the canvas pink. */
function favicon(): string {
  const side = MIC_BOUNDS.h + 34;
  const left = MIC_BOUNDS.x + MIC_BOUNDS.w / 2 - side / 2;
  const top = MIC_BOUNDS.y - 17;
  const plate = `<rect x="${left}" y="${top}" width="${side}" height="${side}" rx="64" fill="${FILL.canvas}" stroke="none"/>`;
  return svg(`${left} ${top} ${side} ${side}`, plate + mic);
}

/** Every generated file in public/, by name. */
export const drawings = { "logo.svg": logo(), "favicon.svg": favicon() };
export const publicFile = (name: string) => new URL(`../public/${name}`, import.meta.url);

if (process.argv[1] === fileURLToPath(import.meta.url)) {
  for (const [name, content] of Object.entries(drawings)) writeFileSync(publicFile(name), content);
}
