// When each word is typed. A pill flies to the cursor, and then the cursor goes through it one
// letter at a time: what it has passed is plain text, what is left is still in the pill.
import { BEATS, clamp01, progress } from "./timeline.ts";
import { KEPT } from "./words.ts";

/** Share of a word's time spent on the way to the cursor. The rest is for its letters. */
const FLIGHT = 0.62;

/** The mark touches the word before it, so it waits until all of that word is out. */
const MARK_WAITS = 0.05;

/** Sums of decimals fall a hair short of 1, and the last letter must not be left behind. */
const ALL = 1 + 1e-9;

const [START, DELAY, LENGTH] = BEATS.type;

const startOf = (j: number) => START + DELAY * j + (j === KEPT.length - 1 ? MARK_WAITS : 0);

/** How far word `j` is on its way to the cursor, 0 to 1. */
export const flightOf = (j: number, s: number) => progress(s, startOf(j), startOf(j) + LENGTH * FLIGHT);

/** How much of word `j` is typed, 0 to 1. */
export const typedOf = (j: number, s: number) =>
  clamp01(progress(s, startOf(j) + LENGTH * FLIGHT, startOf(j) + LENGTH) * ALL);

/** How many of a word's `count` letters are out: a letter is typed or it is not. */
export const lettersOf = (typed: number, count: number) => Math.floor(typed * count);
