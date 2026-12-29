# MIA: landing site

The public page of MIA, published at <https://guilhermeeng99.github.io/mia/>: one scroll-driven
story, then the practical facts and the downloads (GitHub Releases).
Stack: **Vite + Tailwind v4 + TypeScript** (no framework). One page, no backend.

What it says and how it must behave is in
[`docs/specs/landing-page.md`](../docs/specs/landing-page.md). Read it before changing anything.

Standalone (not in the app's package manager workspace):

```bash
pnpm install   # run inside site/
pnpm dev       # local preview
pnpm check     # types
pnpm test      # story clock, layout, physics, words, nothing over a word, room beside captions
pnpm build     # static output in dist/
pnpm logo      # redraw public/logo.svg and public/favicon.svg from src/story/logo.ts
```

`pnpm test` and `pnpm logo` run TypeScript directly, so they need Node 22.18 or newer.

[`public/old/`](public/old/) is the page as it was before the story (built from `4979827`), kept to look
back at: <https://guilhermeeng99.github.io/mia/old/>. It is finished output with its own CSS and pictures,
so nothing here changes it. No link leads to it and search engines are asked to leave it out.

Deploys to **GitHub Pages** automatically via
[`deploy-site.yml`](../.github/workflows/deploy-site.yml) on every push to `main`. The download
buttons in [`index.html`](index.html) point at the latest GitHub release, so a new version needs
no change here.

## Where things are

| Path | What it holds |
|---|---|
| [`index.html`](index.html) | Every word of the page |
| [`src/styles.css`](src/styles.css) | Tokens, header, the section after the story, footer |
| [`src/story.css`](src/story.css) | The three layouts of the story and the look of the drawing |
| [`src/print.css`](src/print.css) | The page on paper |
| [`src/story/timeline.ts`](src/story/timeline.ts) | When each thing happens: start here to change the pace |
| [`src/story/words.ts`](src/story/words.ts) | The sentence, as heard and as typed |
| [`src/story/geometry.ts`](src/story/geometry.ts) | Where everything stands in a window of any size |
| [`src/story/apps.ts`](src/story/apps.ts) | The mail, chat and notes windows and what is written in them |
| [`src/story/typing.ts`](src/story/typing.ts) | When each word reaches the cursor, and when each of its letters is out |
| [`src/story/pills.ts`](src/story/pills.ts), [`lettering.ts`](src/story/lettering.ts) | The words: bars, pills, plain text and pills again |
| [`src/story/physics.ts`](src/story/physics.ts) | The falls and the bounces |
| [`src/assets/`](src/assets/) | Screenshots of the real app (history and dictionary) with example content |

> The app itself uses Bun; this standalone site mirrors the sibling **Toolzy** site and uses
> pnpm so the deploy workflow stays identical.
