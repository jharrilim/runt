//! Dependencies: commands that run before another one.
//!
//! A command declares them in a list item that starts with `Depends on:`,
//! followed by links to the headings of the commands it needs, each
//! optionally followed by its arguments in inline code:
//!
//! ```text
//! - Depends on: [Build](#build) `{--release}`, [Test](#test)
//! ```
//!
//! Arguments are split into words the way a shell would, and can refer to
//! the depending command's own declared arguments in braces.

use std::collections::{HashMap, HashSet};

use anyhow::{anyhow, bail, Result};
use clap::Command as ClapCommand;
use la_arena::Idx;

use crate::args::{ArgSpec, Kind};
use crate::compile::{match_command, Invocation};
use crate::runtfile::{Command, Runtfile};

/// The words a list item starts with to declare dependencies.
pub const MARKER: &str = "Depends on:";

/// One command that has to run first.
#[derive(Debug, Clone, PartialEq)]
pub struct Dependency {
    /// The heading anchor the link points to, without its `#`.
    pub anchor: String,
    /// The command the anchor names, once the whole Runtfile is read.
    pub target: Option<Idx<Command>>,
    /// The arguments as written in the Runtfile, for help and messages.
    pub written: String,
    /// The arguments, split into words.
    pub words: Vec<Word>,
}

/// One argument, made of literal text and references.
pub type Word = Vec<Piece>;

#[derive(Debug, Clone, PartialEq)]
pub enum Piece {
    Text(String),
    /// `{name}`: the value of an argument.
    Value(String),
    /// `{name...}`: every value of a variadic positional, as separate words.
    Values(String),
    /// `{--name}`: an option or flag, passed on in the form it was given.
    Forward(String),
}

/// One piece of a `Depends on:` list item, as Markdown gives it.
#[derive(Debug)]
pub enum Inline {
    Text(String),
    Link(String),
    Code(String),
    Other,
}

/// Reads the dependencies out of a `Depends on:` list item, given the
/// item's inline content in order. `None` when the item isn't one.
pub fn read_item(inlines: Vec<Inline>) -> Option<Result<Vec<Dependency>, String>> {
    let mut inlines = inlines.into_iter().peekable();
    let first = match inlines.peek() {
        Some(Inline::Text(text)) => text.trim_start(),
        _ => return None,
    };
    let rest = first.strip_prefix(MARKER)?.to_string();
    inlines.next();
    Some(read_list(rest, inlines))
}

fn read_list(
    mut between: String,
    inlines: impl Iterator<Item = Inline>,
) -> Result<Vec<Dependency>, String> {
    let mut deps: Vec<Dependency> = vec![];
    // Whether the last thing read was a link, so arguments may follow.
    let mut after_link = false;

    for inline in inlines {
        match inline {
            Inline::Text(text) => between.push_str(&text),
            Inline::Link(url) => {
                check_between(&between, &deps)?;
                between.clear();
                let Some(anchor) = url.strip_prefix('#') else {
                    return Err(format!(
                        "the link `{url}` doesn't point to a heading in this Runtfile. \
                         Dependencies are links like `(#build)`"
                    ));
                };
                deps.push(Dependency {
                    anchor: anchor.to_string(),
                    target: None,
                    written: String::new(),
                    words: vec![],
                });
                after_link = true;
            }
            Inline::Code(code) => {
                let Some(dep) = deps
                    .last_mut()
                    .filter(|_| after_link && between.trim().is_empty())
                else {
                    return Err(format!(
                        "the arguments `{code}` don't follow a link. \
                         Put them right after the link of the command they are for"
                    ));
                };
                dep.words = split(&code)?;
                dep.written = code.trim().to_string();
                between.clear();
                after_link = false;
            }
            Inline::Other => {
                return Err("only links, inline code and commas can follow `Depends on:`".into());
            }
        }
    }
    check_between(&between, &deps)?;
    if deps.is_empty() {
        return Err("no commands are linked after `Depends on:`".into());
    }
    Ok(deps)
}

/// Checks the text between two links is only a separator.
fn check_between(text: &str, deps: &[Dependency]) -> Result<(), String> {
    if text.chars().all(|c| c == ',' || c.is_whitespace()) {
        Ok(())
    } else if deps.is_empty() {
        Err(format!("expected a link to a command, found `{}`", text.trim()))
    } else {
        Err(format!(
            "expected a comma and another link, found `{}`. \
             Give a dependency's arguments in inline code right after its link",
            text.trim()
        ))
    }
}

/// Splits arguments into words the way a shell would: whitespace separates
/// words, quotes group them, and a backslash escapes the next character.
/// Braces refer to arguments, except inside single quotes; `{{` and `}}`
/// are literal braces.
pub fn split(text: &str) -> Result<Vec<Word>, String> {
    split_words(text, true)
}

