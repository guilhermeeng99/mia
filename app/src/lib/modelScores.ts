import { benchmark } from "./benchmarks";
import type { WhisperModel } from "./stt";

/** One 0–10 score; `measured` is false while it is still an estimate (shown with "≈"). */
export interface Score {
  value: number;
  measured: boolean;
}

export interface ModelScores {
  precision: Score | null;
  evidence: ReturnType<typeof benchmark>;
  speed: Score;
  lightness: Score;
  overall: Score | null;
}

/** The colour bands of the Models view: 8–10, 6–8, 4–6, below 4. */
export type ScoreBand = "high" | "good" | "fair" | "low";

interface ScoreFacts {
  speedGpu: number;
  speedCpu: number;
  speedMeasured: boolean;
}

const FACTS: Record<string, ScoreFacts> = {
  "large-v3-turbo": {
    speedGpu: 9,
    speedCpu: 4.5,
    speedMeasured: false,
  },
  "cohere-transcribe-2-nano": {
    speedGpu: 10,
    speedCpu: 9.5,
    speedMeasured: true,
  },
  "cohere-transcribe-2": {
    speedGpu: 9,
    speedCpu: 5,
    speedMeasured: true,
  },
  tinyasr: {
    speedGpu: 10,
    speedCpu: 10,
    speedMeasured: true,
  },
};

/** Lightness is 10 up to this download (Cohere Nano, the recommended model). Fixed, so that a
 * smaller model does not lower every other model's score. */
const REFERENCE_SIZE_MB = 481;

const WEIGHTS = { precision: 0.6, speed: 0.2, lightness: 0.2 } as const;

/**
 * The 0–10 scores of `model`, or `null` for a model without facts. `onGpu` picks the
 * speed it has on this PC right now.
 */
export function modelScores(
  model: WhisperModel,
  onGpu: boolean,
  language: string,
): ModelScores | null {
  const facts = FACTS[model.id];
  if (!facts) return null;
  const evidence = model.languages.includes(language) ? benchmark(model.id, language) : null;
  // An absolute scale avoids awarding 10 to the only measured model.
  const precision = evidence
    ? { value: Math.max(0, 10 - evidence.rate / 10), measured: true }
    : null;
  const speed = { value: onGpu ? facts.speedGpu : facts.speedCpu, measured: facts.speedMeasured };
  const lightness = {
    value: Math.min(10, (10 * REFERENCE_SIZE_MB) / model.sizeMb),
    measured: true,
  };
  const overall = precision && {
    value:
      WEIGHTS.precision * precision.value +
      WEIGHTS.speed * speed.value +
      WEIGHTS.lightness * lightness.value,
    measured: precision.measured && speed.measured,
  };
  return { evidence, precision, speed, lightness, overall };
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
