// The page as the tests see it: window sizes, and captions where the page puts them.
import type { Box } from "../src/story/geometry.ts";
import { freeSpace } from "../src/story/page.ts";
import type { SceneId } from "../src/story/timeline.ts";
import type { Rect } from "../src/story/types.ts";
import { KEPT, WORDS } from "../src/story/words.ts";
import { widthOf } from "./paper.ts";

export const HEADER = 64;

/** Captions about as big as the real ones, where the page puts them. The drawing ends at `floor`: lower
 * than the stage on a phone that can hide its address bar. */
export function boxFor(width: number, height: number, floor = height): Box {
  const beside = width >= 700 && width / height > 1.05;
  const text = Math.min(width - 40, 620);
  const top: Rect = { x: (width - text) / 2, y: HEADER + 14, w: text, h: 130 };
  const low = (h: number): Rect => ({ x: (width - text) / 2, y: height - 30 - h, w: text, h });
  const side = (x: number, h: number): Rect => ({ x, y: (height + HEADER - h) / 2, w: width * 0.36, h });
  const captions: Record<SceneId, Rect> = {
    hero: low(230),
    hold: top,
    speak: top,
    clean: top,
    type: beside ? side(width * 0.05, 240) : top,
    local: beside ? side(width * 0.59, 220) : low(150),
    download: beside ? side(width * 0.59, 380) : low(width < 500 ? 460 : 390),
  };
  const free = Object.fromEntries(
    Object.entries(captions).map(([id, caption]) => [id, freeSpace(width, height, HEADER, caption)]),
  ) as Record<SceneId, Rect>;
  return {
    width,
    height,
    floor,
    free,
    heard: WORDS.map(({ raw }) => widthOf(raw)),
    typed: KEPT.map((i) => widthOf(WORDS[i]?.clean ?? "")),
  };
}

export const SIZES = [[360, 740], [390, 844], [820, 1180], [1024, 768], [1440, 900], [1920, 1080], [2560, 1300]] as const;
