// One instant of the story: the scroll position plus the little life added on top of it.
export interface Moment {
  s: number;
  /** Seconds, for ambient movement only. */
  time: number;
  /** 0 when everything should hold still, 1 when moving freely. */
  life: number;
  /** 0 to 1: how much the pointer is stirring things. */
  energy: number;
  /** 0 to 1: the capsule dropping into its stand when the page opens. */
  intro: number;
}

export const stillAt = (s: number): Moment => ({ s, time: 0, life: 0, energy: 0, intro: 1 });

/** How loud the pretend voice is, 0 to 1. Three waves that never line up, so it does not loop. */
export function voiceAt(time: number): number {
  const wave = Math.sin(time * 7.3) * 0.5 + Math.sin(time * 11.9 + 1.3) * 0.32 + Math.sin(time * 3.1 + 0.4) * 0.38;
  return Math.max(0, Math.min(1, 0.45 + wave * 0.6));
}
