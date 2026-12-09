---
layout: ../../layouts/Docs.astro
title: Code and interpreters
description: How runt decides what runs a code block, and how to change it.
---

The code for a command goes in a fenced code block under its heading. The first word after the opening fence is the language, and the language decides what runs the block.

## Built-in languages

| Language                 | Runs with                                  |
| ------------------------ | ------------------------------------------ |
| `bash`, or no tag        | `bash`                                     |
| `sh`, `zsh`, `fish`      | itself                                     |
| `python`, `py`           | `python3` (`python` on Windows)            |
| `javascript`, `js`       | `node`                                     |
| `ruby`, `rb`             | `ruby`                                     |
| `perl`, `php`, `lua`     | itself                                     |
| `powershell`, `ps1`      | Windows PowerShell (`pwsh` off Windows)    |
| `pwsh`                   | PowerShell 7                               |
| `cmd`, `bat`, `batch`    | a batch file, on Windows only              |

````md
## Count

Count the files here

```python
import os

print(len(os.listdir(".")))
```
````

## PowerShell and cmd

These are for commands that should run natively on Windows, with no extra tools installed.

````md
## Clean

Remove the build folder

```powershell
Remove-Item -Recurse -Force build -ErrorAction SilentlyContinue
Write-Output "Cleaned $($args[0])"
```
````

- **`powershell`** runs with the Windows PowerShell that every Windows machine has. On macOS and Linux, where that doesn't exist, it runs with `pwsh` instead, so the same block can work everywhere PowerShell 7 is installed.
- **`pwsh`** always means PowerShell 7.
- **`cmd`** blocks are saved as a batch file and run directly. runt puts `@echo off` at the top, so only what your script prints is shown. They only run on Windows.

Windows refuses to run PowerShell script files by default. runt passes `-ExecutionPolicy Bypass` for the one process it starts, which doesn't change any setting on the machine.

Arguments arrive as `$args[0]` and `$env:runt_name` in PowerShell, and as `%1` and `%runt_name%` in cmd.

## Several blocks

A command can have more than one code block. They run in the order they appear, and each can be in a different language. All of them get the same arguments.

````md
## Release

Build, then publish

```bash
cargo build --release
```

```python
import publish
publish.upload("target/release")
```
````

If a block fails, the ones after it don't run, and the command exits with that block's status. Prose between the blocks is part of the description as usual.

## How a block is run

runt saves the block to a temporary file and runs:

```text
<interpreter> <file> [args...]
```

The script's input, output and exit code are passed straight through, so a command behaves like running the script yourself: it can prompt for input, its errors are visible, and a failing script makes `runt` fail too.

The script runs in the directory the Runtfile is in; see [Running runt](../running/) for the details.

The temporary file is given the usual extension for its language (`.py`, `.js`, `.sh` and so on) and is removed afterwards.

## Choosing a different interpreter

### For one block

Write the command after the language. The language is still what GitHub and your editor use for highlighting.

````md
## Report

Build the weekly report

```python uv run python
import pandas
```
````

This runs `uv run python <file>`.

### For the whole file

Add front matter at the very top of the Runtfile with an `interpreters` mapping:

````md
---
interpreters:
  python: uv run python
  typescript: npx tsx
---

# My Project
````

Every `python` block now runs with `uv run python`. This is also how you teach runt a language it doesn't know, like `typescript` here.

A value can be a string, which is split on spaces, or a list when an argument needs to contain a space:

```yaml
interpreters:
  python: [uv, run, --with, "requests >=2", python]
```

Aliases are shared, so setting `python` also covers blocks tagged `py`, and the same goes for `javascript` and `js`, `ruby` and `rb`, and `typescript` and `ts`.

### Which one wins

1. The command written on the code block.
2. The front matter.
3. The built-in table.

## Unknown languages

A block in a language with no interpreter fails when you run that command, with a message showing how to add one. The rest of the Runtfile keeps working.

> Anything after the language on the fence line is treated as the command, so attributes some tools allow there, like `title="..."`, should be left off.
