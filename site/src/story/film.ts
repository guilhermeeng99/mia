// The moving version: one pinned stage, one eased scroll value that drives the drawing and the
// captions. See docs/specs/landing-page.md.
import { Drawing } from "./drawing.ts";
import { buildGeometry } from "./geometry.ts";
import { captionEl, find, headerHeight, measureWords, newCanvas, type Place, readBox, readEnd, restoreEnd, sceneEl, sceneFor, sceneIds } from "./page.ts";
import { captionOpacity, clamp01, FILM_END, SCENES, type SceneId } from "./timeline.ts";
import type { Rect } from "./types.ts";

const FOLLOW_MS = 120;
const LIFE_MS = 400;
const AWAKE_MS = 2200;
const INTRO_MS = 900;
/** How far a caption travels as it comes and goes, in px. */
const DRIFT = 32;

/** Up (-1) when the drawing is under the caption, down (1) when it is above, so they never cross. */
function sideAway({ offsetTop, offsetHeight }: HTMLElement, drawing: Rect): number {
  if (drawing.y >= offsetTop + offsetHeight) return -1;
  return drawing.y + drawing.h <= offsetTop ? 1 : 0;
}

export class Film {
  private readonly track = find("#film");
  private readonly stage = find("#stage");
  private readonly svg = newCanvas(this.stage);
  private readonly drawing = new Drawing(this.svg);
  /** `away` is the side a caption comes from and leaves to: 0 when no drawing is above or below it.
   * `above` is how far up it may go before the header would cut it. */
  private readonly scenes = sceneIds.map((id) => ({ id, el: sceneEl(id), away: 0, above: DRIFT }));
  private height = 0;
  private s = 0;
  private time = 0;
  private life = 1;
  private energy = 0;
  private intro = 0;
  private last = 0;
  private activeAt = performance.now();
  private raf = 0;
  private visible = true;
  /** Screens scrolled into the film, and where its end sits once it scrolls away: a resize restores them. */
  private kept: { s: number; end: number | undefined } = { s: 0, end: undefined };
  private readonly off = new AbortController();
  private readonly observers: { disconnect(): void }[] = [];

  constructor() {
    this.track.style.setProperty("--film-end", String(FILM_END));
    this.measure();
    this.remember();
    this.s = this.kept.s;
    if (this.s > 0) this.intro = 1;
    this.listen();
    // Now, not on the first frame: a tab opened in the background gets no frames at all.
    this.render();
    this.wake();
  }

  private measure(): void {
    const metrics = measureWords();
    this.height = this.stage.clientHeight;
    const box = readBox(this.stage, this.svg, metrics);
    this.drawing.resize(buildGeometry(box), metrics);
    for (const scene of this.scenes) {
      const caption = captionEl(scene.id);
      scene.away = sideAway(caption, box.free[scene.id]);
      scene.above = Math.min(DRIFT, Math.max(0, caption.offsetTop - headerHeight() - 4));
    }
  }

  private goal(): number {
    return Math.min(FILM_END, Math.max(0, -this.track.getBoundingClientRect().top / Math.max(1, this.stage.clientHeight)));
  }

  /** Notes where the reader is, unless the window has just changed and nothing is measured yet. */
  private remember(): void {
    if (this.stage.clientHeight !== this.height) return;
    this.kept = { s: this.goal(), end: readEnd(this.stage.clientHeight) };
  }

  /** Measures again and keeps the reader where they were: a screen of scroll has a new length. */
  refresh(): void {
    // On paper the stage has another height for a moment, and nobody has moved.
    if (this.stage.clientHeight === 0 || matchMedia("print").matches) return;
    const { s, end } = this.kept;
    const moved = this.stage.clientHeight !== this.height;
    this.measure();
    if (moved && s > 0) {
      if (end !== undefined) restoreEnd(end);
      else this.scrollToScreen(s, "instant");
      this.s = this.goal();
    }
    this.remember();
    this.render();
    this.wake();
  }

  private listen(): void {
    const { signal } = this.off;
    const passive = { passive: true, signal };
    const onResize = new ResizeObserver(() => this.refresh());
    for (const el of [this.stage, this.svg]) onResize.observe(el);
    const onView = new IntersectionObserver(([entry]) => this.seen(entry?.isIntersecting ?? true));
    onView.observe(this.stage);
    this.observers.push(onResize, onView);
    const onScroll = () => {
      this.remember();
      this.wake();
    };
    window.addEventListener("scroll", onScroll, passive);
    document.addEventListener("visibilitychange", () => this.wake(), { signal });
    if (matchMedia("(hover: hover) and (pointer: fine)").matches) {
      this.stage.addEventListener("pointermove", (e) => this.stir(e), passive);
    }
    document.addEventListener("click", (e) => this.followLink(e), { signal });
    window.addEventListener("hashchange", () => this.followHash(), { signal });
    this.stage.addEventListener("focusin", (e) => this.showFocused(e), { signal });
  }

