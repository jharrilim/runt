---
layout: ../../layouts/Docs.astro
title: Arguments
description: How arguments on the command line reach your script.
---

Everything you type after a command's name is passed to its script, in order.

## Reading them

Arguments arrive the way each language normally receives them:

| Language   | First argument    | All arguments           |
| ---------- | ----------------- | ----------------------- |
| Bash       | `$1`              | `"$@"`                  |
| Python     | `sys.argv[1]`     | `sys.argv[1:]`          |
| JavaScript | `process.argv[2]` | `process.argv.slice(2)` |
| Ruby       | `ARGV[0]`         | `ARGV`                  |

````md
## Greet

Greet each person named

```bash
for name in "$@"; do
  echo "Hello, $name!"
done
```
````

```sh
runt greet Ada Grace
```

```text
Hello, Ada!
Hello, Grace!
```

## Flags

Arguments that look like flags are passed through as well, which makes it easy to wrap another tool:

````md
## Test

Run the test suite

```bash
cargo test "$@"
```
````

```sh
runt test --release -- --nocapture
```

The one exception is `--help` (and `-h`) directly after the command name, which shows runt's help for that command. To send it to your script instead, put `--` first:

```sh
runt test -- --help
```

## Commands with subcommands

When a command has both code and subcommands, the first word after it is checked against the subcommands first. Anything that doesn't match is an argument.

## Declaring arguments

There is no syntax yet for declaring named arguments or options in the Runtfile, so they don't appear individually in `--help`. Mention what a command expects in its description for now.
