/** Top left corner and size, in px. */
export interface Rect {
  x: number;
  y: number;
  w: number;
  h: number;
}

/** A pill by its centre: size in px and turn in radians. */
export interface Pose {
  x: number;
  y: number;
  w: number;
  h: number;
  a: number;
}

export interface Point {
  x: number;
  y: number;
}