/// Splits a command line into words the way a shell would, with braces
/// taken as they are.
pub fn split_plain(text: &str) -> Result<Vec<String>, String> {
    Ok(split_words(text, false)?
        .into_iter()
        .map(|word| {
            word.into_iter()
                .map(|piece| match piece {
                    Piece::Text(text) => text,
                    _ => unreachable!("no references without braces"),
                })
                .collect()
        })
        .collect())
}

fn split_words(text: &str, references: bool) -> Result<Vec<Word>, String> {
    #[derive(PartialEq)]
    enum Quote {
        None,
        Single,
        Double,
    }

    let mut words = vec![];
    let mut word: Word = vec![];
    let mut literal = String::new();
    let mut started = false;
    let mut quote = Quote::None;
    let mut chars = text.chars().peekable();

    while let Some(c) = chars.next() {
        match (&quote, c) {
            (Quote::Single, '\'') => quote = Quote::None,
            (Quote::Single, c) => literal.push(c),
            (Quote::Double, '"') => quote = Quote::None,
            (Quote::Double, '\\') if matches!(chars.peek(), Some('"' | '\\')) => {
                literal.push(chars.next().unwrap_or_default());
            }
            (Quote::None, c) if c.is_whitespace() => {
                if started {
                    if !literal.is_empty() {
                        word.push(Piece::Text(std::mem::take(&mut literal)));
                    }
                    words.push(std::mem::take(&mut word));
                    started = false;
                }
                continue;
            }
            (Quote::None, '\'') => quote = Quote::Single,
            (Quote::None, '"') => quote = Quote::Double,
            (Quote::None, '\\') => match chars.next() {
                Some(next) => literal.push(next),
                None => literal.push('\\'),
            },
            (_, '{') if references && chars.peek() == Some(&'{') => {
                chars.next();
                literal.push('{');
            }
            (_, '{') if references => {
                let mut reference = String::new();
                loop {
                    match chars.next() {
                        Some('}') => break,
                        Some(c) => reference.push(c),
                        None => {
                            return Err(format!(
                                "`{{{reference}` has no closing brace. Write `{{{{` for a literal brace"
                            ))
                        }
                    }
                }
                if !literal.is_empty() {
                    word.push(Piece::Text(std::mem::take(&mut literal)));
                }
                word.push(reference_piece(&reference)?);
            }
            (_, '}') if references && chars.peek() == Some(&'}') => {
                chars.next();
                literal.push('}');
            }
            (_, '}') if references => {
                return Err("a `}` has no opening brace. Write `}}` for a literal brace".into());
            }
            (_, c) => literal.push(c),
        }
        started = true;
    }

    match quote {
        Quote::Single => return Err("a single quote isn't closed".into()),
        Quote::Double => return Err("a double quote isn't closed".into()),
        Quote::None => {}
    }
    if started {
        if !literal.is_empty() {
            word.push(Piece::Text(literal));
        }
        words.push(word);
    }
    Ok(words)
}

fn reference_piece(reference: &str) -> Result<Piece, String> {
    let reference = reference.trim();
    let piece = if let Some(name) = reference.strip_prefix("--") {
        Piece::Forward(name.to_string())
    } else if let Some(name) = reference.strip_suffix("...") {
        Piece::Values(name.to_string())
    } else {
        Piece::Value(reference.to_string())
    };
    match &piece {
        Piece::Forward(name) | Piece::Values(name) | Piece::Value(name) if name.is_empty() => {
            Err(format!("`{{{reference}}}` doesn't name an argument"))
        }
        _ => Ok(piece),
    }
}

/// Checks a command's references against the arguments it declares.
pub fn check_references(command: &Command) -> Result<(), String> {
    for dep in &command.deps {
        for word in &dep.words {
            for piece in word {
                check_piece(piece, word.len(), &command.args)?;
            }
        }
    }
    Ok(())
}

fn check_piece(piece: &Piece, pieces_in_word: usize, args: &[ArgSpec]) -> Result<(), String> {
    let (name, written) = match piece {
        Piece::Text(_) => return Ok(()),
        Piece::Value(name) => (name, format!("{{{name}}}")),
        Piece::Values(name) => (name, format!("{{{name}...}}")),
        Piece::Forward(name) => (name, format!("{{--{name}}}")),
    };
    let Some(spec) = args.iter().find(|spec| spec.name == *name) else {
        return Err(format!("`{written}` refers to an argument it doesn't declare"));
    };
    let alone = pieces_in_word == 1;
    match piece {
        Piece::Forward(_) if spec.kind == Kind::Positional => Err(format!(
            "`{written}` refers to the positional `{name}`. Write `{{{name}}}` to pass its value"
        )),
        Piece::Forward(_) if !alone => Err(format!(
            "`{written}` stands for a whole option, so it has to be an argument on its own"
        )),
        Piece::Values(_) if !spec.variadic => Err(format!(
            "`{written}` is for arguments that take several values. Write `{{{name}}}`"
        )),
        Piece::Values(_) if !alone => Err(format!(
            "`{written}` stands for several arguments, so it can't be part of a larger one"
        )),
        Piece::Value(_) if spec.variadic => Err(format!(
            "`{name}` takes several values. Write `{{{name}...}}` to pass them all"
        )),
        _ => Ok(()),
    }
}

