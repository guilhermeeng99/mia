import { expect, test } from "bun:test";
import { modelScores } from "../src/lib/modelScores";
import type { WhisperModel } from "../src/lib/stt";

const tiny: WhisperModel = {
  id: "tinyasr",
  label: "TinyASR",
  engine: "tinyAsr",
  sizeMb: 68,
  downloaded: true,
  recommended: false,
  languages: ["pt", "hi", "en", "si", "zh"],
  missingPacks: { hi: 31 },
  supportsBias: true,
};

test("the language filter changes the benchmark and the overall score", () => {
  const pt = modelScores(tiny, false, "pt");
  const hi = modelScores(tiny, false, "hi");
  expect(pt?.precision?.value).toBeCloseTo(9.347, 3);
  expect(hi?.precision?.value).toBeCloseTo(8.963, 3);
  expect(hi?.overall?.value).toBeCloseTo(9.3778, 4);
  expect(modelScores(tiny, false, "zh")?.evidence?.metric).toBe("CER");
  expect(modelScores({ ...tiny, id: "large-v3-turbo" }, true, "hi")?.evidence?.rate).toBe(30.26);
});

test("automatic, unmeasured and incompatible languages never borrow a score", () => {
  for (const code of ["auto", "si", "de"]) {
    const result = modelScores(tiny, false, code);
    expect(result?.overall).toBeNull();
    expect(result?.precision).toBeNull();
    expect(result?.speed.value).toBe(10);
  }
});
