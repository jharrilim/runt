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
