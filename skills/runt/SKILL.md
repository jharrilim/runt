---
name: runt
description: Run and write project commands with runt, a command runner that turns a Markdown Runtfile into a CLI. Use when a project has a Runtfile or Runtfile.md, when the user mentions runt, or when they want to add, change, document or debug project tasks kept in a Runtfile.
---

# runt

runt reads a Markdown file named `Runtfile` (or `Runtfile.md`) and turns it into a command line. It looks in the current directory, then in each directory above it. Headings are commands, paragraphs are their help text, and fenced code blocks are what they run.

## Using an existing Runtfile

1. Run from anywhere inside the project: runt uses the nearest Runtfile at or above the current directory. To use a specific one, put `--file <path>` first: `runt --file path/to/Runtfile <command>`.
2. List what is available with `runt --help`. For a group or a single command, use `runt <command> --help`.
3. Run a command with `runt <command> [subcommand] [args...]`.

Prefer the project's runt commands over re-deriving the underlying shell commands: the Runtfile is the project's own record of how its tasks are meant to be run.

Things to expect:

- The command's stdin, stdout, stderr and exit code are passed straight through. A failing script makes `runt` fail with the same exit code. runt's own statuses follow shell conventions: 1 for a missing or unreadable Runtfile, 2 for a usage error, 127 when a block's interpreter isn't installed, and 128 plus the signal number when a signal ended the script.
- A command with no code block is a group. Running it prints its subcommands and exits with status 2.
- Scripts run in the directory the Runtfile is in, wherever `runt` was called from. `$RUNTFILE_INVOCATION_DIR` holds the directory it was called from, and `$RUNTFILE` the Runtfile's path.

If `runt` is not installed, tell the user rather than installing it unasked. The install commands are:

```sh
curl -fsSL https://josephharrisonlim.com/runt/install.sh | sh   # macOS or Linux
irm https://josephharrisonlim.com/runt/install.ps1 | iex         # Windows, in PowerShell
brew tap jharrilim/runt && brew install runt                    # Homebrew
cargo install --git https://github.com/jharrilim/runt           # anywhere with Rust
```

## Writing a Runtfile

````md
# My Project

Everyday tasks for my project.

## Test

Run the test suite

```bash
cargo test "$@"
```

## Db

Work with the local database

### Seed

Fill the database with sample rows

```python
import sys

print(f"Seeded {sys.argv[1]} rows")
```
````

This gives `runt test`, `runt db seed 50`, and help for all of them.

### Rules

- **Reserved names.** `--file` and `--completions` are runt's own options at the top level, so the Runtfile's own command (code directly under the title) can't declare arguments with those names. Commands can.
- **Title.** The first `#` heading is the file's title and is never a command. Only one `#` heading is allowed. A paragraph under it is the description at the top of `runt --help`.
- **Commands.** Every other heading declares a command. Its name is the heading text lowercased with spaces turned into hyphens, so `## List All` is `runt list-all`.
- **Nesting.** A heading one level deeper than the one above it is a subcommand of it. Do not skip a level (`####` directly under `##` is an error).
- **Descriptions.** Paragraphs under a heading are its help. The first paragraph is the one-line summary shown in command lists; `--help` on the command shows them all. Formatting is flattened to plain text. Tables and block quotes are ignored, and so are lists apart from argument declarations, dependencies and `Agents:` items, so keep anything that must appear in help in a paragraph.
- **Code.** One or more fenced code blocks per command. Several blocks run in order, each can be in a different language, and a failing block stops the rest.
- **Arguments.** With nothing declared, everything after the command name goes to the script: `"$@"` and `$1` in Bash, `sys.argv[1:]` in Python, `process.argv.slice(2)` in JavaScript, `ARGV` in Ruby. Flags are passed through too, except `--help` or `-h` straight after the command name; use `runt <command> -- --help` to send those to the script.

### Declaring arguments

Declare arguments when a command takes named or validated input. A list item that starts with inline code followed by a colon declares one; the rest of the item is its help text.

````md
## Deploy

Ship the current branch.

- `env`: where to deploy to
- `[count: int = 1]`: how many copies
- `--tag <tag = latest>`: image tag to deploy
- `--region <us|eu>`: which region
- `-n, --dry-run`: print what would happen

```bash
echo "Deploying $runt_tag to $runt_env"
```
````

- **Reading values.** Each argument is an environment variable named `runt_` plus its name, lowercased with hyphens as underscores: `$runt_env`, `$runt_tag`, `$runt_dry_run`. A flag is `true` when passed and unset otherwise; an optional value with no default is unset when not given. Positionals are also passed in order (`$1`, `"$@"`).
- **Positionals.** `env` is required, `[region]` is optional, `files...` takes one or more and must be last. Required ones come before optional ones.
- **Options.** `--flag`, `-f, --flag`, or `--name <placeholder>` for one that takes a value. The placeholder is only shown in help; the variable is named after the option.
- **Constraints and defaults.** Inside `<...>` or `[...]`, write `name: constraint = default`. Constraints are `int`, `number`, or choices such as `staging|prod`. For an option, choices need no placeholder: `--env <staging|prod>`. A default makes the value optional.
- **Lists of values.** Read a `files...` argument from the script's arguments (`"$@"`); the variable holds the same values one per line.
- **Strictness.** A command that declares arguments rejects anything it doesn't recognise. Extra arguments go after `--`. A command with declared arguments must have a code block.
- **Notes.** List items that don't start with inline code and a colon are ignored, so ordinary notes are safe. Avoid writing a note as `` `something`: text ``, which would be read as a declaration.

