import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { test } from "node:test";
import { drawings, publicFile } from "../scripts/draw-logo.ts";
import { SPOKEN, TYPED } from "../src/story/words.ts";

const page = readFileSync(new URL("../index.html", import.meta.url), "utf8");
const spec = readFileSync(new URL("../../docs/specs/landing-page.md", import.meta.url), "utf8");

test("the pills, the page and the spec tell the same before and after", () => {
  assert.equal(SPOKEN, "um can we move the the meeting uh to three question mark");
  assert.equal(TYPED, "Can we move the meeting to three?");
  for (const text of [page, spec]) {
    assert.ok(text.includes(SPOKEN));
    assert.ok(text.includes(TYPED));
  }
});

test("nothing a visitor reads has an em dash", () => {
  assert.ok(!page.includes("\u2014") && !page.includes("&mdash;"));
});

test("the logo files are the shapes of the story", () => {
  for (const [name, content] of Object.entries(drawings)) {
    assert.equal(readFileSync(publicFile(name), "utf8"), content, `${name} is old: run pnpm logo`);
  }
});
