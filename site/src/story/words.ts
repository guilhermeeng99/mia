// What is said and what is typed. The pairs are the real output of `clean()` in
// app/src-tauri/src/cleanup.rs with the language set to English and its default options: run it
// again before changing a word.

/** The names of the flat fills in styles.css. */
export type Fill = "sky" | "lemon" | "spring" | "lavender" | "mint" | "orange" | "white" | "butter";

interface Word {
  /** As it was heard. */
  raw: string;
  /** As it is typed, or undefined when the word is dropped. */
  clean?: string;
  fill: Fill;
  /** How loud it was said, 0 to 1: the height of its bar in the sound wave. */
  loud: number;
}

export const WORDS: readonly Word[] = [
  { raw: "um", fill: "lemon", loud: 0.42 },
  { raw: "can", clean: "Can", fill: "sky", loud: 0.74 },
  { raw: "we", clean: "we", fill: "mint", loud: 0.5 },
  { raw: "move", clean: "move", fill: "orange", loud: 1 },
  { raw: "the", clean: "the", fill: "lavender", loud: 0.4 },
  { raw: "the", fill: "spring", loud: 0.34 },
  { raw: "meeting", clean: "meeting", fill: "lemon", loud: 0.88 },
  { raw: "uh", fill: "sky", loud: 0.3 },
  { raw: "to", clean: "to", fill: "spring", loud: 0.46 },
  { raw: "three", clean: "three", fill: "mint", loud: 0.94 },
  { raw: "question mark", clean: "?", fill: "lavender", loud: 0.62 },
];

/** The words that stay, by their place in `WORDS`, in reading order. */
export const KEPT: readonly number[] = WORDS.flatMap((word, i) => (word.clean ? [i] : []));
/** The words that fall. */
export const DROPPED: readonly number[] = WORDS.flatMap((word, i) => (word.clean ? [] : [i]));

export const FIRST = KEPT[0] ?? 0;
export const MARK = WORDS.length - 1;

export const SPOKEN = WORDS.map((word) => word.raw).join(" ");
export const TYPED = KEPT.map((i) => (i === MARK ? "" : " ") + (WORDS[i]?.clean ?? "")).join("").trim();
