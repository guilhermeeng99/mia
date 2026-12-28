import assert from "node:assert/strict";
import { test } from "node:test";
import { type Box, buildGeometry, type Geometry } from "../src/story/geometry.ts";
import { freeSpace } from "../src/story/page.ts";
import { bodyFrom, hits } from "../src/story/physics.ts";
import type { SceneId } from "../src/story/timeline.ts";
import type { Pose, Rect } from "../src/story/types.ts";
import { DROPPED, KEPT, WORDS } from "../src/story/words.ts";

const HEADER = 64;
const widthOf = (text: string) => text.length * 0.58;

/** Captions about as big as the real ones, where the page puts them. */
function boxFor(width: number, height: number): Box {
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
    download: beside ? side(width * 0.59, 380) : low(390),
  };
  const free = Object.fromEntries(
    Object.entries(captions).map(([id, caption]) => [id, freeSpace(width, height, HEADER, caption)]),
  ) as Record<SceneId, Rect>;
  return {
    width,
    height,
    free,
    heard: WORDS.map(({ raw }) => widthOf(raw)),
    typed: KEPT.map((i) => widthOf(WORDS[i]?.clean ?? "")),
  };
}

const SIZES = [[360, 740], [390, 844], [820, 1180], [1024, 768], [1440, 900], [1920, 1080], [2560, 1300]] as const;
const layouts = SIZES.map(([w, h]) => ({ name: `${w}x${h}`, box: boxFor(w, h), g: buildGeometry(boxFor(w, h)) }));
const nowhere = (): Pose => ({ x: 0, y: 0, w: 0, h: 0, a: 0 });

/** Half the size of a tilted capsule, lying or upright, along x and y. */
function reach({ w, h, a }: Pose): [number, number] {
  const r = Math.min(w, h) / 2;
  const [along, across] = [w / 2 - r, h / 2 - r];
  const [cos, sin] = [Math.abs(Math.cos(a)), Math.abs(Math.sin(a))];
  return [cos * along + sin * across + r, sin * along + cos * across + r];
}

function inside(pose: Pose, room: Rect, slack: number): boolean {
  const [dx, dy] = reach(pose);
  return (
    pose.x - dx >= room.x - slack &&
    pose.x + dx <= room.x + room.w + slack &&
    pose.y - dy >= room.y - slack &&
    pose.y + dy <= room.y + room.h + slack
  );
}

test("every word stays on the screen, as heard and as tidied up", () => {
  for (const { name, box, g } of layouts) {
    const screen = { x: 0, y: HEADER, w: box.width, h: box.height - HEADER };
    for (const pose of [...g.heard, ...g.clean, ...g.bars, ...g.waiting]) assert.ok(inside(pose, screen, 0), name);
  }
});

test("the parts of each window stay inside its frame", () => {
  for (const { name, g } of layouts) {
    for (const { title, parts } of g.apps.windows) {
      for (const part of parts) assert.ok(inside(part, g.apps.frame, 0), `${name} ${title}`);
    }
  }
});

test("the three words that drop out fall past the bottom, whole", () => {
  for (const { name, box, g } of layouts) {
    DROPPED.forEach((_, i) => {
      const start = nowhere();
      const pose = nowhere();
      Object.assign(start, g.heard[DROPPED[i] ?? 0]);
      Object.assign(pose, start);
      g.fall.read(i, 0, pose);
      assert.ok(Math.hypot(pose.x - start.x, pose.y - start.y) < 1, `${name}: starts where it was`);
      g.fall.read(i, 1, pose);
      assert.ok(pose.y - reach(pose)[1] >= box.height, `${name}: ends at ${pose.y}`);
    });
  }
});

/** Every word of the tumble at one moment. */
const tumbleAt = (g: Geometry, k: number): Pose[] =>
  KEPT.map((_, j) => {
    const pose = { ...(g.ready[j] ?? nowhere()) };
    g.tumble.read(j, k, pose);
    return pose;
  });

test("nothing gets out of the laptop", () => {
  for (const { name, g } of layouts) {
    for (let k = 0; k <= 1; k += 1 / 240) {
      for (const pose of tumbleAt(g, k)) assert.ok(inside(pose, g.screen, 0), `${name} at ${k.toFixed(3)}`);
    }
  }
});

test("the words come to rest beside each other, not through each other", () => {
  for (const { name, g } of layouts) {
    const bodies = tumbleAt(g, 1).map((pose) => bodyFrom(pose));
    bodies.forEach((a, i) => {
      for (const b of bodies.slice(i + 1)) {
        for (const { depth } of hits(a, b)) assert.ok(depth < a.h * 0.12, `${name}: ${depth.toFixed(1)} of ${a.h.toFixed(1)}`);
      }
    });
  }
});

test("the same window always plays the same fall, forwards or backwards", () => {
  const [again, first] = [buildGeometry(boxFor(1440, 900)), layouts.find(({ name }) => name === "1440x900")?.g];
  assert.ok(first);
  const steps = Array.from({ length: 50 }, (_, i) => i / 49);
  const forwards = steps.map((k) => tumbleAt(first, k));
  const backwards = [...steps].reverse().map((k) => tumbleAt(again, k)).reverse();
  assert.deepEqual(forwards, backwards);
});
