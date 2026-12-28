// Pills are capsules: a segment with a radius. That makes real collisions between them cheap, so
// the falls and the bounces are simulated once per window size and then played by the scroll.
// A fixed step and no randomness: the same window always gets the same fall.
import type { Pose, Rect } from "./types.ts";

const STEP = 1 / 240;
/** One stored frame for this many steps. */
const KEEP = 4;

export interface Body extends Pose {
  vx: number;
  vy: number;
  va: number;
  /** Half the length of the segment inside the pill, and the pill's radius. */
  half: number;
  r: number;
  /** One over the mass and over the moment of inertia. Zero does not move. */
  im: number;
  ii: number;
}

export function bodyFrom(pose: Pose, fixed = false): Body {
  const r = pose.h / 2;
  const half = Math.max(0, pose.w / 2 - r);
  const mass = 4 * half * r + Math.PI * r * r;
  const inertia = (mass * (pose.w * pose.w + pose.h * pose.h)) / 14;
  return { ...pose, vx: 0, vy: 0, va: 0, half, r, im: fixed ? 0 : 1 / mass, ii: fixed ? 0 : 1 / inertia };
}

/** Poses of several pills over time. */
export class Track {
  private readonly frames: number[] = [];
  private readonly count: number;

  constructor(count: number) {
    this.count = count;
  }

  add(bodies: readonly { x: number; y: number; a: number }[]): void {
    for (const { x, y, a } of bodies) this.frames.push(x, y, a);
  }

  /** Writes where pill `index` is at `k`, from 0 (start) to 1 (end), into `out`. */
  read(index: number, k: number, out: Pose): void {
    const last = this.frames.length / (3 * this.count) - 1;
    const at = Math.min(1, Math.max(0, k)) * last;
    const from = Math.min(last, Math.floor(at));
    const next = Math.min(last, from + 1);
    out.x = this.mix(from, next, at - from, index, 0);
    out.y = this.mix(from, next, at - from, index, 1);
    out.a = this.mix(from, next, at - from, index, 2);
  }

  private mix(from: number, next: number, k: number, index: number, axis: number): number {
    const a = this.frames[(from * this.count + index) * 3 + axis] ?? 0;
    const b = this.frames[(next * this.count + index) * 3 + axis] ?? 0;
    return a + (b - a) * k;
  }
}

interface Hit {
  /** From b towards a. */
  nx: number;
  ny: number;
  px: number;
  py: number;
  depth: number;
}

/** The point of a pill's segment closest to (x, y), as a signed distance from its centre. */
function closest(body: Body, x: number, y: number): number {
  const along = (x - body.x) * Math.cos(body.a) + (y - body.y) * Math.sin(body.a);
  return Math.min(body.half, Math.max(-body.half, along));
}

function hitBetween(a: Body, ta: number, b: Body, tb: number): Hit | undefined {
  const [ax, ay] = [a.x + Math.cos(a.a) * ta, a.y + Math.sin(a.a) * ta];
  const [bx, by] = [b.x + Math.cos(b.a) * tb, b.y + Math.sin(b.a) * tb];
  const distance = Math.hypot(ax - bx, ay - by) || 0.001;
  const depth = a.r + b.r - distance;
  if (depth <= 0) return undefined;
  const [nx, ny] = [(ax - bx) / distance, (ay - by) / distance];
  return { nx, ny, px: bx + nx * (b.r - depth / 2), py: by + ny * (b.r - depth / 2), depth };
}

/** Where two pills touch: tested at the four ends, so stacked pills rest flat on each other. */
export function hits(a: Body, b: Body): Hit[] {
  const reach = a.half + a.r + b.half + b.r;
  if (Math.abs(a.x - b.x) > reach || Math.abs(a.y - b.y) > reach) return [];
  const found: Hit[] = [];
  for (const end of [-1, 1]) {
    const [ta, tb] = [a.half * end, b.half * end];
    const onB = closest(b, a.x + Math.cos(a.a) * ta, a.y + Math.sin(a.a) * ta);
    const onA = closest(a, b.x + Math.cos(b.a) * tb, b.y + Math.sin(b.a) * tb);
    for (const hit of [hitBetween(a, ta, b, onB), hitBetween(a, onA, b, tb)]) if (hit) found.push(hit);
  }
  return found;
}

const WALL: Body = { x: 0, y: 0, w: 0, h: 0, a: 0, vx: 0, vy: 0, va: 0, half: 0, r: 0, im: 0, ii: 0 };

