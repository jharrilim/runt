---
layout: ../../layouts/Docs.astro
title: Arguments
description: How arguments on the command line reach your script, and how to declare them.
---

There are two ways for a command to take arguments. With nothing declared, everything after the command's name is passed straight to the script. Declare arguments in a list, and runt names them, checks them, and documents them in `--help`.

## Without declarations

Everything you type after the command's name is passed to its script, in order. Arguments arrive the way each language normally receives them:

| Language   | First argument    | All arguments           |
| ---------- | ----------------- | ----------------------- |
| Bash       | `$1`              | `"$@"`                  |
| Python     | `sys.argv[1]`     | `sys.argv[1:]`          |
| JavaScript | `process.argv[2]` | `process.argv.slice(2)` |
| Ruby       | `ARGV[0]`         | `ARGV`                  |
| PowerShell | `$args[0]`        | `$args`                 |
| cmd        | `%1`              | `%*`                    |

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

The one exception is `--help` (and `-h`) directly after the command name, which shows runt's help for that command. To send it to your script instead, put `--` first: `runt test -- --help`.

## Declaring arguments

Add a list under the command's heading. Each item that starts with inline code followed by a colon declares one argument; the rest of the item is its help text.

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

```sh
runt deploy prod --tag v2
```

```text
Deploying v2 to prod
```

And `runt deploy --help` now describes them:

<pre class="terminal"><code>Ship the current branch.

<span class="c-header">Usage:</span> <span class="c-literal">runt deploy</span> <span class="c-placeholder">[OPTIONS]</span> <span class="c-placeholder">&lt;env&gt;</span> <span class="c-placeholder">[count]</span> <span class="c-literal">[--</span> <span class="c-placeholder">[ARGS]...</span><span class="c-literal">]</span>

<span class="c-header">Arguments:</span>
  <span class="c-placeholder">&lt;env&gt;</span>      where to deploy to
  <span class="c-placeholder">[count]</span>    how many copies [default: 1]
  <span class="c-placeholder">[ARGS]...</span>  Extra arguments passed to the script as they are

<span class="c-header">Options:</span>
      <span class="c-literal">--tag</span> <span class="c-placeholder">&lt;tag&gt;</span>        image tag to deploy [default: latest]
      <span class="c-literal">--region</span> <span class="c-placeholder">&lt;region&gt;</span>  which region [possible values: us, eu]
  <span class="c-literal">-n</span>, <span class="c-literal">--dry-run</span>          print what would happen
  <span class="c-literal">-h</span>, <span class="c-literal">--help</span>             Print help</code></pre>

### Reading the values

Each declared argument is set as an environment variable named `runt_` plus its name, lowercased, with hyphens as underscores. That works the same way in every language.

| Declared     | Variable        | In Python                    |
| ------------ | --------------- | ---------------------------- |
| `env`        | `$runt_env`     | `os.environ["runt_env"]`     |
| `--tag`      | `$runt_tag`     | `os.environ["runt_tag"]`     |
| `--dry-run`  | `$runt_dry_run` | `os.environ.get("runt_dry_run")` |

- A flag is `true` when passed and unset otherwise.
- An optional value with no default is unset when it isn't given.
- Positionals are also passed to the script in order, so `$1` and `"$@"` still work.

### The syntax

Positionals are identified by their place on the command line:

| Declaration | Meaning                      |
| ----------- | ---------------------------- |
| `env`       | required                     |
| `[region]`  | optional                     |
| `files...`  | one or more, must come last  |

Options are identified by name, and can be given in any order:

| Declaration        | Meaning                    |
| ------------------ | -------------------------- |
| `--dry-run`        | a flag                     |
| `-n, --dry-run`    | a flag with a short form   |
| `--tag <tag>`      | an option that takes a value |

The name inside an option's `<...>` is only the placeholder shown in help. The variable is always named after the option itself.

### Constraints and defaults

Anywhere a value is described, it can be given a constraint after a colon and a default after an equals sign, in that order:

```text
<name: constraint = default>
```

| Declaration                     | Meaning                                |
| ------------------------------- | -------------------------------------- |
| `<count: int>`                  | a whole number                         |
| `<ratio: number>`               | any number                             |
| `<env: staging\|prod>`          | one of the listed choices              |
| `[count: int = 1]`              | optional, `1` when not given           |
| `--port <port: int = 8080>`     | a typed option with a default          |
| `--env <staging\|prod>`         | choices need no placeholder on options |

A default makes a value optional. runt checks values against their constraint before the script starts, and rejects the command with a message if one doesn't fit. It never changes a value: your script receives exactly what was typed.

### Extra arguments

Once a command declares arguments, anything it doesn't recognise is an error rather than being passed along. To hand extra arguments to the script anyway, put them after `--`:

```sh
runt deploy prod -- --verbose
```

They arrive after the declared positionals.

### Lists of values

`files...` collects one or more values. They are passed to the script as separate arguments, which is the reliable way to read them. The variable (`$runt_files`) holds the same values one per line.

### Notes are still notes

Only items that start with inline code and a colon are declarations, so an item like "`npm` must be installed" stays a plain note. If an item does look like a declaration but can't be understood, runt reports an error naming it instead of ignoring it.

Declared arguments need a code block to go to, so they can't be put on a group.
