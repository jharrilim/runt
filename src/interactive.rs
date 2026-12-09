//! Interactive mode: picking a command from a list and answering its
//! arguments, when runt is used from a terminal.
//!
//! Nothing here runs anything. It works out a command line, the words that
//! would be typed after `runt`, and hands it back to be run the usual way,
//! so a command chosen here behaves exactly as one typed out.

use std::io::{self, IsTerminal};

use clap::error::ErrorKind;
use clap::Command as ClapCommand;
use demand::{Confirm, DemandOption, Input, InputValidator, Select};

use crate::args::{ArgSpec, Constraint, Kind};
use crate::compile::match_command;
use crate::deps::{self, join_words, split_plain};
use crate::runtfile::{Command, Runtfile};

/// What interactive mode made of a command line.
pub enum Outcome {
    /// Nothing to ask: run the command line as it is.
    Unchanged,
    /// Run this command line instead.
    Run(Vec<String>),
    /// The person cancelled; run nothing.
    Cancelled,
}

/// Whether runt may ask questions: only when it is being used from a
/// terminal, so a script or CI can never be left waiting on one.
pub fn available() -> bool {
    io::stdin().is_terminal() && io::stdout().is_terminal() && io::stderr().is_terminal()
}

/// Asks for what `args` leaves out: a command, when none is named, or the
/// required arguments of the command named.
pub fn complete(runtfile: &Runtfile, cli: &ClapCommand, args: &[String]) -> io::Result<Outcome> {
    let error = match cli
        .clone()
        .try_get_matches_from(std::iter::once("runt".to_string()).chain(args.iter().cloned()))
    {
        Ok(_) => return Ok(Outcome::Unchanged),
        Err(error) => error,
    };
    let asked = match error.kind() {
        // Bare `runt`, or a group without a subcommand.
        ErrorKind::DisplayHelpOnMissingArgumentOrSubcommand => {
            pick(runtfile, scope(runtfile, args))
        }
        ErrorKind::MissingRequiredArgument => match given(runtfile, cli, args) {
            Some((command, answers, extras)) => fill(runtfile, &command, answers, extras),
            None => return Ok(Outcome::Unchanged),
        },
        // Anything else is reported as usual.
        _ => return Ok(Outcome::Unchanged),
    };
    match asked {
        Ok(Some(words)) => Ok(Outcome::Run(words)),
        Ok(None) => Ok(Outcome::Cancelled),
        Err(e) if e.kind() == io::ErrorKind::Interrupted => Ok(Outcome::Cancelled),
        Err(e) => Err(e),
    }
}

/// The group named by the leading words of `args`, or the whole Runtfile.
fn scope<'a>(runtfile: &'a Runtfile, args: &[String]) -> &'a Command {
    let mut command = runtfile.root_command();
    for word in args {
        let next = command
            .subcommands
            .iter()
            .map(|&index| runtfile.command(index))
            .find(|sub| sub.name == *word);
        match next {
            Some(sub) => command = sub,
            None => break,
        }
    }
    command
}

/// The commands with code at or under `scope`.
fn commands_under<'a>(runtfile: &'a Runtfile, scope: &'a Command) -> Vec<&'a Command> {
    fn visit<'a>(runtfile: &'a Runtfile, command: &'a Command, found: &mut Vec<&'a Command>) {
        if command.has_code() && !command.path.is_empty() {
            found.push(command);
        }
        for &sub in &command.subcommands {
            visit(runtfile, runtfile.command(sub), found);
        }
    }
    let mut found = vec![];
    visit(runtfile, scope, &mut found);
    found
}

fn summary(command: &Command) -> &str {
    command.description.split("\n\n").next().unwrap_or_default()
}

/// Picks a command under `scope`, then asks for its arguments.
fn pick(runtfile: &Runtfile, scope: &Command) -> io::Result<Option<Vec<String>>> {
    let commands = commands_under(runtfile, scope);
    if commands.is_empty() {
        return Ok(None);
    }
    let mut select = Select::new("Command").filterable(true).filtering(true);
    for (i, command) in commands.iter().enumerate() {
        select = select.option(
            DemandOption::new(i)
                .label(&command.path)
                .description(summary(command)),
        );
    }
    let command = commands[select.run()?];
    let answers: Answers = command.args.iter().map(|spec| spec.default.clone()).collect();
    ask_all(command, answers, vec![], false)
        .and_then(|asked| match asked {
            Some((answers, extras)) => review(runtfile, command, answers, extras),
            None => Ok(None),
        })
}

/// Asks for the required arguments `args` left out, keeping the rest.
fn fill(
    runtfile: &Runtfile,
    command: &Command,
    answers: Answers,
    extras: Vec<String>,
) -> io::Result<Option<Vec<String>>> {
    match ask_all(command, answers, extras, true)? {
        Some((answers, extras)) => review(runtfile, command, answers, extras),
        None => Ok(None),
    }
}

/// One answer per declared argument: its value as typed, or `None` when it
/// has none. A flag that is on is `true`.
type Answers = Vec<Option<String>>;

