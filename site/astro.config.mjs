import { defineConfig } from 'astro/config';

// Served from GitHub Pages at https://josephharrisonlim.com/runt/
export default defineConfig({
  site: 'https://josephharrisonlim.com',
  base: '/runt',
  trailingSlash: 'always',
  markdown: {
    shikiConfig: {
      // Code always sits on the dark "terminal" surface, in both colour schemes.
      theme: 'tokyo-night',
    },
  },
});
