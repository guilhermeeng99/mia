// What the story reads from the page: its elements, the space the captions leave, the words' widths.
import type { Box } from "./geometry.ts";
import type { WordMetrics } from "./lettering.ts";
import { SCENES, type SceneId } from "./timeline.ts";
import type { Rect } from "./types.ts";
import { FIRST, KEPT, WORDS } from "./words.ts";

/** Air kept between a caption and the edge of the screen when deciding whether it fits. */
const EDGE = 12;
/** The least room a drawing needs beside or under its caption, in px. */
const LEAST = { w: 250, h: 180 };

/** Where the reader is: in a scene, or, once the story scrolls away, where its end sits on screen. */
export interface Place {
  scene: SceneId;
  end: number | undefined;
}

export function find<T extends Element = HTMLElement>(selector: string): T {
  const el = document.querySelector<T>(selector);
  if (!el) throw new Error(`Landing page: ${selector} is missing`);
  return el;
}

export const sceneIds = Object.keys(SCENES) as SceneId[];
export const sceneEl = (id: SceneId) => find(`[data-scene="${id}"]`);
export const captionEl = (id: SceneId) => find(`[data-scene="${id}"] .caption`);
export const headerHeight = () => find(".site-header").offsetHeight;

/** `#download` and `#top` name scenes that share one pinned screen, so no browser can find them. */
export const sceneFor = (hash: string): SceneId | undefined =>
  hash === "#download" ? "download" : hash === "#top" ? "hero" : undefined;

/** Where the end of the story sits, in px from the top, if it has scrolled above `line`. */
export function readEnd(line: number): number | undefined {
  const { bottom } = find("#film").getBoundingClientRect();
  return bottom < line - 1 ? bottom : undefined;
}

/** Puts the end of the story back where it was after its height changed. */
export function restoreEnd(end: number): void {
  const { bottom } = find("#film").getBoundingClientRect();
  window.scrollBy({ top: bottom - end, behavior: "instant" });
}

/** The largest empty rectangle around a caption: above, below, left or right of it. */
export function freeSpace(width: number, height: number, header: number, caption: Rect): Rect {
  const air = Math.max(14, Math.min(width, height) * 0.035);
  const [right, bottom] = [caption.x + caption.w, caption.y + caption.h];
  const side = Math.min(caption.x, width - right, width * 0.06) > 0 ? Math.max(18, width * 0.045) : 18;
  const top = header + air * 0.5;
  const rooms: Rect[] = [
    { x: side, y: top, w: width - side * 2, h: caption.y - air - top },
    { x: side, y: bottom + air, w: width - side * 2, h: height - air - bottom - air },
    { x: side, y: top, w: caption.x - side * 1.6, h: height - air - top },
    { x: right + side * 0.6, y: top, w: width - side * 1.6 - right, h: height - air - top },
  ];
  const area = ({ w, h }: Rect) => Math.max(0, w) * Math.max(0, h);
  return rooms.reduce((best, room) => (area(room) > area(best) ? room : best));
}

/** Room for a scene's drawing on a screen this tall, whatever is in the way measured from the page. */
function roomFor(id: SceneId, height: number): Rect {
  const el = captionEl(id);
  const caption = { x: el.offsetLeft, y: el.offsetTop, w: el.offsetWidth, h: el.offsetHeight };
  return freeSpace(sceneEl(id).clientWidth, height, headerHeight(), caption);
}

export function readBox(el: HTMLElement, svg: SVGSVGElement, metrics: WordMetrics, still = false): Box {
  const free = Object.fromEntries(sceneIds.map((id) => [id, roomFor(id, sceneEl(id).clientHeight)]));
  return {
    width: el.clientWidth,
    height: el.clientHeight,
    floor: svg.getBoundingClientRect().height,
    free: free as Record<SceneId, Rect>,
    heard: metrics.heard,
    typed: metrics.typed,
    still,
  };
}

/** Whether every caption fits on one screen with room left for its drawing. */
export function sceneFits(id: SceneId, screen: number): boolean {
  const caption = captionEl(id);
  if (caption.offsetHeight > screen - headerHeight() - EDGE * 2) return false;
  const beside = Math.max(caption.offsetLeft, sceneEl(id).clientWidth - caption.offsetLeft - caption.offsetWidth);
  const under = screen - headerHeight() - caption.offsetHeight - EDGE * 3;
  return beside >= LEAST.w || under >= LEAST.h;
}

export const storyFits = (screen: number) => sceneIds.every((id) => sceneFits(id, screen));

/** The widths every row of words is built from. Read again when the fonts arrive. */
export function measureWords(): WordMetrics {
  const ctx = document.createElement("canvas").getContext("2d");
  if (!ctx) throw new Error("Landing page: no 2D canvas");
  const css = getComputedStyle(document.documentElement);
  ctx.font = `800 100px ${css.getPropertyValue("--font-body")}`;
  const width = (text: string) => ctx.measureText(text).width / 100;
  return {
    firstRest: width((WORDS[FIRST]?.raw ?? "").slice(1)),
    heard: WORDS.map(({ raw }) => width(raw)),
    typed: KEPT.map((i) => width(WORDS[i]?.clean ?? "")),
    letters: KEPT.map((i) => {
      const word = WORDS[i]?.clean ?? "";
      return Array.from({ length: word.length + 1 }, (_, n) => width(word.slice(0, n)));
    }),
  };
}

export function newCanvas(parent: Element): SVGSVGElement {
  const svg = document.createElementNS("http://www.w3.org/2000/svg", "svg");
  svg.setAttribute("aria-hidden", "true");
  svg.setAttribute("class", "drawing");
  parent.prepend(svg);
  return svg;
}
