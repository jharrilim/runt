---
layout: ../../layouts/Docs.astro
title: Quickstart
description: Install runt and write your first Runtfile in a few minutes.
---

runt reads a Markdown file called `Runtfile` and turns it into a command line. This page gets you from nothing to a working command.

## Install

### macOS and Linux

Run the install script:

```sh
curl -fsSL https://josephharrisonlim.com/runt/install.sh | sh
```

It downloads the build for your machine from runt's GitHub releases, checks it against the release's checksums, and puts `runt` in `~/.local/bin`. The Linux builds are fully static, so they run on any distribution.

Or use [Homebrew](https://brew.sh/):

```sh
brew tap jharrilim/runt
brew install runt
```

### Windows

Open PowerShell and run the install script:

```powershell
irm https://josephharrisonlim.com/runt/install.ps1 | iex
```

It downloads the Windows build, checks it against the release's checksums, puts `runt.exe` in `%LOCALAPPDATA%\Programs\runt`, and adds that folder to your `PATH`. Open a new terminal afterwards and `runt --version` should work.

To install by hand instead, download the `windows` zip from the [latest release](https://github.com/jharrilim/runt/releases/latest), unzip it, and put `runt.exe` in a folder that is on your `PATH`.

Commands written in `bash` need a bash to run them, which [Git for Windows](https://gitforwindows.org/) provides. Windows support is new and has a few other limits; see [Running runt](./running/#windows). If you use WSL, follow the Linux instructions inside it.

### From source

Anywhere with [Rust](https://www.rust-lang.org/tools/install):

```sh
cargo install --git https://github.com/jharrilim/runt
```

### Options for the install scripts

Both scripts read the same environment variables:

| Variable              | What it does                                            |
| --------------------- | ------------------------------------------------------- |
| `RUNT_VERSION`        | Installs a specific release, such as `v0.7.0`.          |
| `RUNT_INSTALL_DIR`    | Installs to a different folder.                         |
| `RUNT_NO_MODIFY_PATH` | Windows only: set to `1` to leave your `PATH` alone.    |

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
      <span class="c-literal">--mcp</span>                  Serve the commands to agents over MCP
  <span class="c-literal">-i</span>, <span class="c-literal">--interactive</span>          Pick a command and answer its arguments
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
