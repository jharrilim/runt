---
layout: ../../layouts/Docs.astro
title: Interactive mode
description: Pick a command from a list and fill in its arguments, without remembering either.
---

Run `runt` on its own in a terminal, and it shows your Runtfile's commands as a list to pick from. Choose one and runt asks for each of its [declared arguments](../arguments/) in turn, in a way that fits it: a list for choices, a yes or no for flags, a checked box for numbers. Then it shows you the command line and runs it.

It's a way into a project you don't know yet, and a way to run a command whose arguments you don't remember.

## Picking a command

```text
$ runt
Command
  > dep
  ❯ deploy     Ship the current branch to an environment.
    db seed    Fill the database with sample data.
```

Type to narrow the list down by name, move with the arrow keys, and press Enter to choose. Subcommands are listed by their full name, like `db seed`, so there's no tree to go through.

Running a group, such as `runt db`, opens the list with only that group's commands.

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

## Filling in what's missing

Typing a command without the arguments it requires opens the questions for just those, instead of failing:

```text
$ runt deploy --tag v2
env
where to deploy to
  ❯ staging
    prod
```

Everything you did type is kept. Once the missing arguments are answered, you get the same check before it runs.

## Cancelling

Press Ctrl-C at any question to stop, or Esc. In the list of commands, the first Esc leaves the search and a second one stops. Nothing runs, and runt exits with status `130`, as a shell does for Ctrl-C.

## Only in a terminal

runt only asks questions when it's being used from a terminal, with both its input and its output connected to one. In a script, in CI, or with its output piped, it behaves exactly as it always has:

- bare `runt` prints help and exits with status `2`;
- a command missing a required argument is a usage error.

So nothing that runs runt automatically can end up waiting on a question. To see the help in a terminal, use `runt --help`.