/// The anchor GitHub gives a heading: lowercased, punctuation removed and
/// each space turned into a hyphen. `taken` counts the anchors so far; a
/// repeated one gets `-1`, `-2` and so on.
pub fn anchor(heading: &str, taken: &mut HashMap<String, usize>) -> String {
    let base: String = heading
        .trim()
        .to_lowercase()
        .chars()
        .filter(|c| c.is_alphanumeric() || matches!(c, ' ' | '-' | '_'))
        .map(|c| if c == ' ' { '-' } else { c })
        .collect();
    let mut anchor = base.clone();
    while taken.contains_key(&anchor) {
        let count = taken.entry(base.clone()).or_insert(0);
        *count += 1;
        anchor = format!("{base}-{count}");
    }
    taken.insert(anchor.clone(), 0);
    anchor
}

/// Points every dependency at its command, and checks the commands depend
/// on each other in a way that can run.
pub fn resolve(runtfile: &mut Runtfile) -> Result<()> {
    let anchors: HashMap<String, Idx<Command>> = runtfile
        .commands
        .iter()
        .map(|(index, command)| (command.anchor.clone(), index))
        .collect();

    let indices: Vec<Idx<Command>> = runtfile.commands.iter().map(|(index, _)| index).collect();
    for index in indices {
        let command = runtfile.command(index);
        if command.deps.is_empty() {
            continue;
        }
        let name = display_name(command);
        if !command.has_code() {
            bail!("`{name}` has dependencies but no code block to run after them.");
        }
        let mut targets = vec![];
        for dep in &command.deps {
            let Some(&target) = anchors.get(&dep.anchor) else {
                bail!(
                    "The dependency link `#{}` of `{name}` doesn't match any command's heading.",
                    dep.anchor
                );
            };
            let target_command = runtfile.command(target);
            if !target_command.has_code() {
                bail!(
                    "`{name}` depends on `{}`, which has no code block to run.",
                    display_name(target_command)
                );
            }
            targets.push(target);
        }
        for (dep, target) in runtfile.command_mut(index).deps.iter_mut().zip(targets) {
            dep.target = Some(target);
        }
    }

    // A command that leads back to itself would never finish.
    let mut done = HashSet::new();
    for (index, _) in runtfile.commands.iter() {
        let mut path = vec![];
        find_loop(runtfile, index, &mut path, &mut done)?;
    }
    Ok(())
}

fn find_loop(
    runtfile: &Runtfile,
    index: Idx<Command>,
    path: &mut Vec<Idx<Command>>,
    done: &mut HashSet<Idx<Command>>,
) -> Result<()> {
    if done.contains(&index) {
        return Ok(());
    }
    if let Some(start) = path.iter().position(|&seen| seen == index) {
        let names: Vec<&str> = path[start..]
            .iter()
            .chain(std::iter::once(&index))
            .map(|&i| display_name(runtfile.command(i)))
            .collect();
        bail!(
            "These commands depend on each other in a loop, so none could run first: {}.",
            names.join(" → ")
        );
    }
    path.push(index);
    for dep in &runtfile.command(index).deps {
        if let Some(target) = dep.target {
            find_loop(runtfile, target, path, done)?;
        }
    }
    path.pop();
    done.insert(index);
    Ok(())
}

/// How a command is named in messages: as it is typed after `runt`.
pub fn display_name(command: &Command) -> &str {
    if command.path.is_empty() {
        "the Runtfile"
    } else {
        &command.path
    }
}

/// Checks the dependencies whose arguments are all written out, so that a
/// mistake in them is found whichever command is run.
pub fn check_literal(runtfile: &Runtfile, cli: &ClapCommand) -> Result<()> {
    for (_, command) in runtfile.commands.iter() {
        for dep in &command.deps {
            let literal = dep
                .words
                .iter()
                .all(|word| word.iter().all(|piece| matches!(piece, Piece::Text(_))));
            if literal {
                let args = expand(dep, &[], &[]);
                invoke(runtfile, cli, command, dep, &args)?;
            }
        }
    }
    Ok(())
}

