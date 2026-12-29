// Picks the version of the story that suits the visitor, and changes it if the window stops
// suiting it: the pinned film, or one still screen per scene. See docs/specs/landing-page.md.
import { Film } from "./film.ts";
import { restoreEnd, sceneEl, sceneFor, sceneIds, storyFits } from "./page.ts";
import { Stills } from "./stills.ts";
import { SCENES } from "./timeline.ts";

/** 100svh in px. `innerHeight` would change every time a phone hides its address bar. */
function screenHeight(): number {
  const probe = document.createElement("div");
  probe.style.cssText = "position:fixed;visibility:hidden;height:100svh";
  document.body.append(probe);
  const height = probe.offsetHeight;
  probe.remove();
  return height;
}

/** On a reload or a step back the browser already restores the reader's own position. */
function isFirstVisit(): boolean {
  const [entry] = performance.getEntriesByType("navigation") as PerformanceNavigationTiming[];
  return entry?.type === "navigate";
}

class Story {
  private readonly root = document.documentElement;
  private readonly mayMove = this.root.classList.contains("motion");
  private running: Film | Stills | undefined;
  private size = "";

  start(): void {
    this.resized();
    // Once, and here: a version that starts later, after a rotation, keeps the reader's place instead.
    const asked = isFirstVisit() ? sceneFor(location.hash) : undefined;
    if (asked) requestAnimationFrame(() => this.running?.goTo(asked));
    window.addEventListener("resize", () => this.resized());
    // Late fonts change every measure, including whether the captions fit.
    document.fonts.ready.then(() => {
      if (this.running instanceof Film !== this.fits()) this.choose();
      this.running?.refresh();
    });
  }

  private fits(): boolean {
    return this.mayMove && storyFits(screenHeight());
  }

  private choose(): void {
    const pinned = this.fits();
    const same = this.running && pinned === this.running instanceof Film;
    // The film keeps its own place when only its size changes.
    if (same && pinned) return;
    const place = this.running?.place();
    if (!same) {
      this.running?.stop();
      this.root.classList.toggle("motion", pinned);
      this.running = pinned ? new Film() : new Stills();
    }
    if (!this.running || !place) return;
    if (place.end !== undefined) restoreEnd(place.end);
    else if (place.scene !== "hero") this.running.goTo(place.scene);
  }

  private resized(): void {
    // Phones also report a resize each time the address bar hides. Nothing moves then.
    const now = `${this.root.clientWidth}x${screenHeight()}`;
    if (now === this.size) return;
    this.size = now;
    this.choose();
  }
}

export function startStory(): void {
  for (const id of sceneIds) sceneEl(id).dataset["rest"] = String(SCENES[id].rest);
  new Story().start();
}