/// What `args` already gives the command it names, read with every
/// argument optional: its answers, and any extra arguments after `--`.
fn given(
    runtfile: &Runtfile,
    cli: &ClapCommand,
    args: &[String],
) -> Option<(Command, Answers, Vec<String>)> {
    fn relaxed(command: ClapCommand) -> ClapCommand {
        command
            .mut_args(|arg| arg.required(false))
            .mut_subcommands(relaxed)
    }
    let matches = relaxed(cli.clone())
        .try_get_matches_from(std::iter::once("runt".to_string()).chain(args.iter().cloned()))
        .ok()?;
    let invocation = match_command(runtfile, &matches);
    let command = invocation.command;

    let mut answers = vec![];
    let mut positional_values = 0;
    for spec in &command.args {
        let values = invocation
            .values
            .iter()
            .find(|(name, _)| *name == spec.name)
            .map(|(_, values)| values.clone())
            .unwrap_or_default();
        if spec.kind == Kind::Positional {
            positional_values += values.len();
        }
        answers.push(match (values.is_empty(), spec.variadic) {
            (true, _) => None,
            (false, true) => Some(join_words(&values)),
            (false, false) => values.into_iter().next(),
        });
    }
    let extras = invocation.args.get(positional_values..).unwrap_or_default().to_vec();
    Some((command, answers, extras))
}

/// Asks for each argument, or with `only_missing`, for each required one
/// without an answer. For a command that declares nothing, asks for one
/// line of arguments. `None` when cancelled.
fn ask_all(
    command: &Command,
    mut answers: Answers,
    mut extras: Vec<String>,
    only_missing: bool,
) -> io::Result<Option<(Answers, Vec<String>)>> {
    if command.args.is_empty() {
        extras = ask_line(command, &extras)?;
        return Ok(Some((answers, extras)));
    }
    for i in 0..command.args.len() {
        let spec = &command.args[i];
        if only_missing && !(spec.required && answers[i].is_none()) {
            continue;
        }
        answers[i] = ask(spec, answers[i].clone())?;
        clear_after_gap(command, &mut answers, i);
    }
    Ok(Some((answers, extras)))
}

/// Positionals go in order, so once one is left empty, those after it
/// can't be given.
fn clear_after_gap(command: &Command, answers: &mut Answers, changed: usize) {
    let spec = &command.args[changed];
    if spec.kind == Kind::Positional && answers[changed].is_none() {
        for (later, answer) in command.args.iter().zip(answers.iter_mut()).skip(changed + 1) {
            if later.kind == Kind::Positional {
                *answer = None;
            }
        }
    }
}

/// Shows the command line, and runs it, changes an answer or cancels.
fn review(
    runtfile: &Runtfile,
    command: &Command,
    mut answers: Answers,
    mut extras: Vec<String>,
) -> io::Result<Option<Vec<String>>> {
    loop {
        let words = words_for(command, &answers, &extras);
        let mut about = format!("runt {}", join_words(&words));
        if !command.deps.is_empty() {
            let listed: Vec<String> = command
                .deps
                .iter()
                .filter_map(|dep| dep.target)
                .map(|target| deps::display_name(runtfile.command(target)).to_string())
                .collect();
            about.push_str(&format!("\nRuns first: {}", listed.join(", ")));
        }

        let mut select = Select::new("Ready")
            .description(&about)
            .option(DemandOption::new(RUN.to_string()).label("Run it"));
        if command.args.is_empty() {
            select = select.option(DemandOption::new("0".to_string()).label(&format!(
                "Change the arguments  ({})",
                if extras.is_empty() { "none".to_string() } else { join_words(&extras) }
            )));
        }
        for (i, spec) in command.args.iter().enumerate() {
            select = select.option(
                DemandOption::new(i.to_string())
                    .label(&format!("Change {}  ({})", spec.name, shown(spec, &answers[i]))),
            );
        }
        select = select.option(DemandOption::new(CANCEL.to_string()).label("Cancel"));

        match select.run()?.as_str() {
            RUN => return Ok(Some(words)),
            CANCEL => return Ok(None),
            index => {
                let i: usize = index.parse().unwrap_or_default();
                if command.args.is_empty() {
                    extras = ask_line(command, &extras)?;
                } else {
                    answers[i] = ask(&command.args[i], answers[i].clone())?;
                    clear_after_gap(command, &mut answers, i);
                }
            }
        }
    }
}

const RUN: &str = "run";
const CANCEL: &str = "cancel";

