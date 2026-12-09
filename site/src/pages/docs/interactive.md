---
layout: ../../layouts/Docs.astro
title: Interactive mode
description: Pick a command from a list and fill in its arguments, without remembering either.
---

Run `runt -i` in a terminal, and runt shows your Runtfile's commands as a list to pick from. Choose one and runt asks for each of its [declared arguments](../arguments/) in turn, in a way that fits it: a list for choices, a yes or no for flags, a checked box for numbers. Then it shows you the command line and runs it.

It's a way into a project you don't know yet, and a way to run a command whose arguments you don't remember.

## Picking a command

```text
$ runt -i
Command
  > dep
  ❯ deploy     Ship the current branch to an environment.
    db seed    Fill the database with sample data.
```

Type to narrow the list down by name, move with the arrow keys, and press Enter to choose. Subcommands are listed by their full name, like `db seed`, so there's no tree to go through.

Name a group to pick from only its commands: `runt -i db`.

## Answering the arguments

runt asks for each argument the command declares, in the order they're declared. Each question shows the argument's help text and what kind of value it takes.

| Declared                   | Asked as                                            |
| -------------------------- | --------------------------------------------------- |
| `env`                      | text, which has to be given                         |
| `[region]`                 | text, which can be left empty to skip it            |
| `<count: int>`             | text, checked as a whole number as you type         |
| `<ratio: number>`          | text, checked as a number as you type               |
| `<env: staging\|prod>`     | a list of the choices                               |
| `files...`                 | one line, split into values the way a shell would   |
| `--dry-run`                | yes or no, starting at no                           |
| `= default`                | starts filled in with the default                   |

A value that doesn't fit, such as `ten` for a whole number, is pointed out straight away, and you can't move on until it's fixed.

A command that doesn't declare any arguments gets one line for whatever you'd type after its name, split the way a shell would split it.

### Starting from a command

To skip the list, name the command after `-i`. runt goes straight to its arguments:

```sh
runt -i deploy
```

Arguments you give on the command line are filled in, so you can keep them or change them as you go:

```sh
runt -i deploy prod --tag v2
```

## Checking before it runs

Once everything is answered, runt shows the command line it's about to run, and you choose what happens:

```text
Ready
runt deploy prod --tag=v2 --dry-run
  ❯ Run it
    Change env  (prod)
    Change count  (1)
    Change tag  (v2)
    Change dry-run  (yes)
    Cancel
```

Change any answer and you come back here. When you choose **Run it**, runt prints the command line and runs it, just as if you had typed it:

```text
→ runt deploy prod --tag=v2 --dry-run
Deploying v2 to prod (dry run)
```

The printed line is a command you can copy into a script, or type next time to skip the questions. Values left at their defaults are left out of it.

If the command has [dependencies](../dependencies/), they're listed here too, and run first as usual.

## Cancelling

Press Ctrl-C at any question to stop, or Esc. In the list of commands, the first Esc leaves the search and a second one stops. Nothing runs, and runt exits with status `130`, as a shell does for Ctrl-C.

## Only when you ask

runt only asks questions when you start it with `-i`. Without it, a command line means exactly what it says: bare `runt` and a group print help, and a command missing a required argument is an error.

In a terminal, that error says how to be asked instead:

```text
$ runt deploy --tag v2
error: the following required arguments were not provided:
  <env>

  tip: to be asked for it instead, run 'runt -i deploy --tag v2'
```

`-i` goes before the command, after `--file` if you use it: `runt --file ops/Runtfile -i deploy`. After a command's name, `-i` is one of that command's own arguments.

Interactive mode needs a terminal to ask its questions in, so `runt -i` in a script or with its input or output redirected is an error rather than a wait.
