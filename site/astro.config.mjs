import { defineConfig } from 'astro/config';
import sitemap from '@astrojs/sitemap';

// Served from GitHub Pages at https://josephharrisonlim.com/runt/
export default defineConfig({
  site: 'https://josephharrisonlim.com',
  base: '/runt',
  trailingSlash: 'always',
  // Writes sitemap-index.xml, which the domain's robots.txt (in jharrilim.github.io) lists.
  integrations: [sitemap()],
  markdown: {
    shikiConfig: {
      // Code always sits on the dark "terminal" surface, in both colour schemes.
      theme: 'tokyo-night',
    },
  },
});
