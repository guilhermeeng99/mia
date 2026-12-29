// The still version: every scene is a screen of its own, drawn once at its best moment.
// For reduced motion, and for windows too small to pin the story without cutting its text.
import { Drawing } from "./drawing.ts";
import { buildGeometry } from "./geometry.ts";
import { stillAt } from "./moment.ts";
import { measureWords, newCanvas, type Place, readBox, readEnd, sceneEl, sceneIds } from "./page.ts";
import { SCENES, type SceneId } from "./timeline.ts";

interface Still {
  id: SceneId;
  el: HTMLElement;
  svg: SVGSVGElement;
  drawing: Drawing;
}

export class Stills {
  private readonly stills: Still[];
  private readonly observer: ResizeObserver;
  private readonly off = new AbortController();
  /** Noted while scrolling: once the window has changed, the scroll position means another scene. */
  private kept: Place = { scene: "hero", end: undefined };

  constructor() {
    this.stills = sceneIds.map((id) => {
      const el = sceneEl(id);
      const svg = newCanvas(el);
      return { id, el, svg, drawing: new Drawing(svg) };
    });
    this.refresh();
    this.observer = new ResizeObserver(() => this.refresh());
    for (const { el } of this.stills) this.observer.observe(el);
    window.addEventListener("scroll", () => this.remember(), { passive: true, signal: this.off.signal });
    this.remember();
  }

  place(): Place {
    return this.kept;
  }

  /** Notes the scene that fills most of the screen. */
  private remember(): void {
    const middle = window.innerHeight / 2;
    const still = this.stills.find(({ el }) => el.getBoundingClientRect().bottom > middle);
    this.kept = { scene: still?.id ?? "download", end: readEnd(middle) };
  }

  goTo(id: SceneId): void {
    sceneEl(id).scrollIntoView({ behavior: "instant" });
  }

  refresh(): void {
    const metrics = measureWords();
    for (const { id, el, svg, drawing } of this.stills) {
      drawing.resize(buildGeometry(readBox(el, svg, metrics, true)), metrics);
      drawing.render(stillAt(SCENES[id].rest));
    }
  }

  stop(): void {
    this.off.abort();
    this.observer.disconnect();
    for (const { svg } of this.stills) svg.remove();
  }
}
