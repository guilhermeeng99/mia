# Landing Page

The public page in [`site/`](../../site/), published at <https://guilhermeeng99.github.io/mia/>. It shows what MIA does as one scroll-driven drawing, then gives the practical facts. It has no backend, no tracking and no request to a third party.

The scroll mechanics (one pinned stage, one eased scroll value) come from the sibling [Parrot](https://github.com/guilhermeeng99/parrot) site, which started from the "Ambrel" design of the MIT-licensed [MotionSites Claude skill](https://github.com/Motionsites-AI/claude-skill). The drawing, palette, words and physics are MIA's own.

Related specs: [design-system.md](./design-system.md) (tokens), [text-cleanup.md](./text-cleanup.md) (what happens to the sentence), [hotkeys.md](./hotkeys.md), [text-injection.md](./text-injection.md).

---

## The story

The material is the outlined pill, born from the microphone capsule that stands for the "I" in the logo. The parts of the logo play every other role, so nothing appears from nowhere.

| Scene | What the drawing does | What the page says |
|---|---|---|
| `hero` | The logo, drawn big. The capsule moves like a level meter | Your voice, your machine. |
| `hold` | The M and the A turn into two keys, and the scroll presses them | Hold the key. |
| `speak` | The capsule releases a row of bars, a sound wave, each from behind the capsule where it stands. The wave sinks, and one bar after the other rises to its row and opens into a pill with the word that was heard | Talk the way you talk. |
| `clean` | The keys are let go. The "um", the "uh" and the second "the" come loose and fall off the screen, "question mark" is squeezed down to "?", the first word gets its capital and the gaps close | Let go. It tidies up. |
| `type` | The capsule opens into a mail window with an empty box and a blinking cursor, and the pills wait in line under it. One at a time they come up to the cursor, which goes through them letter by letter and leaves plain text. Then the same window becomes a chat and a page of notes around the sentence | It types where your cursor is. |
| `local` | The words get their pills back, and the page of notes becomes the screen of a laptop with them in it. They fly at its walls, bounce and settle inside | Nothing gets out. |
| `download` | The screen shrinks back into the capsule and carries the pills along, never touching one, and the logo is whole again beside the downloads | Download MIA. |

After the story, a normal section shows two screenshots of the real app (the history and the dictionary) and six short facts: keys, languages, speech model, graphics card, internet and price. The three words that fell are found again at the very bottom of the page, lying on the footer.

## Business Rules

1. **Native scroll.** Nothing intercepts the wheel, trackpad or touch. The drawing follows the scroll position, so scrolling back plays it in reverse, the falls included.
2. **The physics is baked.** The falls and the bounces are simulated once per window size with a fixed step ([`physics.ts`](../../site/src/story/physics.ts)) and played back by the scroll. The same position always draws the same picture.
3. **The sentence is real output.** What goes in and what comes out are exactly what `clean()` in [`cleanup.rs`](../../app/src-tauri/src/cleanup.rs) does with the language set to English and its other options at their defaults: `um can we move the the meeting uh to three question mark` gives `Can we move the meeting to three?`. The *second* "the" is the one that falls, as in the code. Run the function again before changing a word. The same happens with the default language setting, Automatic, when the speech is in English or Portuguese ([speech-to-text.md](./speech-to-text.md), rule 5). In other languages the ums and the spoken punctuation stay, so the page names those two next to this scene and again in the languages fact.
4. **All text is real HTML**, present without JavaScript and readable by a screen reader. The drawing is decorative (`aria-hidden`), so the two sentences are also written out for readers who cannot see it.
5. **Three layouts, one markup.** `html.motion`: pinned stage. `html.js` without `motion` (reduced motion, or a window where a caption and its drawing do not fit): each scene is its own still screen, drawn once. No JavaScript: plain stacked text with a still logo.
6. **Failsafe.** If the story does not start within 4 s, or throws, the page falls back to the no-JavaScript layout.
7. **The drawing settles.** Ambient movement fades out about 4 s after the last scroll or pointer move, and drawing stops while the stage is off-screen or the tab is hidden.
8. **Blush Playground.** Flat fills and black outlines from the `@theme` tokens. No shadow, glow, blur or gradient.
9. **Facts only.** Every claim must be true in the code or the other specs. macOS is always called experimental, and the first-launch steps of both systems are on the page. For the Mac these include the microphone and Accessibility permissions: without the second one MIA cannot type.
10. **The keys match the visitor.** The defaults differ (Ctrl + Space on Windows, Option + Space on macOS), so the first key is labelled for the visitor's own system and the caption names both. The last scene puts the download for that system first, with the dark button. Without JavaScript the order is Windows, then Mac.
11. **Fonts are self-hosted**, so opening the page contacts no third party.
12. **Every word can be read.** While the caption of `speak` or `type` shows, no outline crosses a word, nothing covers one and no word sits on another. The sentence is typed as large as its window allows, and mail, chat and notes each stand still for at least 0.35 screens.
13. **One choice at a time.** The hero has one download button, which goes to the last scene, and a quiet link to the code. The system is chosen only in the last scene.

## Edge Cases

- `#download` points at a scene inside the pinned stage: a click, a first load or a history move with that hash scrolls to the scene's place in the story. The first load follows it once. Rotating the phone afterwards keeps the reader's place, whatever the address says.
- In the still layout every scene already leaves room for the header, so a link to one does not add it again.
- A caption that comes or goes under the header moves only as far as the free space there, so the header never cuts a heading.
- Text sizes are in `rem`, so they follow the size set in the browser. At 200% the header drops its text links on a phone, and a still scene grows to keep room for its drawing.
- On paper (or saved as PDF) the page is its text in order, with the two pictures, the first-launch steps and the address of the downloads. The drawing, the header links and the footer links stay out.
- Keyboard focus on a link of a scene that is not showing scrolls to that scene.
- Rotating a phone, zooming or resizing keeps the reader in the same scene, and swaps between the pinned and the still layout when the captions stop or start to fit.
- The drawing is placed in the space each caption leaves, measured from the page. A late font load measures again.
- Short, wide windows (a phone on its side, from 640 px wide) put every caption beside its drawing, and each caption there has a width that leaves the drawing almost half of the window. If a caption still does not fit, the page uses the still layout.
- The stage, the captions and the scroll are measured with the phone's address bar showing (`100svh`). The drawing goes on to the bottom of the screen without it (`100lvh`), and what leaves or comes in does so below that line, so nothing is cut when the bar hides.
- Windows contrast themes: every shape takes the theme's own background and text colours.

## Data

- `site/public/logo.svg` and `site/public/favicon.svg` are generated from the shapes in [`logo.ts`](../../site/src/story/logo.ts) by `pnpm logo`. The shapes were redrawn by hand over `site/public/logo.png`, which stays as the reference.
- The pictures in [`site/src/assets/`](../../site/src/assets/) are the real frontend of the app (v0.1.27) with example content in place of the Rust side. The first one is the Overview screen scrolled down to History. Take them again when those two screens change. Phones get a crop of the same screens, so the text stays readable.
- `site/public/og.png` (1200 x 630) is the picture shown when the page is shared.

## Verification

- `pnpm check`, `pnpm test` and `pnpm build` in `site/`. The tests cover the story's clock, the layout at seven window sizes, the physics (nothing leaves the laptop, not even while it shrinks, and the same position gives the same picture), what leaves a phone's screen, and that the sentence is the same in the drawing, the page and this spec. [`beside.test.ts`](../../site/tests/beside.test.ts) reads in the CSS that every caption beside its drawing leaves it room. [`clear.test.ts`](../../site/tests/clear.test.ts) draws `speak` and `type` every 0.01 screens at those sizes and checks rule 12.
- By eye, scrolling both ways: 1440x900, 1920x1080, 1024x768, 390x844 and 360x740, then a phone on its side (667x375 too), a phone with its address bar hidden, reduced motion, no JavaScript, a contrast theme, browser text at 200% and a print preview.