  /** Out of sight it goes straight to its end, so whoever comes back does not see it race there. */
  private seen(visible: boolean): void {
    this.visible = visible;
    if (!visible) {
      this.s = this.goal();
      this.render();
    }
    this.wake();
  }

  place(): Place {
    const begun = sceneIds.filter((id) => SCENES[id].window[0] <= this.kept.s);
    return { scene: begun[begun.length - 1] ?? "hero", end: this.kept.end };
  }

  stop(): void {
    this.off.abort();
    for (const observer of this.observers) observer.disconnect();
    cancelAnimationFrame(this.raf);
    this.svg.remove();
  }

  /** The capsule hears the pointer move. */
  private stir(e: PointerEvent): void {
    this.energy = Math.min(1, this.energy + Math.hypot(e.movementX, e.movementY) / 260);
    this.wake();
  }

  goTo(id: SceneId, behavior: ScrollBehavior = "instant"): void {
    this.scrollToScreen(SCENES[id].rest, behavior);
    // A jump lands on the finished scene instead of racing through the ones in between.
    if (behavior === "instant") this.s = this.goal();
  }

  private scrollToScreen(s: number, behavior: ScrollBehavior): void {
    const top = window.scrollY + this.track.getBoundingClientRect().top;
    window.scrollTo({ top: top + s * this.stage.clientHeight, behavior });
  }

  private followLink(e: MouseEvent): void {
    if (e.defaultPrevented || e.button !== 0 || e.metaKey || e.ctrlKey || e.shiftKey || e.altKey) return;
    const link = (e.target as Element).closest?.("a[href^='#']");
    const hash = link?.getAttribute("href") ?? "";
    const id = sceneFor(hash);
    if (!id) return;
    e.preventDefault();
    if (location.hash !== hash) history.pushState(null, "", hash);
    this.goTo(id, "smooth");
    find(`[data-scene="${id}"] :is(h1, h2)`).focus({ preventScroll: true });
  }

  private followHash(): void {
    const id = sceneFor(location.hash);
    if (id) this.goTo(id, "instant");
  }

  private showFocused(e: FocusEvent): void {
    const target = e.target as HTMLElement;
    const id = target.closest<HTMLElement>("[data-scene]")?.dataset["scene"] as SceneId | undefined;
    if (!id || !target.matches("a:focus-visible")) return;
    if (captionOpacity(id, this.goal()) < 0.9) this.goTo(id, "instant");
  }

  private wake(): void {
    this.activeAt = performance.now();
    if (this.raf || !this.visible || document.hidden) return;
    this.last = performance.now();
    this.raf = requestAnimationFrame((now) => this.frame(now));
  }

  private frame(now: number): void {
    const dt = Math.min(50, Math.max(0, now - this.last));
    this.last = now;
    const goal = this.goal();
    this.s += (goal - this.s) * (1 - Math.exp(-dt / FOLLOW_MS));
    if (Math.abs(goal - this.s) < 0.0005) this.s = goal;
    const awake = now - this.activeAt < AWAKE_MS ? 1 : 0;
    this.life += (awake - this.life) * (1 - Math.exp(-dt / LIFE_MS));
    this.intro = clamp01(this.intro + dt / INTRO_MS);
    this.energy *= Math.exp(-dt / 500);
    this.time += dt / 1000;
    this.render();
    const settled = this.s === goal && this.life < 0.005 && this.intro === 1;
    const rest = settled || !this.visible || document.hidden;
    this.raf = rest ? 0 : requestAnimationFrame((next) => this.frame(next));
  }

  private render(): void {
    const { s, time, life, energy, intro } = this;
    this.drawing.render({ s, time, life, energy, intro });
    for (const { id, el, away, above } of this.scenes) {
      const shown = captionOpacity(id, s);
      const side = away || (s > SCENES[id].window[2] ? -1 : 1);
      el.style.setProperty("--shown", shown.toFixed(3));
      el.style.setProperty("--shift", `${((1 - shown) * (side < 0 ? -above : DRIFT)).toFixed(1)}px`);
      el.classList.toggle("is-shown", shown > 0.5);
    }
  }
}
