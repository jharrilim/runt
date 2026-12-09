use crate::args::{ArgSpec, Constraint, Kind};
use crate::completions::SHELLS;
use crate::runtfile::{Command, Runtfile, VERSION};
use clap::builder::styling::{AnsiColor, Effects, Styles};
use clap::builder::{PossibleValuesParser, StyledStr};
use clap::{Arg, ArgAction, ArgMatches, Command as ClapCommand};

/// The id of the positional that collects arguments runt doesn't interpret:
/// everything, for a command that declares none, and whatever follows `--`
/// for a command that does. Declared arguments can't clash with it, because
/// their ids never start with an underscore.
const PASSTHROUGH: &str = "__passthrough";

/// Options that belong to runt itself, on the top-level command only. They
/// are acted on before the Runtfile is read, when they come first.
pub const FILE_OPTION: &str = "file";
pub const COMPLETIONS_OPTION: &str = "completions";
pub const MCP_OPTION: &str = "mcp";
pub const INTERACTIVE_OPTION: &str = "interactive";
pub const INTERACTIVE_SHORT: char = 'i';

/// The colours of help and usage errors, when the terminal supports them.
/// They follow the logo: orange-yellow headings and the prompt's green.
pub fn styles() -> Styles {
    Styles::styled()
        .header(AnsiColor::Yellow.on_default().effects(Effects::BOLD))
        .usage(AnsiColor::Yellow.on_default().effects(Effects::BOLD))
        .literal(AnsiColor::Green.on_default().effects(Effects::BOLD))
        .placeholder(AnsiColor::Cyan.on_default())
        .error(AnsiColor::Red.on_default().effects(Effects::BOLD))
        .valid(AnsiColor::Green.on_default())
        .invalid(AnsiColor::Yellow.on_default())
}

/// runt's own options, for the top-level command.
pub fn runt_options() -> [Arg; 4] {
    [
        Arg::new(FILE_OPTION)
            .long(FILE_OPTION)
            .value_name("PATH")
            .help("Use this Runtfile; must come first"),
        Arg::new(COMPLETIONS_OPTION)
            .long(COMPLETIONS_OPTION)
            .value_name("SHELL")
            .value_parser(PossibleValuesParser::new(SHELLS))
            .hide_possible_values(true)
            .help("Print completions for bash, zsh or fish"),
        Arg::new(MCP_OPTION)
            .long(MCP_OPTION)
            .action(ArgAction::SetTrue)
            .help("Serve the commands to agents over MCP"),
        Arg::new(INTERACTIVE_OPTION)
            .short(INTERACTIVE_SHORT)
            .long(INTERACTIVE_OPTION)
            .action(ArgAction::SetTrue)
            .help("Pick a command and answer its arguments"),
    ]
}

/// A command to run, with what the command line gave it.
#[derive(Debug, Clone, PartialEq)]
pub struct Invocation {
    pub command: Command,
    /// The script's arguments: declared positionals in order, then anything
    /// passed through.
    pub args: Vec<String>,
    /// Declared arguments that have a value, as `runt_<name>` variables.
    pub env: Vec<(String, String)>,
    /// Declared arguments without a value. These are removed from the
    /// script's environment, so one inherited from the shell can't pose as
    /// an argument.
    pub unset: Vec<String>,
    /// Each declared argument's values by name, for passing on to
    /// dependencies. A flag that was passed has the value `true`.
    pub values: Vec<(String, Vec<String>)>,
}

pub fn build_cli_from_runtfile(runtfile: &Runtfile) -> ClapCommand {
    let root_cmd = runtfile.root_command();
    // A Runtfile without a title still needs a name for its CLI.
    let name = if root_cmd.name.is_empty() {
        "runt"
    } else {
        root_cmd.name.as_str()
    };
    build_command(runtfile, root_cmd, name)
        // `--version` reports runt's version, under runt's name rather than
        // the Runtfile's title.
        .display_name("runt")
        .version(VERSION)
        .styles(styles())
        .args(runt_options())
}

fn build_command(runtfile: &Runtfile, cmd: &Command, name: &str) -> ClapCommand {
    let mut command = ClapCommand::new(name.to_string());

    // The first paragraph is the summary shown in command lists and `-h`;
    // `--help` shows the whole description.
    if let Some(summary) = cmd.description.split("\n\n").next().filter(|s| !s.is_empty()) {
        command = command.about(summary.to_string());
    }
    if cmd.description.contains("\n\n") {
        command = command.long_about(cmd.description.clone());
    }

    if !cmd.deps.is_empty() {
        command = with_dependencies(runtfile, cmd, command);
    }

    if !cmd.has_code() {
        // Nothing to run here, so this is only a group: ask for a subcommand
        // and show help when there isn't one.
        command = command
            .subcommand_required(true)
            .arg_required_else_help(true);
    } else if cmd.args.is_empty() {
        // No declared arguments: hand everything to the script untouched.
        command = command.arg(
            Arg::new(PASSTHROUGH)
                .value_name("ARGS")
                .num_args(0..)
                .trailing_var_arg(true)
                .allow_hyphen_values(true)
                .help("Arguments passed to the script"),
        );
    } else {
        for spec in &cmd.args {
            command = command.arg(build_arg(spec));
        }
        command = command.arg(
            Arg::new(PASSTHROUGH)
                .value_name("ARGS")
                .num_args(0..)
                .last(true)
                .allow_hyphen_values(true)
                .help("Extra arguments passed to the script as they are"),
        );
    }

    if !cmd.subcommands.is_empty() && !cmd.args.is_empty() {
        // Using a subcommand means this command's own arguments aren't needed.
        command = command.subcommand_negates_reqs(true);
    }
    for subcommand_index in cmd.subcommands.iter() {
        let subcommand = runtfile.command(*subcommand_index);
        command = command.subcommand(build_command(runtfile, subcommand, &subcommand.name));
    }
    command
}

