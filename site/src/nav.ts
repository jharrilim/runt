const base = import.meta.env.BASE_URL.replace(/\/$/, '');

/** Prefixes a site-absolute path (`/docs/`) with the base the site is served from. */
export function url(path: string): string {
  return `${base}${path}`;
}

export const REPO = 'https://github.com/jharrilim/runt';

/** The docs pages, in reading order. */
export const DOCS = [
  { title: 'Quickstart', path: '/docs/' },
  { title: 'Commands', path: '/docs/commands/' },
  { title: 'Descriptions', path: '/docs/descriptions/' },
  { title: 'Code and interpreters', path: '/docs/interpreters/' },
  { title: 'Arguments', path: '/docs/arguments/' },
  { title: 'Dependencies', path: '/docs/dependencies/' },
  { title: 'Running runt', path: '/docs/running/' },
  { title: 'Interactive mode', path: '/docs/interactive/' },
  { title: 'MCP server', path: '/docs/mcp/' },
  { title: 'Agent skill', path: '/docs/skill/' },
];
