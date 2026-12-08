---
layout: ../../layouts/Docs.astro
title: Quickstart
description: Install runt and write your first Runtfile in a few minutes.
---

runt reads a Markdown file called `Runtfile` and turns it into a command line. This page gets you from nothing to a working command.

## Install

On macOS or Linux, the quickest way is the install script:

```sh
curl -fsSL https://josephharrisonlim.com/runt/install.sh | sh
```

It downloads the build for your machine from runt's GitHub releases, checks it against the release's checksums, and puts `runt` in `~/.local/bin`. The Linux builds are fully static, so they run on any distribution. Set `RUNT_INSTALL_DIR` to install somewhere else, or `RUNT_VERSION` to pick a release.

With [Homebrew](https://brew.sh/), on macOS or Linux:

```sh
brew tap jharrilim/runt
brew install runt
```

On Windows, download the `windows` zip from the [latest release](https://github.com/jharrilim/runt/releases/latest) and put `runt.exe` somewhere on your `PATH`. Windows support is new and has some limits; see [Running runt](./running/#windows).

Or build it from source with [Cargo](https://doc.rust-lang.org/cargo/):

```sh
cargo install --git https://github.com/jharrilim/runt
```

## Write a Runtfile

Create a file named `Runtfile` (or `Runtfile.md`) at the root of your project:

````md
# My Project

## Hello World

Say hello to the world

```bash
echo "Hello, world!"
```
````

Three things are going on:

- The `#` heading is the title of the file. It can say anything.
- The `##` heading declares a command. Its name is lowercased and spaces become hyphens, so this one is `hello-world`.
- The code block is what the command runs.

## Run it

```sh
runt hello-world
```

```text
Hello, world!
```

This works from any directory inside your project: runt looks upward for the nearest Runtfile.

The paragraph under the heading became the command's help text. Run `runt --help` to see it:

<pre class="terminal"><code><span class="c-header">Usage:</span> <span class="c-literal">runt</span> <span class="c-placeholder">[OPTIONS]</span> <span class="c-placeholder">&lt;COMMAND&gt;</span>

<span class="c-header">Commands:</span>
  <span class="c-literal">hello-world</span>  Say hello to the world
  <span class="c-literal">help</span>         Print this message or the help of the given subcommand(s)

<span class="c-header">Options:</span>
      <span class="c-literal">--file</span> <span class="c-placeholder">&lt;PATH&gt;</span>          Use this Runtfile; must come first
      <span class="c-literal">--completions</span> <span class="c-placeholder">&lt;SHELL&gt;</span>  Print completions for bash, zsh or fish
  <span class="c-literal">-h</span>, <span class="c-literal">--help</span>                 Print help
  <span class="c-literal">-V</span>, <span class="c-literal">--version</span>              Print version</code></pre>

## Pass an argument

Anything after the command name is handed to the script. Change the code block to use the first argument:

````md
```bash
echo "Hello, $1!"
```
````

```sh
runt hello-world kitten
```

```text
Hello, kitten!
```

## Next

- [Commands](./commands/) covers nesting and naming.
- [Running runt](./running/) covers shell completions and using a different Runtfile.
- [Code and interpreters](./interpreters/) covers Python, JavaScript and choosing your own runner.