/// Lists a command's dependencies in its help, between its description
/// and its usage.
fn with_dependencies(runtfile: &Runtfile, cmd: &Command, command: ClapCommand) -> ClapCommand {
    let styles = styles();
    let header = styles.get_header();
    let literal = styles.get_literal();
    let placeholder = styles.get_placeholder();

    let listed: Vec<String> = cmd
        .deps
        .iter()
        .map(|dep| {
            let target = dep.target.map(|target| runtfile.command(target));
            let name = match target {
                Some(target) if !target.path.is_empty() => target.path.as_str(),
                _ => "runt",
            };
            let mut shown = format!("{literal}{name}{literal:#}");
            if !dep.written.is_empty() {
                shown.push_str(&format!(" {placeholder}{}{placeholder:#}", dep.written));
            }
            shown
        })
        .collect();
    let line = format!("{header}Depends on:{header:#} {}", listed.join(", "));

    // The line goes in through `before_help` rather than straight into the
    // template, so braces in it aren't read as template tags.
    let template = if cmd.description.is_empty() {
        "{before-help}{usage-heading} {usage}\n\n{all-args}{after-help}"
    } else {
        "{about-with-newline}\n{before-help}{usage-heading} {usage}\n\n{all-args}{after-help}"
    };
    command
        .before_help(StyledStr::from(line))
        .help_template(template)
}

fn build_arg(spec: &ArgSpec) -> Arg {
    let mut arg = Arg::new(spec.id());
    if !spec.help.is_empty() {
        arg = arg.help(spec.help.clone());
    }

    match spec.kind {
        Kind::Flag => {
            arg = arg.long(spec.name.clone()).action(ArgAction::SetTrue);
            if let Some(short) = spec.short {
                arg = arg.short(short);
            }
            return arg;
        }
        Kind::Option => {
            arg = arg
                .long(spec.name.clone())
                .value_name(spec.value_name.clone().unwrap_or_else(|| spec.name.clone()))
                .num_args(1);
            if let Some(short) = spec.short {
                arg = arg.short(short);
            }
        }
        Kind::Positional => {
            arg = arg.value_name(spec.name.clone()).required(spec.required);
            arg = if spec.variadic {
                arg.num_args(1..)
            } else {
                arg.num_args(1)
            };
        }
    }

    // Values are checked but handed on as typed, so every parser yields the
    // original string.
    arg = match &spec.constraint {
        Constraint::Any => arg,
        Constraint::Choices(choices) => arg.value_parser(PossibleValuesParser::new(choices.clone())),
        constraint @ (Constraint::Int | Constraint::Number) => {
            let constraint = constraint.clone();
            arg.allow_negative_numbers(true)
                .value_parser(move |value: &str| constraint.check(value).map(|()| value.to_string()))
        }
    };
    if let Some(default) = &spec.default {
        arg = arg.default_value(default.clone());
    }
    arg
}

/// Finds the command the user asked for, and what to pass to it.
///
/// The root command is the Runtfile itself (its title is the first heading),
/// so the top-level matches belong to it whatever it is called.
pub fn match_command(runtfile: &Runtfile, matches: &ArgMatches) -> Invocation {
    resolve(runtfile, matches, runtfile.root_command())
}

/// `matches` are the matches for `cmd` itself. Descends into whichever
/// subcommand was used, and stops at the deepest one.
fn resolve(runtfile: &Runtfile, matches: &ArgMatches, cmd: &Command) -> Invocation {
    for subcommand_index in cmd.subcommands.iter() {
        let subcommand = runtfile.command(*subcommand_index);
        if let Some(sub_matches) = matches.subcommand_matches(subcommand.name.as_str()) {
            return resolve(runtfile, sub_matches, subcommand);
        }
    }

    let mut invocation = Invocation {
        command: cmd.clone(),
        args: vec![],
        env: vec![],
        unset: vec![],
        values: vec![],
    };

    for spec in &cmd.args {
        let id = spec.id();
        let values: Vec<String> = match spec.kind {
            Kind::Flag if matches.get_flag(&id) => vec!["true".to_string()],
            Kind::Flag => vec![],
            _ => matches
                .get_many::<String>(&id)
                .map(|values| values.cloned().collect())
                .unwrap_or_default(),
        };

        invocation.values.push((spec.name.clone(), values.clone()));
        if values.is_empty() {
            invocation.unset.push(spec.env_name());
            continue;
        }
        // One value per line is the closest an environment variable gets to
        // a list; scripts that need the exact values read their arguments.
        invocation.env.push((spec.env_name(), values.join("\n")));
        if spec.kind == Kind::Positional {
            invocation.args.extend(values);
        }
    }

    if let Some(values) = matches.try_get_many::<String>(PASSTHROUGH).ok().flatten() {
        invocation.args.extend(values.cloned());
    }
    invocation
}