function wallHits(body: Body, room: Rect): Hit[] {
  const found: Hit[] = [];
  for (const end of body.half > 0 ? [-1, 1] : [0]) {
    const x = body.x + Math.cos(body.a) * body.half * end;
    const y = body.y + Math.sin(body.a) * body.half * end;
    const add = (nx: number, ny: number, depth: number) => {
      if (depth > 0) found.push({ nx, ny, px: x - nx * body.r, py: y - ny * body.r, depth });
    };
    add(1, 0, room.x + body.r - x);
    add(-1, 0, x + body.r - room.x - room.w);
    add(0, 1, room.y + body.r - y);
    add(0, -1, y + body.r - room.y - room.h);
  }
  return found;
}

/** Slower than this (px/s), a touch is a rest, not a bounce. */
const QUIET = 90;

/** Pushes two pills apart where they touch. Returns how fast they met, in px/s. */
function push(a: Body, b: Body, hit: Hit, bounce: number, grip: number): number {
  const [ax, ay, bx, by] = [hit.px - a.x, hit.py - a.y, hit.px - b.x, hit.py - b.y];
  const along = (tx: number, ty: number) =>
    (a.vx - a.va * ay - b.vx + b.va * by) * tx + (a.vy + a.va * ax - b.vy - b.va * bx) * ty;
  const give = (tx: number, ty: number) =>
    a.im + b.im + (ax * ty - ay * tx) ** 2 * a.ii + (bx * ty - by * tx) ** 2 * b.ii;
  const speed = along(hit.nx, hit.ny);
  if (speed >= 0) return 0;
  const normal = (-(1 + (speed < -QUIET ? bounce : 0)) * speed) / give(hit.nx, hit.ny);
  shove(a, b, hit.nx * normal, hit.ny * normal, hit);
  const [tx, ty] = [-hit.ny, hit.nx];
  const wanted = -along(tx, ty) / give(tx, ty);
  const drag = Math.min(normal * grip, Math.max(-normal * grip, wanted));
  shove(a, b, tx * drag, ty * drag, hit);
  return -speed;
}

function shove(a: Body, b: Body, ix: number, iy: number, hit: Hit): void {
  a.vx += ix * a.im;
  a.vy += iy * a.im;
  a.va += ((hit.px - a.x) * iy - (hit.py - a.y) * ix) * a.ii;
  b.vx -= ix * b.im;
  b.vy -= iy * b.im;
  b.va -= ((hit.px - b.x) * iy - (hit.py - b.y) * ix) * b.ii;
}

function move(body: Body, gravity: number): void {
  body.vy += gravity * STEP;
  body.x += body.vx * STEP;
  body.y += body.vy * STEP;
  body.a += body.va * STEP;
}

/** A value on a spring: what a hit does to something that stays where it is. */
class Wobble {
  value = 0;
  private speed = 0;
  kick(speed: number): void {
    this.speed += speed;
  }
  step(): void {
    this.speed += (-this.value * 900 - this.speed * 22) * STEP;
    this.value += this.speed * STEP;
  }
}

interface Fall {
  /** One entry per falling pill, then one per pill that stays (its small dip when it is hit). */
  track: Track;
  seconds: number;
}

/**
 * The dropped words. Each hangs from one end for a moment, like a sign that lost a screw, swings
 * down, lets go, and bounces once on whatever it meets before it falls past the bottom.
 */
export function bakeFall(falling: readonly Pose[], staying: readonly Pose[], floor: number, gravity: number): Fall {
  const track = new Track(falling.length + staying.length);
  const still = staying.map((pose) => bodyFrom(pose, true));
  const dips = staying.map(() => new Wobble());
  const falls = falling.map((pose, i) => new Falling(pose, i, still, dips));
  const seconds = 1.9 + falling.length * Falling.DELAY;
  for (let step = 0; step * STEP < seconds; step += 1) {
    if (step % KEEP === 0) track.add([...falls.map((f) => f.body), ...dips.map((d) => ({ x: 0, y: d.value, a: 0 }))]);
    for (const fall of falls) if (fall.body.y < floor + fall.body.w) fall.step(step * STEP, gravity);
    for (const dip of dips) dip.step();
  }
  return { track, seconds };
}

class Falling {
  /** Seconds between one word coming loose and the next. */
  static readonly DELAY = 0.34;
  readonly body: Body;
  /** The end that still holds: 1 is the right one. */
  private readonly side: number;
  private readonly anchor: { x: number; y: number };
  private loose = false;
  private bounces = 0;
  private readonly touching = new Set<number>();

  private readonly order: number;
  private readonly still: Body[];
  private readonly dips: Wobble[];

  constructor(pose: Pose, order: number, still: Body[], dips: Wobble[]) {
    this.order = order;
    this.still = still;
    this.dips = dips;
    this.body = bodyFrom(pose);
    this.side = order % 2 === 0 ? 1 : -1;
    const arm = Math.max(this.body.half, this.body.r * 0.5) * this.side;
    this.anchor = { x: pose.x + Math.cos(pose.a) * arm, y: pose.y + Math.sin(pose.a) * arm };
  }

