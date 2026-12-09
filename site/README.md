# runt site

The website for runt, built with [Astro](https://astro.build/).

```sh
npm install
npm run dev      # local preview at http://localhost:4321/runt/
npm run build    # static site in dist/
```

Pushing a change under `site/` to `main` deploys it to GitHub Pages, through
`.github/workflows/site.yml`.

- `src/pages/index.astro` is the homepage.
- `src/pages/docs/*.md` are the docs pages. Add a new one to `src/nav.ts` to put it in the sidebar.
- `public/logo.svg` is the logo; `src/components/Kitten.astro` is the same kitten without its terminal.
- `scripts/ansi-to-html.py` turns runt's coloured output into the `<pre class="terminal">` blocks the docs use for help output. Run runt with `CLICOLOR_FORCE=1` and pipe it in.
- `public/install.sh` and `public/install.ps1` are the install scripts, served at `/runt/install.sh` and `/runt/install.ps1`. `.github/workflows/install.yml` runs both on real machines.
- `public/og.png` is the image shown when a link to the site is shared. Its source is `og/og.html`.

To regenerate the preview image after changing `og/og.html`, render it at 1200x630 with headless Chrome:

```sh
"/Applications/Google Chrome.app/Contents/MacOS/Google Chrome" --headless=new --hide-scrollbars \
  --force-device-scale-factor=1 --window-size=1200,630 \
  --screenshot="$PWD/public/og.png" "file://$PWD/og/og.html"
```
