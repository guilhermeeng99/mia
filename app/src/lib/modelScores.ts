import type { WhisperModel } from "./stt";

/** One 0–10 score; `measured` is false while it is still an estimate (shown with "≈"). */
export interface Score {
  value: number;
  measured: boolean;
}

export interface ModelScores {
  precision: Score;
  speed: Score;
  lightness: Score;
  overall: Score;
}

/** The colour bands of the Models view: 8–10, 6–8, 4–6, below 4. */
export type ScoreBand = "high" | "good" | "fair" | "low";

/**
 * Facts behind a model's scores (docs/specs/speech-to-text.md, rule 19). `errorRate` is
 * words wrong per 100 on pt-BR FLEURS, `null` until measured — `precisionEstimate`
 * stands in meanwhile. `speedGpu` / `speedCpu` score a 14 s phrase (0–10) on the GPU
 * and CPU builds. Replacing an estimate with a measurement = editing this table.
 */
interface ScoreFacts {
  errorRate: number | null;
  precisionEstimate: number;
  speedGpu: number;
  speedCpu: number;
  speedMeasured: boolean;
}

const FACTS: Record<string, ScoreFacts> = {
  small: {
    errorRate: null,
    precisionEstimate: 4,
    speedGpu: 9.5,
    speedCpu: 8,
    speedMeasured: false,
  },
  medium: {
    errorRate: null,
    precisionEstimate: 5.5,
    speedGpu: 8,
    speedCpu: 4,
    speedMeasured: false,
  },
  "large-v3-turbo": {
    errorRate: null,
    precisionEstimate: 7,
    speedGpu: 9,
    speedCpu: 4.5,
    speedMeasured: false,
  },
  "large-v3": {
    errorRate: 3.37,
    precisionEstimate: 7,
    speedGpu: 7,
    speedCpu: 2,
    speedMeasured: false,
  },
  "cohere-transcribe-2-nano": {
    errorRate: 3.55,
    precisionEstimate: 7,
    speedGpu: 10,
    speedCpu: 9.5,
    speedMeasured: true,
  },
  "cohere-transcribe-2": {
    errorRate: 2.57,
    precisionEstimate: 9,
    speedGpu: 9,
    speedCpu: 5,
    speedMeasured: true,
  },
};

/** Whisper covers ~99 languages; the catalog reports `languages: null` for "any". */
export const WHISPER_LANGUAGE_COUNT = 99;

const WEIGHTS = { precision: 0.6, speed: 0.2, lightness: 0.2 } as const;

/** The lowest measured error rate: that model's precision is 10, the others scale from it. */
const BEST_ERROR_RATE = Math.min(
  ...Object.values(FACTS).flatMap((f) => (f.errorRate === null ? [] : [f.errorRate])),
);

function precisionOf(facts: ScoreFacts): Score {
  if (facts.errorRate === null) return { value: facts.precisionEstimate, measured: false };
  return { value: (10 * BEST_ERROR_RATE) / facts.errorRate, measured: true };
}

/**
 * The 0–10 scores of `model`, or `null` for a model without facts. `onGpu` picks the
 * speed it has on this PC right now; `smallestMb` is the smallest offered download
 * (lightness 10).
 */
export function modelScores(
  model: WhisperModel,
  onGpu: boolean,
  smallestMb: number,
): ModelScores | null {
  const facts = FACTS[model.id];
  if (!facts) return null;
  const precision = precisionOf(facts);
  const speed = { value: onGpu ? facts.speedGpu : facts.speedCpu, measured: facts.speedMeasured };
  const lightness = { value: Math.min(10, (10 * smallestMb) / model.sizeMb), measured: true };
  const overall = {
    value:
      WEIGHTS.precision * precision.value +
      WEIGHTS.speed * speed.value +
      WEIGHTS.lightness * lightness.value,
    measured: precision.measured && speed.measured,
  };
  return { precision, speed, lightness, overall };
}

export function scoreBand(value: number): ScoreBand {
  if (value >= 8) return "high";
  if (value >= 6) return "good";
  if (value >= 4) return "fair";
  return "low";
}

/** 6.28 → "6,3" (pt-BR) / "6.3" (en-US); whole numbers drop the decimal ("10"). */
export function formatScore(value: number, locale: string): string {
  const rounded = Math.round(value * 10) / 10;
  return new Intl.NumberFormat(locale, { maximumFractionDigits: 1 }).format(rounded);
}

/** 466 → "466 MB", 1500 → "1,5 GB" in the UI locale. */
export function formatSizeMb(mb: number, locale: string): string {
  if (mb < 1000) return `${mb} MB`;
  return `${new Intl.NumberFormat(locale, { maximumFractionDigits: 1 }).format(mb / 1000)} GB`;
}
