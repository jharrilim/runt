---
layout: ../../layouts/Docs.astro
title: Descriptions
description: How paragraphs in a Runtfile become help text.
---

The paragraphs under a heading describe its command. runt uses them to build the help for you.

## Summary and full description

The first paragraph is the summary. It is shown next to the command in lists, and by `-h`.

`--help` on the command itself shows every paragraph.

````md
## Deploy

Ship the current branch to production.

Needs the VPN to be connected. Run `runt deploy check` first if you
are not sure the build is green.

```bash
./scripts/deploy.sh "$@"
```
````

In the list, only the summary appears:

```text
Commands:
  deploy  Ship the current branch to production.
```

And `runt deploy --help` shows the rest:

```text
Ship the current branch to production.

Needs the VPN to be connected. Run runt deploy check first if you are not sure the build is green.

Usage: runt deploy [ARGS]...

Arguments:
  [ARGS]...
          Arguments passed to the script

Options:
  -h, --help
          Print help (see a summary with '-h')
```

## Formatting

Help is plain text, so Markdown formatting is reduced to the words inside it: a link shows its text, and emphasis and inline code lose their markers. A paragraph wrapped over several lines is joined back into one.

Write descriptions so they read well both on GitHub and in a terminal.

## What is ignored

Only paragraphs and code blocks are read as the description and the script. Tables, images and block quotes under a heading are skipped, so you are free to use them for notes that belong in the document but not in the help.

Lists are skipped too, unless an item [declares an argument](../arguments/).
