---
layout: ../../layouts/Docs.astro
title: Dependencies
description: How to make a command run other commands first, and pass them arguments.
---

A command can depend on other commands. When you run it, runt runs those first, in order, and only starts the command's own code if they all succeed.

## Declaring dependencies

Add a list item under the command's heading that starts with `Depends on:`, followed by links to the commands it needs:

````md
## Build

Compile the project

```bash
cargo build
```

## Test

Run the test suite

```bash
cargo test
```

## Deploy

Ship the current branch

- Depends on: [Build](#build), [Test](#test)

```bash
./deploy.sh
```
````

```sh
runt deploy
```

This runs `build`, then `test`, then `deploy`'s own code.

The links are ordinary Markdown links to headings, so they work when the Runtfile is read on GitHub or in an editor too: click one to jump to the command it names. The link text is only for display, so `[the build step](#build)` works as well.

Only a list item starting with `Depends on:` declares dependencies. A link anywhere else, such as "see [Deploy](#deploy) for credentials" in a description, is an ordinary link.

### Linking to a command

A link names a command by its heading's anchor: the heading lowercased, with spaces turned into hyphens and punctuation removed. These are the anchors GitHub gives headings, so a link that works when you click it there works in runt.

| Heading             | Link               |
| ------------------- | ------------------ |
| `## Build`          | `(#build)`         |
| `## Run Migrations` | `(#run-migrations)` |
| `### Up` (under `## Db`) | `(#up)`       |

Anchors don't include the parent's name, so if two headings have the same text, the second is `#up-1`, the third `#up-2`, and so on, again as on GitHub.

A link that doesn't match any command is an error that names the link, so renaming a heading can't quietly drop a dependency.

## Passing arguments

Put arguments for a dependency in inline code right after its link:

```md
- Depends on: [Build](#build) `--release`, [Test](#test) `unit --quiet`
```

The code is split into arguments the way a shell would split it: quotes group words, so `` `--message "two words"` `` is two arguments, and a backslash keeps the next character as it is. Nothing in it is run through a shell, so `$HOME`, `*` and the like are passed as they are.

The arguments are checked against the dependency's [declared arguments](../arguments/) when the Runtfile is read, so a typo is reported straight away. For a dependency that doesn't declare any, they are passed to its script as they are, the same as typing them after its name.

### Forwarding the command's own arguments

To pass along what was given to the command itself, refer to its declared arguments in braces:

````md
## Deploy

Ship the current branch

- Depends on: [Build](#build) `{--release}`, [Push](#push) `{env} --tag={tag}`
- `env`: where to deploy to
- `--tag <tag = latest>`: image tag to push
- `--release`: build with optimisations

```bash
./deploy.sh "$runt_env"
```
````

```sh
runt deploy prod --release
```

This runs `runt build --release`, then `runt push prod --tag=latest`, then `deploy`'s own code.

| Reference      | Becomes                                                        |
| -------------- | -------------------------------------------------------------- |
| `{env}`        | the value of `env`, or nothing if it is optional and not given |
| `{files...}`   | every value of `files`, each as its own argument               |
| `{--release}`  | `--release` if the flag was passed, otherwise nothing          |
| `{--tag}`      | `--tag` and its value if it has one, otherwise nothing          |

A reference can also be part of a larger argument, which is how to pass a value under a different name: `--profile={mode}`. If the value it refers to isn't set, the whole argument is left out.

References can only name arguments the command declares. Anything else is an error when the Runtfile is read. To write a literal brace, double it (`{{` or `}}`), or put it in single quotes, where braces are never read as references.

## How dependencies run

- **In order.** Dependencies run one after another, in the order they are listed. Each one's own dependencies run before it.
- **Once each.** If two commands both depend on `build`, it runs once. A dependency given different arguments counts as a different run, so if one step needs `build` and another `build --release`, both run.
- **Checked first.** Every dependency's arguments are worked out and checked before anything runs. A mistake in the last one stops the whole command before the first one starts.
- **Stopping on failure.** If a dependency fails, nothing after it runs, and runt exits with that dependency's exit status.
- **Every time.** runt doesn't check whether a dependency's work is already done. It runs whenever the command does.

Each dependency is its own script, run the same way as if you had run it yourself: in the Runtfile's directory, with its own [declared arguments](../arguments/) as variables. Variables set by one script aren't seen by the next.

## In help

A command's `--help` lists what it depends on, as written in the Runtfile:

<pre class="terminal"><code>Ship the current branch

<span class="c-header">Depends on:</span> <span class="c-literal">build</span> <span class="c-placeholder">{--release}</span>, <span class="c-literal">push</span> <span class="c-placeholder">{env} --tag={tag}</span>

<span class="c-header">Usage:</span> <span class="c-literal">runt deploy</span> <span class="c-placeholder">[OPTIONS]</span> <span class="c-placeholder">&lt;env&gt;</span> <span class="c-literal">[--</span> <span class="c-placeholder">[ARGS]...</span><span class="c-literal">]</span>

<span class="c-header">Arguments:</span>
  <span class="c-placeholder">&lt;env&gt;</span>      where to deploy to
  <span class="c-placeholder">[ARGS]...</span>  Extra arguments passed to the script as they are

<span class="c-header">Options:</span>
      <span class="c-literal">--tag</span> <span class="c-placeholder">&lt;tag&gt;</span>  image tag to push [default: latest]
      <span class="c-literal">--release</span>    build with optimisations
  <span class="c-literal">-h</span>, <span class="c-literal">--help</span>       Print help</code></pre>

## Rules

- A command can depend on another only if that command has code. A group of subcommands can't be a dependency.
- A command can't depend on itself, directly or through others. runt reports the loop, such as `deploy → test → deploy`, when it reads the Runtfile.
- A group can't declare dependencies, since it has no code to run after them.
- Dependencies must be in the same Runtfile.