### Dependencies

To make a command run others first, add a list item starting with `Depends on:` and link to their headings. Arguments for a dependency go in inline code right after its link:

```markdown
- Depends on: [Build](#build) `--release`, [Test](#test) `{env} --tag={tag}`
```

- **Links.** A link is `(#anchor)`, the anchor GitHub gives the heading: lowercased, punctuation removed, spaces as hyphens. Subcommands use their own heading only (`### Up` is `#up`), and a repeated heading gets `-1`, `-2`. Links outside a `Depends on:` item are ordinary links. Dependencies must be in the same Runtfile.
- **Arguments.** Split like a shell command line (quotes, backslashes) but never run through a shell. Braces refer to the command's own declared arguments: `{env}` is the value, `{files...}` every value of a variadic, `{--tag}` and `{--flag}` forward an option or flag as given. An argument that refers to an unset value is left out. `{{` is a literal brace, and braces in single quotes are literal.
- **Running.** In listed order, each dependency's own dependencies first. Each command with the same arguments runs once. Everything is checked before anything runs, and the first failure stops the rest with its exit status. Nothing is skipped as up to date.
- **Rules.** Only commands with code can be dependencies or have them. A loop is an error.

### Interactive mode

In a terminal, bare `runt` shows a list of commands to pick from, and a command missing required arguments asks for them. runt only does this when stdin, stdout and stderr are all terminals, so commands you run through a shell never wait on a question: they print help or a usage error, as described below. Always give a command's arguments in full.

### Agents and MCP

`runt --mcp` serves the Runtfile's commands as MCP tools. If tools from a `runt` MCP server are available, use them to run the project's commands rather than the shell: they take typed inputs and return the output and exit status.

To keep a command from agents, add `- Agents: hidden` under its heading. A hidden command (or every command in a hidden group) isn't offered as a tool, but still works on the command line and as a dependency. `Agents: hidden` is the only setting.

### Languages and interpreters

The first word after the opening fence is the language, and it decides what runs the block.

| Language             | Runs with |
| -------------------- | --------- |
| `bash`, or no tag    | `bash`    |
| `sh`, `zsh`, `fish`  | itself    |
| `python`, `py`       | `python3` |
| `javascript`, `js`   | `node`    |
| `ruby`, `rb`         | `ruby`    |
| `perl`, `php`, `lua` | itself    |
| `powershell`, `ps1`  | Windows PowerShell (`pwsh` off Windows) |
| `pwsh`               | PowerShell 7 |
| `cmd`, `bat`         | a batch file, Windows only |

runt saves the block to a temporary file and runs `<interpreter> <file> [args...]`.

On Windows, `bash` blocks only work if a bash is installed (Git for Windows). For commands that must run on a plain Windows machine, use `powershell` or `cmd` blocks; arguments are `$args[0]` and `$env:runt_name` in PowerShell, and `%1` and `%runt_name%` in cmd. A `cmd` block gets `@echo off` added for it.

To use a different interpreter for one block, write the command after the language:

````md
```python uv run python
import pandas
```
````

To set it for the whole file, or to add a language that is not in the table, put front matter at the very top of the Runtfile:

```yaml
---
interpreters:
  python: uv run python
  typescript: npx tsx
---
```

A value is a string split on spaces, or a list when an argument contains a space. The command on a block wins over the front matter, which wins over the table.

Because anything after the language is read as a command, do not put other attributes on the fence line (for example `title="..."`).

## When something goes wrong

- **"A Runtfile wasn't detected"** (exit status 1 when a command was asked for): there is no Runtfile in the current directory or any above it. Change directory, or pass one with `--file`.
- **"No interpreter is known for `<language>`"**: add the language to the front matter, or name an interpreter on that block.
- **"Couldn't run `<program>`"**: the interpreter is not installed or not on `PATH`.
- **"only have one `#` title"** or **"skips a level"**: fix the heading levels as described under Rules.
- **"Can't read the argument"**: a list item under that command looks like a declaration but isn't valid; the message says why.
- **"depends on … which can't run with those arguments"**: a dependency's arguments don't fit what that command declares. Check the inline code after its link.
- **"doesn't match any command's heading"**: a dependency link's anchor is wrong, often after renaming a heading.
- **"unexpected argument"**: the command declares its arguments and this isn't one of them. Check `runt <command> --help`, or pass it after `--`.
- **A command prints help and exits 2 instead of running**: it has no code block under its heading, or the code block is under a different heading than intended.

After editing a Runtfile, run `runt --help` to confirm it still parses and the commands appear where expected.
