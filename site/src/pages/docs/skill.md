---
layout: ../../layouts/Docs.astro
title: Agent skill
description: Teach your coding agent how to run and write Runtfiles.
---

runt ships with a skill for coding agents such as Claude Code. A skill is a short set of instructions an agent loads when a task calls for it. This one teaches the agent how to use the commands in your Runtfile and how to write new ones correctly.

## Install

The skill lives in the runt repository and is installed with the [skills](https://skills.sh) CLI:

```sh
npx skills add jharrilim/runt
```

The CLI walks you through where to install it. To see what would be installed without installing anything:

```sh
npx skills add jharrilim/runt --list
```

The skill only gives your agent instructions. It does not install runt itself, so [install that](../) as well.

## What your agent learns

- **To look before it runs.** It lists the available commands with `runt --help` and prefers them over working out the underlying shell commands again.
- **How runt behaves.** Exit codes pass through, a command without code is a group that prints help, and scripts run in the directory the Runtfile is in.
- **The rules for writing a Runtfile.** One title, how headings nest, what counts as a description, how a command's code blocks run, and how to declare arguments and dependencies.
- **Languages and interpreters.** The built-in languages, and both ways of choosing a different interpreter.
- **What runt's errors mean**, and how to fix each one.

It is also told not to install runt on its own. If runt is missing, it gives you the install command instead.

## Things to ask for

Once the skill is installed, requests like these work without further explanation:

- "What commands does this project have?"
- "Add a runt command that runs the linter and passes any extra flags through."
- "Move the scripts in our README into a Runtfile."
- "Make the Python commands in the Runtfile run with uv."
- "Why does `runt deploy` print help instead of running?"

## Your commands as tools

The skill teaches an agent about runt. To also give it your Runtfile's commands as tools it can call, with their arguments described and checked, add the [MCP server](../mcp/).

## Read it yourself

The skill is a single Markdown file: [skills/runt/SKILL.md](https://github.com/jharrilim/runt/blob/main/skills/runt/SKILL.md). It is short, and worth a skim if you want to know exactly what your agent has been told.