  step(time: number, gravity: number): void {
    if (time < this.order * Falling.DELAY) return;
    if (!this.loose) this.swing(gravity);
    else {
      this.bounce();
      move(this.body, gravity);
    }
  }

  private swing(gravity: number): void {
    const { body, side, anchor } = this;
    const [dx, dy] = [body.x - anchor.x, body.y - anchor.y];
    const arm = dx * dx + dy * dy;
    body.va += ((gravity * dx) / (arm + (body.w * body.w + body.h * body.h) / 14)) * STEP;
    const turn = body.va * STEP;
    body.a += turn;
    body.x = anchor.x + dx * Math.cos(turn) - dy * Math.sin(turn);
    body.y = anchor.y + dx * Math.sin(turn) + dy * Math.cos(turn);
    if (body.a * -side < 1.25) return;
    this.loose = true;
    body.vx = -body.va * (body.y - anchor.y);
    body.vy = body.va * (body.x - anchor.x);
    this.still.forEach((other, i) => {
      if (hits(body, other).length > 0) this.touching.add(i);
    });
  }

  /** It falls in front of the pills it swung over, and in front of everything after two bounces. */
  private bounce(): void {
    this.still.forEach((other, i) => {
      const found = hits(this.body, other);
      if (found.length === 0) this.touching.delete(i);
      if (found.length === 0 || this.touching.has(i) || this.bounces >= 2) return;
      const speed = Math.max(...found.map((hit) => push(this.body, other, hit, 0.42, 0.5)));
      this.touching.add(i);
      this.bounces += 1;
      this.dips[i]?.kick(Math.min(260, speed * 0.32));
    });
  }
}

interface Tumble {
  /** One entry per pill, then one for the shake of the room itself. */
  track: Track;
  seconds: number;
}

/** The words inside the computer: thrown at the walls, they bounce back and settle at the bottom. */
export function bakeTumble(poses: readonly Pose[], room: Rect, gravity: number): Tumble {
  const seconds = 3.6;
  const bodies = poses.map((pose) => bodyFrom(pose));
  const track = new Track(bodies.length + 1);
  const shake = [new Wobble(), new Wobble()] as const;
  throwOutwards(bodies, room, gravity);
  for (let step = 0; step * STEP < seconds; step += 1) {
    const time = step * STEP;
    if (step % KEEP === 0) track.add([...bodies, { x: shake[0].value, y: shake[1].value, a: 0 }]);
    for (const body of bodies) move(body, gravity * Math.min(1, time * 2.2));
    settle(bodies, room, shake, time);
    // Air gets thicker towards the end, so nothing trembles in the picture people read.
    const calm = Math.exp(-STEP * (time < 2.4 ? 0.2 : 0.2 + (time - 2.4) * 9));
    for (const body of bodies) {
      body.vx *= calm;
      body.vy *= calm;
      body.va *= calm;
    }
    for (const wobble of shake) wobble.step();
  }
  return { track, seconds };
}

function throwOutwards(bodies: readonly Body[], room: Rect, gravity: number): void {
  const speed = Math.sqrt(gravity * room.h) * 1.15;
  bodies.forEach((body, i) => {
    const angle = -2.7 + (i * 2.25) / Math.max(1, bodies.length - 1);
    body.vx = Math.cos(angle) * speed;
    body.vy = Math.sin(angle) * speed * 0.75;
    body.va = (i % 2 === 0 ? 1 : -1) * (0.8 + (i % 3) * 0.4);
  });
}

function settle(bodies: readonly Body[], room: Rect, shake: readonly [Wobble, Wobble], time: number): void {
  const bounce = time < 1.4 ? 0.5 : 0.15;
  for (let round = 0; round < 6; round += 1) {
    bodies.forEach((body, i) => {
      for (const hit of wallHits(body, room)) {
        const speed = push(body, WALL, hit, bounce, 0.22);
        if (round === 0 && speed > 200) shakeBy(shake, hit, speed / 26);
        part(body, WALL, hit);
      }
      for (const other of bodies.slice(i + 1)) {
        for (const hit of hits(body, other)) {
          push(body, other, hit, bounce * 0.7, 0.16);
          part(body, other, hit);
        }
      }
    });
  }
}

function shakeBy(shake: readonly [Wobble, Wobble], hit: Hit, speed: number): void {
  shake[0].kick(-hit.nx * Math.min(90, speed));
  shake[1].kick(-hit.ny * Math.min(90, speed));
}

/** Moves two overlapping pills apart, a little at a time. */
function part(a: Body, b: Body, hit: Hit): void {
  const share = (Math.max(0, hit.depth - 0.3) * 0.25) / (a.im + b.im);
  a.x += hit.nx * share * a.im;
  a.y += hit.ny * share * a.im;
  b.x -= hit.nx * share * b.im;
  b.y -= hit.ny * share * b.im;
}
