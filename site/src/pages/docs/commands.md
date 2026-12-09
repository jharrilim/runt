---
layout: ../../layouts/Docs.astro
title: Commands
description: How headings in a Runtfile become commands and subcommands.
---

Every heading in a Runtfile, apart from the title, declares a command.

## The title

The first `#` heading is the title of the Runtfile. It can say anything and is never part of a command. A paragraph under it becomes the description shown at the top of `runt --help`.

A Runtfile can have only one `#` heading. A second one is an error. The title is optional, so a file may also start straight at `##`.

## Names

A command's name comes from its heading: lowercased, with spaces turned into hyphens.

| Heading          | Command           |
| ---------------- | ----------------- |
| `## Build`       | `runt build`      |
| `## List All`    | `runt list-all`   |
| `## Run *Tests*` | `runt run-tests`  |

Formatting inside a heading, such as emphasis, links or inline code, is ignored; only the words count.

## Nesting

A heading one level deeper than the one above it becomes a subcommand of it:

````md
# My Project

## Containers

Manage containers

### ls

List all containers

```bash
docker ps -a
```

### Stop All

Stop every running container

```bash
docker stop $(docker ps -q)
```
````

```sh
runt containers ls
runt containers stop-all
```

A heading attaches to the nearest heading above it that is one level up. Skipping a level, such as a `####` with no `###` above it, is an error.

## Groups

A command with no code block of its own is a group. Running it in a terminal lets you [pick one of its commands](../interactive/). Anywhere else, such as in a script, it prints the commands inside it instead of doing anything:

```sh
runt containers
```

<pre class="terminal"><code>Manage containers

<span class="c-header">Usage:</span> <span class="c-literal">runt containers</span> <span class="c-placeholder">&lt;COMMAND&gt;</span>

<span class="c-header">Commands:</span>
  <span class="c-literal">ls</span>        List all containers
  <span class="c-literal">stop-all</span>  Stop every running container
  <span class="c-literal">help</span>      Print this message or the help of the given subcommand(s)

<span class="c-header">Options:</span>
  <span class="c-literal">-h</span>, <span class="c-literal">--help</span>  Print help</code></pre>

Running `runt` with no command does the same for the whole file.

A command can also have both a code block and subcommands. Then `runt build` runs the code, and `runt build docs` runs the subcommand.
