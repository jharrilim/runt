# Changelog

All notable changes to runt are recorded here. The format follows
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and versions follow
[Semantic Versioning](https://semver.org/spec/v2.0.0.html). Until 1.0, a minor
version may include breaking changes; they are listed under "Breaking".

The release workflow uses each version's section as its GitHub release notes.

## [Unreleased]

## [0.11.0] - 2026-12-09

### Added

- Interactive mode: `runt -i`. In a terminal, it shows the commands as a
  list to pick from, then asks for each declared argument in a way that
  fits it: a list for choices, yes or no for flags, values checked as you
  type. It shows the command line before running it, and lets you change
  any answer. `runt -i db` lists a group's commands, and `runt -i deploy`
  goes straight to a command's arguments, with any given filled in.
- In a terminal, a missing required argument's error suggests the
  `runt -i` command that would ask for it.

### Changed

- Code directly under the Runtfile's title can't declare an argument named
  `interactive`, or one with the short name `-i`, which are now runt's own
  option there.

## [0.10.0] - 2026-12-09

### Added

- An MCP server for coding agents: `runt --mcp`. It offers every command in
  the Runtfile as a tool, with its description and its declared arguments as
  typed inputs, and runs calls exactly as the command line would, returning
  the output and exit status. It notices when the Runtfile changes.
- `- Agents: hidden` under a command keeps it, or a whole group, from agents.

### Changed

- Code directly under the Runtfile's title can't declare an argument named
  `mcp`, which is now runt's own option there.

## [0.9.0] - 2026-12-09

### Added

- Dependencies. A list item under a command starting with `Depends on:` links
  to commands to run first: `- Depends on: [Build](#build), [Test](#test)`.
  Inline code after a link gives that command arguments, and braces pass on
  the command's own: `` [Build](#build) `{--release}` ``. Dependencies run in
  order, each at most once, are all checked before anything runs, and are
  listed in `--help`.

### Changed

- A list item under a command that starts with `Depends on:` is read as
  dependencies, and is an error if it can't be. Other list items are still
  ignored.

## [0.8.0] - 2026-12-08

### Added

- PowerShell and cmd code blocks, so commands can run on Windows with nothing
  extra installed. `powershell` (or `ps1`) runs with Windows PowerShell, and
  with `pwsh` on macOS and Linux; `pwsh` always means PowerShell 7; `cmd` (or
  `bat`, `batch`) is saved as a batch file and run directly, on Windows only.
- A PowerShell install script for Windows:
  `irm https://josephharrisonlim.com/runt/install.ps1 | iex`.

## [0.7.0] - 2026-12-08

### Breaking

- runt's two environment variables are renamed. `RUNT_FILE` is now `RUNTFILE`,
  and `RUNT_INVOCATION_DIR` is now `RUNTFILE_INVOCATION_DIR`. Scripts that read
  the old names will get nothing, so update them. Declared arguments are always
  set as `runt_<name>`, and on Windows variable names ignore case, so an
  argument called `file` was the same variable as `RUNT_FILE`. The new names
  can't be produced by any argument.

### Added

- Windows builds. Releases include a zip for `x86_64-pc-windows-msvc`
  containing `runt.exe`. Windows support is new and has limits: Bash blocks
  need a bash such as the one in Git for Windows, Python blocks run with
  `python`, and PowerShell and cmd blocks, PowerShell completions and Ctrl-C
  handling aren't there yet.

### Fixed

- A Runtfile saved with Windows line endings no longer passes `\r` into its
  scripts.
- On Windows, interpreters are looked up along the `PATH`, so `bash` is your
  bash and not the WSL launcher, and commands like `npx` resolve.

## [0.6.0] - 2026-12-08

### Added

- Several code blocks per command. They run in order, each can be in a
  different language, and a failing block stops the rest. Before, only the last
  block ran.
- Colour. Help and error messages are coloured in a terminal, and plain when
  piped or when `NO_COLOR` is set.
- Ctrl-C is handled cleanly. runt waits for the script to deal with the
  interrupt, then reports it and removes its temporary file.

### Changed

- Exit statuses follow shell conventions: `127` when a code block's interpreter
  isn't installed and `126` when it isn't executable (both were `1`), and `128`
  plus the signal number when a signal ends the script, so Ctrl-C gives `130`
  (was `1`).
- Bare `runt` exits `2` with help whether or not there is a Runtfile. It was `0`
  without one.
- runt's own errors are labelled `error:` like usage errors, with the
  underlying reason on a `caused by:` line.
- A Runtfile that can't be read, or isn't valid text, gives a clear error.
- Dependencies updated, including clap 4.6 and comrak 1.3.

## [0.5.0] - 2026-12-08

### Added

- runt finds your Runtfile from anywhere in a project. It uses the nearest
  `Runtfile` or `Runtfile.md` at or above the current directory.
- `--file`, to use a specific Runtfile with any name, anywhere. It has to be the
  first argument.
- Shell completions for bash, zsh and fish, printed by
  `runt --completions <shell>`. They complete command names, option names and
  the choices of declared arguments, and always match the Runtfile in effect.
- `RUNT_INVOCATION_DIR` and `RUNT_FILE` are set for every script: the directory
  runt was called from, and the path of the Runtfile. (Renamed in 0.7.0.)

### Changed

- Scripts run in the directory their Runtfile is in, whichever directory runt
  was called from. Until now these were always the same place.
- Top-level help lists `--file` and `--completions`, and its usage line reads
  `runt [OPTIONS] <COMMAND>`.
- Code directly under the Runtfile's title can't declare arguments named `file`
  or `completions`. Commands still can.

## [0.4.2] - 2026-12-08

### Added

- Linux builds. Releases include fully static binaries for x86_64 and ARM64
  Linux, which run on any distribution.
- An install script for macOS and Linux:
  `curl -fsSL https://josephharrisonlim.com/runt/install.sh | sh`. It downloads
  the build for your machine, checks it against the release's checksums, and
  puts `runt` in `~/.local/bin`.
- Homebrew on Linux.
- Each release has a `checksums.txt` with the SHA-256 of every archive.

### Changed

- Releases are built and published by GitHub Actions when a version tag is
  pushed, and the Homebrew formula is generated from the release's checksums.

## [0.4.1] - 2026-12-08

### Changed

- Asking for a command with no Runtfile now fails. `runt build` in a directory
  without a Runtfile exits with status 1 and an error, instead of printing help
  and exiting 0.
- runt is released under the MIT licence, and the licence file is included in
  the release archives.

### Fixed

- Building from source on recent Linux. `cargo install --git` failed where the
  system compiler is a newer GCC, because of a C dependency runt never used.
  That dependency is gone.

## [0.4.0] - 2026-12-08

### Added

- Declared arguments. A list item under a command that starts with inline code
  followed by a colon declares an argument, and the rest of the item is its
  help text. Positionals can be required (`env`), optional (`[region]`) or
  variadic (`files...`); options are flags (`--dry-run`) or take a value
  (`--tag <tag>`). A value can have a constraint and a default, written
  `<name: constraint = default>`, where a constraint is `int`, `number`, or
  choices such as `staging|prod`.
- Declared arguments reach the script as `runt_<name>` environment variables,
  are checked before the script runs, and are listed in `--help`.

### Changed

- A command that declares arguments rejects anything it doesn't recognise. Put
  extra arguments after `--` to pass them through. Commands that declare nothing
  pass everything through as before.
- A list item under a command written as `` `code`: text `` is read as an
  argument declaration, and is an error if it isn't a valid one. Other list
  items are still ignored.

## [0.3.0] - 2026-12-08

### Added

- Configurable interpreters. Name the command to run a block after its
  language (` ```python uv run python `), or set it for the whole file in front
  matter under `interpreters:`. Front matter can also add languages runt doesn't
  know.
- More languages out of the box: `sh`, `zsh`, `fish`, `ruby`, `perl`, `php` and
  `lua`, alongside `bash`, `python` and `javascript`.
- All arguments are passed to the script, including ones that look like flags.
- Full descriptions. Every paragraph under a heading is kept. The first is the
  summary in command lists, and `--help` shows them all.
- `runt --version`.
- A Runtfile can have any title, or none.
- An agent skill for coding agents: `npx skills add jharrilim/runt`.

### Changed

- Scripts run from a temporary file with stdin, stdout and stderr connected
  directly, so output streams live, scripts can read input, and Bash errors are
  no longer hidden.
- The script's exit code is passed through. runt used to exit 0 regardless.
- `python` blocks run with `python3` instead of `python`.
- A command with no code block, including bare `runt`, prints help instead of
  running an empty script.
- A code block in a language with no interpreter is an error when run, instead
  of being run with Bash.
- A second `#` title, or a heading that skips a level, is an error instead of
  being merged into the previous command.

### Fixed

- A panic when the Runtfile's title was anything other than `runt`.
- Subcommands under the second and later sections were attached to the first
  section.
- Multi-paragraph and formatted descriptions kept only their last fragment.

## [0.2.0] - 2024-01-31

### Fixed

- A bug in top-level title and about generation.

## [0.1.0] - 2023-01-18

- The initial release of runt.

[Unreleased]: https://github.com/jharrilim/runt/compare/v0.11.0...HEAD
[0.11.0]: https://github.com/jharrilim/runt/compare/v0.10.0...v0.11.0
[0.10.0]: https://github.com/jharrilim/runt/compare/v0.9.0...v0.10.0
[0.9.0]: https://github.com/jharrilim/runt/compare/v0.8.0...v0.9.0
[0.8.0]: https://github.com/jharrilim/runt/compare/v0.7.0...v0.8.0
[0.7.0]: https://github.com/jharrilim/runt/compare/v0.6.0...v0.7.0
[0.6.0]: https://github.com/jharrilim/runt/compare/v0.5.0...v0.6.0
[0.5.0]: https://github.com/jharrilim/runt/compare/v0.4.2...v0.5.0
[0.4.2]: https://github.com/jharrilim/runt/compare/v0.4.1...v0.4.2
[0.4.1]: https://github.com/jharrilim/runt/compare/v0.4.0...v0.4.1
[0.4.0]: https://github.com/jharrilim/runt/compare/v0.3.0...v0.4.0
[0.3.0]: https://github.com/jharrilim/runt/compare/v0.2.0...v0.3.0
[0.2.0]: https://github.com/jharrilim/runt/compare/0.1.0...v0.2.0
[0.1.0]: https://github.com/jharrilim/runt/releases/tag/0.1.0
