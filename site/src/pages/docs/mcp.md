---
layout: ../../layouts/Docs.astro
title: MCP server
description: Give coding agents your Runtfile's commands as tools they can call.
---

runt can serve the commands in your Runtfile to coding agents as tools, over the [Model Context Protocol](https://modelcontextprotocol.io). Claude Code, Cursor, Codex and other agents that support MCP then see `deploy`, `test` and the rest as tools with descriptions and typed arguments, and call them instead of guessing at shell commands.

Everything a tool needs is already in your Runtfile. The paragraphs under a heading describe the tool, and [declared arguments](../arguments/) become its inputs, with their types, choices and defaults. A call is checked exactly as the command line would be, so an agent can only run your commands, with arguments they accept.

## Setting it up

The server is `runt --mcp`. Add it to your agent once, and it serves whichever Runtfile is in the project the agent is working in.

Claude Code, for every project:

```sh
claude mcp add --scope user runt -- runt --mcp
```

Use `--scope project` instead to save it in the project's `.mcp.json`, so everyone working on the project gets it.

Cursor, in `~/.cursor/mcp.json` for every project, or `.cursor/mcp.json` for one:

```json
{
  "mcpServers": {
    "runt": { "command": "runt", "args": ["--mcp"] }
  }
}
```

Other agents, Codex among them, take the same thing: the command `runt` with the argument `--mcp`.

Both Claude Code and Cursor ask you to approve a server the first time a project's config adds it.

### Which Runtfile

The server uses the nearest Runtfile at or above the directory the agent starts it in, the same way runt [finds one](../running/#finding-the-runtfile) on the command line. To serve a particular one, put `--file` first: `runt --file ops/Runtfile --mcp`.

The Runtfile is read again whenever it changes, so new and edited commands reach the agent straight away, without restarting anything.

## Commands as tools

Every command with code becomes a tool. Groups, which have no code, don't, but their subcommands do.

Take this command:

````md
## Deploy

Ship the current branch to an environment.

- Depends on: [Build](#build), [Test](#test)
- `<env: staging|prod>`: where to deploy to
- `[count: int = 1]`: how many copies
- `--tag <tag = latest>`: image tag to deploy
- `-n, --dry-run`: print what would happen

```bash
./deploy.sh "$runt_env"
```
````

An agent sees it as this tool:

```json
{
  "name": "deploy",
  "description": "Ship the current branch to an environment.\n\nRuns first: build, test",
  "inputSchema": {
    "type": "object",
    "properties": {
      "env": { "type": "string", "enum": ["staging", "prod"], "description": "where to deploy to" },
      "count": { "type": "integer", "default": 1, "description": "how many copies" },
      "tag": { "type": "string", "default": "latest", "description": "image tag to deploy" },
      "dry-run": { "type": "boolean", "description": "print what would happen" }
    },
    "required": ["env"]
  }
}
```

### Names

A tool is named after the command as you would type it, with spaces as underscores: `runt db seed` is the tool `db_seed`. Code directly under the Runtfile's title is the tool `runt`.

If two commands would give the same tool name, such as `db seed` and a command called `db_seed`, the server reports an error instead of choosing between them.

### Inputs

| Declared                 | Input                               |
| ------------------------ | ----------------------------------- |
| `env`                    | a required string                   |
| `[region]`               | an optional string                  |
| `files...`               | a list of strings, at least one     |
| `--tag <tag>`            | an optional string                  |
| `--dry-run`              | a boolean                           |
| `<count: int>`           | an integer                          |
| `<ratio: number>`        | a number                            |
| `<env: staging\|prod>`   | a string, one of the choices        |
| `= default`              | the default, which makes it optional |

A command that declares no arguments takes everything on the command line, so its tool has one optional input, `args`: a list of strings passed to the script as they are.

A command that does declare arguments takes only those. The command line lets you add more after `--`; a tool doesn't, so an agent is held to the arguments you declared.

## Calling a tool

A call runs the command just as `runt` on the command line would. Its inputs are turned into a command line and checked against the declared arguments, then the command's [dependencies](../dependencies/) run, then the command itself, in the Runtfile's directory.

What's different is where input and output go:

- **Output is collected** and sent back as the result: what each step printed, then how it ended.
- **Input is empty.** A command that asks a question gets end-of-file instead of waiting for an answer that can't come.
- **A failure is reported as one.** If the command exits with anything but `0`, the result is marked as an error, so the agent knows it didn't work.
- **Long output is cut to its end.** When a run prints more than about 50 KB, only the last 50 KB is sent, with a note saying how much was left out. The end is usually where the answer, or the error, is.

A call to `deploy` with `{ "env": "staging" }` returns something like:

```text
$ runt build
   Compiling app v0.1.0
    Finished release in 12.3s

$ runt test
test result: ok. 42 passed

$ runt deploy staging
Deploying latest to staging

Exited with status 0.
```

If arguments don't fit, such as `{ "env": "dev" }`, nothing runs and the result is the same error the command line would give.

## Keeping commands from agents

Some commands shouldn't be in an agent's hands, such as one that publishes a release. Add `Agents: hidden` to hide it:

````md
## Release

Tag the version and publish it.

- Agents: hidden

```bash
./release.sh
```
````

A hidden command isn't offered as a tool and can't be called as one. It still works as usual on the command line, and it still runs as a dependency of a command that isn't hidden. Hiding a group hides its subcommands too.

Agents also ask before they call a tool, unless you tell them not to. In Claude Code you approve each tool once, or allow it for the rest of the session or the project.

## MCP or the skill

The [agent skill](../skill/) and the MCP server do different jobs, and work well together.

- **The skill teaches an agent about runt,** so it can write and fix Runtfiles, and run commands through its shell.
- **The MCP server hands an agent your commands** as tools, with their arguments described and checked, and keeps it to the ones you allow.

Use the skill when the agent is working on the Runtfile itself, and the server when it is working on the project through the Runtfile.
