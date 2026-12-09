---
layout: ../../layouts/Docs.astro
title: Running runt
description: How runt finds its Runtfile, where scripts run, and how to turn on shell completions.
---

## Finding the Runtfile

runt looks for a file named `Runtfile` or `Runtfile.md` in the directory you are in. If there isn't one, it looks in the directory above, and keeps going up until it finds one. So you can run your project's commands from anywhere inside the project.

If two directories on the way up both have a Runtfile, the nearest one is used.

### Using a different file

To use a specific Runtfile, pass it with `--file`. It can have any name, and can live anywhere:

```sh
runt --file ../shared/tasks.md deploy
```

A directory works too, and means the Runtfile inside it.

`--file` has to be the first argument. runt can't make sense of the rest of the command line until it knows which Runtfile it is reading.

## Where scripts run

A command's script runs in the directory its Runtfile is in, whichever directory you called runt from. That keeps commands like `cargo build` or `npm test` working from anywhere in the project.

Two environment variables tell a script about the run:

| Variable                  | Value                                |
| ------------------------- | ------------------------------------ |
| `RUNTFILE_INVOCATION_DIR` | the directory runt was called from   |
| `RUNTFILE`                | the full path of the Runtfile in use |

Use the first when a command should act on where you are rather than on the project root:

````md
## Count

Count the files in the directory you are in

```bash
ls "$RUNTFILE_INVOCATION_DIR" | wc -l
```
````

## Shell completions

runt can complete command names, option names, and the choices of any [declared argument](../arguments/). Because commands come from your Runtfile, completions are worked out as you type: they always match the project you are in.

Turn them on by adding one line to your shell's startup file.

Bash, in `~/.bashrc`:

```sh
eval "$(runt --completions bash)"
```

Zsh, in `~/.zshrc`, after `compinit`:

```sh
source <(runt --completions zsh)
```

Put this line near the end of `~/.zshrc`. Each time `compinit` runs, it clears the completions registered before it, and some tools' setup scripts run it again, among them zsh frameworks and the Heroku CLI. If Tab lists files instead of commands, move runt's line below theirs.

Fish, in `~/.config/fish/config.fish`:

```sh
runt --completions fish | source
```

Then press Tab:

```text
$ runt d<Tab>
db      deploy

$ runt deploy --region <Tab>
us      eu
```

Zsh and fish also show each command's summary beside its name. Where runt has nothing to suggest, such as an argument with no choices, your shell completes file names as usual.

## Exit status

runt exits with whatever your script exits with, so it can be used in other scripts and in CI. The statuses that come from runt itself follow what a shell would report:

| Status         | Meaning                                                                 |
| -------------- | ----------------------------------------------------------------------- |
| the script's   | The command ran. This is its own exit status.                           |
| `1`            | runt couldn't go ahead: no Runtfile, or one it couldn't read or parse.  |
| `2`            | The command line was wrong, or a command was needed and none was given. |
| `126`          | The interpreter for a code block isn't executable.                      |
| `127`          | The interpreter for a code block isn't installed.                       |
| `128 + signal` | A signal ended the script. Ctrl-C gives `130`.                          |
| `130`          | You cancelled [interactive mode](../interactive/) before anything ran.   |

## Colour

Help and error messages are coloured when runt is writing to a terminal, and plain when its output is piped or redirected. Set the `NO_COLOR` environment variable to turn colour off everywhere, or `CLICOLOR_FORCE=1` to keep it on when piping.

This only applies to what runt itself prints. Whatever your scripts print is passed through untouched.

## Windows

runt runs on Windows; the [quickstart](../#windows) has the install command. There are some differences from macOS and Linux:

- **Bash blocks need a bash.** Git for Windows provides one. Run runt from Git Bash, or make sure Git's `bash` comes before the Windows system directories on your `PATH`; the `bash.exe` there is the WSL launcher, which can't read the script runt gives it.
- **Python blocks run with `python`**, since Windows installs of Python have no `python3`.
- **PowerShell and cmd blocks work out of the box**, with nothing extra to install. See [Code and interpreters](../interpreters/#powershell-and-cmd).
- **Completions are for bash, zsh and fish only**, so there are none for PowerShell.
- **Ctrl-C isn't handled specially.** runt stops along with the script and doesn't report an interrupt status.

If you use WSL, install the Linux build inside it and none of this applies.

## Other options

| Option            | What it does                                         |
| ----------------- | ---------------------------------------------------- |
| `--help`, `-h`    | Lists the commands here. Works on any command too.   |
| `--version`, `-V` | Prints runt's version.                               |
| `--mcp`           | Serves the commands to agents. See [MCP server](../mcp/). |
| `-i`, `--interactive` | Asks for the command and its arguments. See [Interactive mode](../interactive/). |

`runt --help`, `runt --version`, `runt --completions` and `runt --mcp` work in any directory, with or without a Runtfile.
