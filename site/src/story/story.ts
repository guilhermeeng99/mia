// Picks the version of the story that suits the visitor, and changes it if the window stops
// suiting it: the pinned film, or one still screen per scene. See docs/specs/landing-page.md.
import { Film } from "./film.ts";
import { restoreEnd, sceneEl, sceneIds, storyFits } from "./page.ts";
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

export function startStory(): void {
  const root = document.documentElement;
  const mayMove = root.classList.contains("motion");
  for (const id of sceneIds) sceneEl(id).dataset["rest"] = String(SCENES[id].rest);
  let running: Film | Stills | undefined;
  let size = "";

  const choose = () => {
    const pinned = mayMove && storyFits(screenHeight());
    const same = running && pinned === running instanceof Film;
    // The film keeps its own place when only its size changes.
    if (same && pinned) return;
    const place = running?.place();
    if (!same) {
      running?.stop();
      root.classList.toggle("motion", pinned);
      running = pinned ? new Film() : new Stills();
    }
    if (!running || !place) return;
    if (place.end !== undefined) restoreEnd(place.end);
    else if (place.scene !== "hero") running.goTo(place.scene);
  };

  const onResize = () => {
    // Phones also report a resize each time the address bar hides. Nothing moves then.
    const now = `${root.clientWidth}x${screenHeight()}`;
    if (now === size) return;
    size = now;
    choose();
  };

  onResize();
  window.addEventListener("resize", onResize);
  // Late fonts change every measure, including whether the captions fit.
  document.fonts.ready.then(() => {
    if (running instanceof Film !== (mayMove && storyFits(screenHeight()))) choose();
    running?.refresh();
  });
}
