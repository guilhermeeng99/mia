// Small helpers to draw with SVG: a shape that only touches the page when something changed.
import type { Pose, Rect } from "./types.ts";
import { lerp } from "./timeline.ts";

const SVG = "http://www.w3.org/2000/svg";

export class Shape {
  private readonly last = new Map<string, string | number>();
  readonly el: SVGElement;

  constructor(tag: "rect" | "path" | "text" | "g", parent: SVGElement, className = "") {
    this.el = document.createElementNS(SVG, tag);
    if (className) this.el.setAttribute("class", className);
    parent.append(this.el);
  }

  set(name: string, value: string | number): this {
    if (this.last.get(name) === value) return this;
    this.last.set(name, value);
    this.el.setAttribute(name, typeof value === "number" ? value.toFixed(2) : value);
    return this;
  }

  text(value: string): this {
    if (this.last.get("#text") === value) return this;
    this.last.set("#text", value);
    this.el.textContent = value;
    return this;
  }

  show(visible: boolean): this {
    return this.set("visibility", visible ? "visible" : "hidden");
  }

  /** A rounded rectangle by its top left corner. */
  rect({ x, y, w, h }: Rect, r: number, stroke: number): this {
    this.set("x", x).set("y", y).set("width", Math.max(0, w)).set("height", Math.max(0, h));
    return this.set("rx", Math.max(0, Math.min(r, w / 2, h / 2))).set("stroke-width", stroke);
  }

  /** Moves, turns and scales, in that order. */
  put(x: number, y: number, angle = 0, scaleX = 1, scaleY = scaleX): this {
    const turn = angle === 0 ? "" : ` rotate(${((angle * 180) / Math.PI).toFixed(2)})`;
    return this.set("transform", `translate(${x.toFixed(2)} ${y.toFixed(2)})${turn} scale(${scaleX.toFixed(4)} ${scaleY.toFixed(4)})`);
  }
}

export function blendPose(out: Pose, to: Pose, k: number): void {
  if (k <= 0) return;
  out.x = lerp(out.x, to.x, k);
  out.y = lerp(out.y, to.y, k);
  out.w = lerp(out.w, to.w, k);
  out.h = lerp(out.h, to.h, k);
  out.a = lerp(out.a, to.a, k);
}

export function blendRect(out: Rect, to: Rect, k: number): void {
  if (k <= 0) return;
  out.x = lerp(out.x, to.x, k);
  out.y = lerp(out.y, to.y, k);
  out.w = lerp(out.w, to.w, k);
  out.h = lerp(out.h, to.h, k);
}

export type Colour = readonly [number, number, number];

/** `#rrggbb` to numbers. The build shortens some colours to `#rgb`. */
export function readColour(hex: string): Colour {
  const digits = hex.trim().slice(1);
  const value = Number.parseInt(digits.length === 3 ? digits.replace(/./g, "$&$&") : digits, 16);
  return [(value >> 16) & 255, (value >> 8) & 255, value & 255];
}

export function mixColour(a: Colour, b: Colour, k: number): string {
  if (k <= 0 || k >= 1) {
    const [r, g, bl] = k <= 0 ? a : b;
    return `rgb(${r} ${g} ${bl})`;
  }
  return `rgb(${Math.round(lerp(a[0], b[0], k))} ${Math.round(lerp(a[1], b[1], k))} ${Math.round(lerp(a[2], b[2], k))})`;
}
