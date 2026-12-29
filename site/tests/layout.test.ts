import assert from "node:assert/strict";
import { test } from "node:test";
import { buildGeometry, type Geometry, placed } from "../src/story/geometry.ts";
import { MIC_BOUNDS } from "../src/story/logo.ts";
import { bodyFrom, hits } from "../src/story/physics.ts";
import { BEATS } from "../src/story/timeline.ts";
import type { Pose, Rect } from "../src/story/types.ts";
import { DROPPED, KEPT } from "../src/story/words.ts";
import { boxFor, HEADER, SIZES } from "./boxes.ts";
import { drawn, type Mark } from "./paper.ts";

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
    for (const pose of [...g.heard, ...g.clean, ...g.bars, ...g.sunk]) assert.ok(inside(pose, screen, 0), name);
  }
});

/** Whether all of a box is inside another. */
const within = (box: Rect, room: Rect, slack = 0.5) =>
  box.x >= room.x - slack &&
  box.y >= room.y - slack &&
  box.x + box.w <= room.x + room.w + slack &&
  box.y + box.h <= room.y + room.h + slack;

test("each window stays in its room, and its parts and its words inside it", () => {
  for (const { name, box, g } of layouts) {
    const widths = box.typed;
    for (const { title, frame, field, parts, font, words } of g.apps.windows) {
      const where = `${name} ${title}`;
      assert.ok(within(frame, box.free.type), `${where}: the window`);
      for (const part of [field, ...parts]) assert.ok(within(part, frame), `${where}: a part`);
      words.forEach(({ x, y }, j) => {
        const w = (widths[j] ?? 0) * font;
        assert.ok(within({ x: x - w / 2, y: y - font / 2, w, h: font }, field, -0.2 * font), `${where}: word ${j}`);
      });
    }
  }
});

test("the sentence is large in every window", () => {
  for (const { name, box, g } of layouts) {
    const smallest = Math.min(...g.apps.windows.map(({ font }) => font));
    assert.ok(smallest >= Math.min(36, box.width * 0.066), `${name}: ${smallest.toFixed(1)}px`);
  }
});

test("the words wait under the window, on the screen and in the lines they will be typed in", () => {
  for (const { name, box, g } of layouts) {
    const { queue, lift, windows } = g.apps;
    const [mail] = windows;
    assert.ok(mail, name);
    const under = { x: 0, y: mail.frame.y - lift + mail.frame.h, w: box.width, h: box.height };
    assert.ok(mail.frame.y - lift >= box.free.type.y - 0.5, `${name}: the window is under the caption`);
    queue.poses.forEach((pose, j) => {
      assert.ok(inside(pose, under, 0) && pose.y + pose.h / 2 <= box.height, `${name}: word ${j} waits`);
      const sameLine = Math.abs((mail.words[j]?.y ?? 0) - (mail.words[0]?.y ?? 0)) < 1;
      assert.equal(Math.abs(pose.y - (queue.poses[0]?.y ?? 0)) < 1, sameLine, `${name}: line of word ${j}`);
    });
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

/** A shape's box with its outline, as it lies. */
const poseOf = ({ x, y, w, h, angle, stroke }: Mark): Pose => ({ x, y, w: w + stroke, h: h + stroke, a: angle });

test("what leaves a phone goes below the screen it has without the address bar", () => {
  for (const [width, height, floor] of [[360, 640, 740], [390, 754, 844], [412, 805, 915]] as const) {
    const [name, box] = [`${width}x${height}`, boxFor(width, height, floor)];
    const [g, paint] = [buildGeometry(box), drawn(box)];
    const below = (top: number, what: string) => assert.ok(top >= floor, `${name}: ${what} stops at ${top.toFixed(1)}`);
    below(Math.min(g.away.left.y, g.away.right.y), "a key");
    below(placed(MIC_BOUNDS, g.away.mic).y, "the microphone");
    DROPPED.forEach((_, i) => {
      const pose = { ...(g.heard[DROPPED[i] ?? 0] ?? nowhere()) };
      g.fall.read(i, 1, pose);
      below(pose.y - reach(pose)[1], "a word");
    });
    // The capsule waits there for its turn to be a window, and the laptop's base for the screen.
    for (const [s, kind] of [[BEATS.window[0], "capsule"], [BEATS.screen[0], "tone-butter"]] as const) {
      const mark = paint(s).find((other) => other.kind.includes(kind));
      assert.ok(mark, `${name}: ${kind} is drawn`);
      below(poseOf(mark).y - poseOf(mark).h / 2, kind);
    }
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

test("the words stay off the laptop's edge until they are back in the capsule", () => {
  for (const [width, height] of [...SIZES, [390, 754], [844, 390], [1366, 625]] as const) {
    const paint = drawn(boxFor(width, height));
    for (let s = BEATS.gather[0]; s <= BEATS.finish[1]; s += 0.005) {
      const marks = paint(s);
      const edge = marks.find(({ kind }) => kind.includes("capsule"));
      assert.ok(edge);
      const [w, h] = [edge.w - edge.stroke, edge.h - edge.stroke];
      const room = { x: edge.x - w / 2, y: edge.y - h / 2, w, h };
      for (const pill of marks.filter(({ kind }) => kind.includes("pill"))) {
        assert.ok(inside(poseOf(pill), room, 0), `${width}x${height} at ${s.toFixed(3)}`);
      }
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
