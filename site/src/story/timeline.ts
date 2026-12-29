// The story's clock. Everything here is a pure function of `s`, the scroll position in
// screens, which is why scrolling back plays the whole page in reverse for free.

export const clamp01 = (x: number) => Math.min(1, Math.max(0, x));
export const lerp = (a: number, b: number, k: number) => a + (b - a) * k;

/** 0 before `from`, 1 after `to`, straight in between. */
export const progress = (x: number, from: number, to: number) => clamp01((x - from) / (to - from));

/** 0 before `from`, 1 after `to`, eased in between. */
export function ramp(x: number, from: number, to: number): number {
  const k = progress(x, from, to);
  return k * k * (3 - 2 * k);
}

/** Like `ramp`, but it shoots a little past 1 and comes back, as a thing with some spring does. */
export function spring(x: number, from: number, to: number, over = 1.4): number {
  const k = progress(x, from, to) - 1;
  return 1 + (over + 1) * k * k * k + over * k * k;
}

export type SceneId = "hero" | "hold" | "speak" | "clean" | "type" | "local" | "download";

interface Scene {
  /** Caption window: starts to show, fully shown, starts to leave, gone. */
  window: readonly [number, number, number, number];
  /** Where the scene reads best: used for links, keyboard focus and the still layout. */
  rest: number;
}

/** Scroll length of the film, in screens. The stage unpins after it. */
export const FILM_END = 12.3;

export const SCENES: Record<SceneId, Scene> = {
  hero: { window: [-2, -1, 0.15, 0.38], rest: 0 },
  hold: { window: [0.85, 1.1, 1.85, 2.05], rest: 1.7 },
  speak: { window: [2.3, 2.55, 4.35, 4.55], rest: 4.25 },
  clean: { window: [4.7, 4.95, 6.5, 6.7], rest: 6.35 },
  type: { window: [6.95, 7.2, 9.68, 9.88], rest: 8.35 },
  local: { window: [10.26, 10.51, 11.2, 11.4], rest: 11.05 },
  download: { window: [11.92, 12.17, 98, 99], rest: FILM_END },
};

/** Opacity of a scene's caption at `s`. */
export function captionOpacity(id: SceneId, s: number): number {
  const [a, b, c, d] = SCENES[id].window;
  return ramp(s, a, b) * (1 - ramp(s, c, d));
}

/** When each thing happens. Steps of the same story, so they live side by side. */
export const BEATS = {
  /** The letters turn into keys. */
  keys: [0.2, 1.05],
  press: [1.2, 1.5],
  /** The keys and the microphone move down to make room for the words. */
  tuck: [1.95, 2.45],
  /** Each word leaves the capsule as a bar: first word, delay per word, time each takes. */
  emit: [2.28, 0.045, 0.42],
  /** The whole wave sinks to the line of the last words, so no bar stands where a word lands. */
  sink: [3.24, 3.46],
  /** Each bar rises to its row and opens into a pill with its word. */
  open: [3.36, 0.045, 0.38],
  release: [4.45, 4.6],
  leave: [4.55, 5],
  fall: [4.9, 5.85],
  mark: [5.45, 5.8],
  close: [5.8, 6.15],
  capital: [6, 6.25],
  window: [6.55, 7],
  /** The sentence goes under the window and waits there, the last word first. */
  wait: [6.55, 0.026, 0.26],
  /** Each word goes from its pill to the cursor. */
  type: [7.15, 0.1, 0.2],
  /** With nothing left to type, the window moves to the middle. */
  settle: [8.1, 8.3],
  chat: [8.42, 8.62],
  notes: [9.06, 9.26],
  /** Each word gets its pill back, where it stands. */
  wrap: [9.7, 0.01, 0.12],
  screen: [9.92, 10.33],
  /** The words spread out in the screen before they are thrown. */
  inside: [9.92, 0.022, 0.25],
  bounce: [10.33, 11.2],
  gather: [11.2, 11.8],
  finish: [11.35, 12.02],
} as const;
