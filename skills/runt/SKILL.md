---
name: runt
description: Run and write project commands with runt, a command runner that turns a Markdown Runtfile into a CLI. Use when a project has a Runtfile or Runtfile.md, when the user mentions runt, or when they want to add, change, document or debug project tasks kept in a Runtfile.
---

# runt

runt reads a Markdown file named `Runtfile` (or `Runtfile.md`) in the current directory and turns it into a command line. Headings are commands, paragraphs are their help text, and fenced code blocks are what they run.

## Using an existing Runtfile

1. Run from the directory that contains the Runtfile. runt does not search parent directories.
2. List what is available with `runt --help`. For a group or a single command, use `runt <command> --help`.
3. Run a command with `runt <command> [subcommand] [args...]`.

Prefer the project's runt commands over re-deriving the underlying shell commands: the Runtfile is the project's own record of how its tasks are meant to be run.

Things to expect:

- The command's stdin, stdout, stderr and exit code are passed straight through. A failing script makes `runt` fail with the same exit code.
- A command with no code block is a group. Running it prints its subcommands and exits with status 2.
- Scripts run in the directory `runt` was invoked from.

If `runt` is not installed, tell the user rather than installing it unasked. The install commands are:

```sh
brew tap jharrilim/runt && brew install runt        # macOS
cargo install --git https://github.com/jharrilim/runt   # anywhere with Rust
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

- **Title.** The first `#` heading is the file's title and is never a command. Only one `#` heading is allowed. A paragraph under it is the description at the top of `runt --help`.
- **Commands.** Every other heading declares a command. Its name is the heading text lowercased with spaces turned into hyphens, so `## List All` is `runt list-all`.
- **Nesting.** A heading one level deeper than the one above it is a subcommand of it. Do not skip a level (`####` directly under `##` is an error).
- **Descriptions.** Paragraphs under a heading are its help. The first paragraph is the one-line summary shown in command lists; `--help` on the command shows them all. Formatting is flattened to plain text. Lists, tables and block quotes are ignored, so keep anything that must appear in help in a paragraph.
- **Code.** One fenced code block per command. If a command has several, only the last one runs.
- **Arguments.** Everything after the command name goes to the script: `"$@"` and `$1` in Bash, `sys.argv[1:]` in Python, `process.argv.slice(2)` in JavaScript, `ARGV` in Ruby. Flags are passed through too, except `--help` or `-h` straight after the command name; use `runt <command> -- --help` to send those to the script.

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

runt saves the block to a temporary file and runs `<interpreter> <file> [args...]`.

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

- **"A Runtfile wasn't detected"**: you are not in the directory that holds the Runtfile.
- **"No interpreter is known for `<language>`"**: add the language to the front matter, or name an interpreter on that block.
- **"Couldn't run `<program>`"**: the interpreter is not installed or not on `PATH`.
- **"only have one `#` title"** or **"skips a level"**: fix the heading levels as described under Rules.
- **A command prints help and exits 2 instead of running**: it has no code block under its heading, or the code block is under a different heading than intended.

After editing a Runtfile, run `runt --help` to confirm it still parses and the commands appear where expected.