/// One command to run, and the command line that runs it.
#[derive(Debug, Clone)]
pub struct Step {
    /// What would be typed after `runt` to run this step on its own.
    pub words: Vec<String>,
    pub invocation: Invocation,
}

/// Everything to run for `invocation`, in order: its dependencies, theirs
/// before them, and the command itself last. A command run with the same
/// arguments twice is only included the first time. `words` is the command
/// line, after `runt`, that asked for `invocation`.
pub fn plan(
    runtfile: &Runtfile,
    cli: &ClapCommand,
    words: Vec<String>,
    invocation: Invocation,
) -> Result<Vec<Step>> {
    let mut steps = vec![];
    let mut seen = HashSet::new();
    add_dependencies(runtfile, cli, &invocation, &mut seen, &mut steps)?;
    steps.push(Step { words, invocation });
    Ok(steps)
}

fn add_dependencies(
    runtfile: &Runtfile,
    cli: &ClapCommand,
    invocation: &Invocation,
    seen: &mut HashSet<(Idx<Command>, Vec<String>)>,
    steps: &mut Vec<Step>,
) -> Result<()> {
    let command = &invocation.command;
    for dep in &command.deps {
        let Some(target) = dep.target else { continue };
        let args = expand(dep, &command.args, &invocation.values);
        if !seen.insert((target, args.clone())) {
            continue;
        }
        let dependency = invoke(runtfile, cli, command, dep, &args)?;
        add_dependencies(runtfile, cli, &dependency, seen, steps)?;
        let words = runtfile
            .command(target)
            .path
            .split_whitespace()
            .map(String::from)
            .chain(args)
            .collect();
        steps.push(Step { words, invocation: dependency });
    }
    Ok(())
}

/// The arguments a dependency is run with, given the values of the
/// depending command's arguments.
fn expand(dep: &Dependency, specs: &[ArgSpec], values: &[(String, Vec<String>)]) -> Vec<String> {
    let values_of = |name: &str| -> &[String] {
        values
            .iter()
            .find(|(n, _)| n == name)
            .map(|(_, v)| v.as_slice())
            .unwrap_or_default()
    };

    let mut args = vec![];
    'words: for word in &dep.words {
        let mut arg = String::new();
        for piece in word {
            match piece {
                Piece::Text(text) => arg.push_str(text),
                Piece::Value(name) => match values_of(name).first() {
                    Some(value) => arg.push_str(value),
                    // A word that refers to a missing value is left out.
                    None => continue 'words,
                },
                Piece::Values(name) => {
                    args.extend(values_of(name).iter().cloned());
                    continue 'words;
                }
                Piece::Forward(name) => {
                    let given = values_of(name);
                    if !given.is_empty() {
                        args.push(format!("--{name}"));
                        let takes_value = specs
                            .iter()
                            .any(|spec| spec.name == *name && spec.kind == Kind::Option);
                        if takes_value {
                            args.extend(given.iter().cloned());
                        }
                    }
                    continue 'words;
                }
            }
        }
        args.push(arg);
    }
    args
}

/// Reads `args` the way the command line would be read for the dependency's
/// command, checking them against what it declares.
fn invoke(
    runtfile: &Runtfile,
    cli: &ClapCommand,
    command: &Command,
    dep: &Dependency,
    args: &[String],
) -> Result<Invocation> {
    let target = runtfile.command(dep.target.expect("dependencies are resolved when parsed"));
    let words: Vec<String> = target
        .path
        .split_whitespace()
        .map(String::from)
        .chain(args.iter().cloned())
        .collect();
    let shown = if args.is_empty() {
        display_name(target).to_string()
    } else {
        format!("{} {}", display_name(target), args.join(" "))
    };

    let matches = cli
        .clone()
        .try_get_matches_from(std::iter::once("runt".to_string()).chain(words))
        .map_err(|error| {
            let message = error.render().to_string();
            let first = message.lines().next().unwrap_or_default();
            let reason = first.strip_prefix("error: ").unwrap_or(first);
            anyhow!(
                "`{}` depends on `{shown}`, which can't run with those arguments: {reason}",
                display_name(command)
            )
        })?;
    let invocation = match_command(runtfile, &matches);
    if invocation.command.path != target.path {
        bail!(
            "`{}` depends on `{shown}`, which would run `{}` instead.",
            display_name(command),
            display_name(&invocation.command)
        );
    }
    Ok(invocation)
}

/// A command line as it could be typed into a shell, quoting the words
/// that need it.
pub fn join_words(words: &[String]) -> String {
    words
        .iter()
        .map(|word| {
            let plain = !word.is_empty()
                && word
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || "-_=./:,@+%".contains(c));
            if plain {
                word.clone()
            } else {
                format!("'{}'", word.replace('\'', r"'\''"))
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}