/// Asks for one argument, starting from its current answer.
fn ask(spec: &ArgSpec, current: Option<String>) -> io::Result<Option<String>> {
    let description = describe(spec);
    match (&spec.kind, &spec.constraint) {
        (Kind::Flag, _) => {
            let on = Confirm::new(&spec.name)
                .description(&description)
                .selected(current.is_some())
                .run()?;
            Ok(on.then(|| "true".to_string()))
        }
        (_, Constraint::Choices(choices)) if !spec.variadic => {
            let mut select = Select::new(&spec.name).description(&description);
            if !spec.required && spec.default.is_none() {
                select = select.option(
                    DemandOption::new(String::new())
                        .label("(none)")
                        .selected(current.is_none()),
                );
            }
            for choice in choices {
                select = select.option(
                    DemandOption::new(choice.clone())
                        .label(choice)
                        .selected(current.as_deref() == Some(choice.as_str())),
                );
            }
            let picked = select.run()?;
            Ok((!picked.is_empty()).then_some(picked))
        }
        _ => {
            let mut input = Input::new(&spec.name)
                .description(&description)
                .validator(Check {
                    constraint: spec.constraint.clone(),
                    required: spec.required,
                    variadic: spec.variadic,
                });
            if let Some(value) = &current {
                input = input.default_value(value.clone());
            } else if !spec.required {
                input = input.placeholder("leave empty to skip");
            }
            let value = input.run()?;
            let value = value.trim();
            Ok((!value.is_empty()).then(|| value.to_string()))
        }
    }
}

/// Asks for the arguments of a command that declares none.
fn ask_line(command: &Command, current: &[String]) -> io::Result<Vec<String>> {
    let mut input = Input::new("Arguments")
        .description("Anything to pass to the script, as you'd type it. Leave empty for none.")
        .prompt(&format!("runt {} ", command.path))
        .validator(Check {
            constraint: Constraint::Any,
            required: false,
            variadic: true,
        });
    if !current.is_empty() {
        input = input.default_value(join_words(current));
    }
    let line = input.run()?;
    Ok(split_plain(&line).unwrap_or_default())
}

/// The help text of an argument, and what kind of value it takes.
fn describe(spec: &ArgSpec) -> String {
    let mut kind = match (&spec.kind, &spec.constraint) {
        (Kind::Flag, _) => "yes or no".to_string(),
        _ if spec.variadic => "one or more values, separated by spaces".to_string(),
        (_, Constraint::Int) => "a whole number".to_string(),
        (_, Constraint::Number) => "a number".to_string(),
        (_, Constraint::Choices(_)) => "one of the choices".to_string(),
        _ => "text".to_string(),
    };
    if spec.kind != Kind::Flag {
        kind.push_str(if spec.required { ", required" } else { ", optional" });
    }
    if spec.help.is_empty() {
        format!("({kind})")
    } else {
        format!("{} ({kind})", spec.help)
    }
}

fn shown(spec: &ArgSpec, answer: &Option<String>) -> String {
    match (spec.kind == Kind::Flag, answer) {
        (true, Some(_)) => "yes".to_string(),
        (true, None) => "no".to_string(),
        (false, Some(value)) => value.clone(),
        (false, None) => "not set".to_string(),
    }
}

/// Checks a typed value against its argument as it is typed.
struct Check {
    constraint: Constraint,
    required: bool,
    variadic: bool,
}

impl InputValidator for Check {
    fn check(&self, input: &str) -> Result<(), String> {
        let input = input.trim();
        if input.is_empty() {
            return if self.required {
                Err("This one is required.".to_string())
            } else {
                Ok(())
            };
        }
        let values = if self.variadic {
            split_plain(input).map_err(|reason| format!("Can't read that: {reason}."))?
        } else {
            vec![input.to_string()]
        };
        for value in values {
            self.constraint.check(&value).map_err(|reason| format!("{reason}."))?;
        }
        Ok(())
    }
}

/// The command line for a command and its answers: what would be typed
/// after `runt`. Values that are only the default are left out, where
/// leaving them out changes nothing.
pub fn words_for(command: &Command, answers: &Answers, extras: &[String]) -> Vec<String> {
    let mut words: Vec<String> = command.path.split_whitespace().map(String::from).collect();

    let mut positionals: Vec<(&ArgSpec, &String)> = vec![];
    for (spec, answer) in command.args.iter().zip(answers) {
        match (spec.kind == Kind::Positional, answer) {
            (true, Some(value)) => positionals.push((spec, value)),
            (true, None) => break,
            _ => {}
        }
    }
    // A positional at its default can go only when nothing comes after it.
    while let Some((spec, value)) = positionals.last() {
        if spec.default.as_ref() == Some(*value) {
            positionals.pop();
        } else {
            break;
        }
    }
    for (spec, value) in positionals {
        if spec.variadic {
            words.extend(split_plain(value).unwrap_or_default());
        } else {
            words.push(value.clone());
        }
    }

    for (spec, answer) in command.args.iter().zip(answers) {
        let Some(value) = answer else { continue };
        match spec.kind {
            Kind::Positional => {}
            Kind::Flag => words.push(format!("--{}", spec.name)),
            Kind::Option if spec.default.as_ref() == Some(value) => {}
            Kind::Option => words.push(format!("--{}={value}", spec.name)),
        }
    }

    if !extras.is_empty() {
        // For a command that declares arguments, extras only reach the
        // script after `--`; for one that declares none, `--` keeps even
        // `--help` going to the script.
        words.push("--".to_string());
        words.extend(extras.iter().cloned());
    }
    words
}
