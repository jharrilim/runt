use crate::runtfile::{Command, Runtfile, VERSION};
use clap::{Arg, ArgMatches, Command as ClapCommand};

/// The id of the positional that collects a script's arguments.
const SCRIPT_ARGS: &str = "args";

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

    if cmd.code.is_empty() {
        // Nothing to run here, so this is only a group: ask for a subcommand
        // and show help when there isn't one.
        command = command
            .subcommand_required(true)
            .arg_required_else_help(true);
    } else {
        command = command.arg(
            Arg::new(SCRIPT_ARGS)
                .value_name("ARGS")
                .num_args(0..)
                .trailing_var_arg(true)
                .allow_hyphen_values(true)
                .help("Arguments passed to the script"),
        );
    }

    for subcommand_index in cmd.subcommands.iter() {
        let subcommand = runtfile.command(*subcommand_index);
        command = command.subcommand(build_command(runtfile, subcommand, &subcommand.name));
    }
    command
}

/// Finds the command the user asked for, and the arguments to pass to it.
///
/// The root command is the Runtfile itself (its title is the first heading),
/// so the top-level matches belong to it whatever it is called.
pub fn match_command(runtfile: &Runtfile, matches: &ArgMatches) -> (Command, Vec<String>) {
    resolve(runtfile, matches, runtfile.root_command())
}

/// `matches` are the matches for `cmd` itself. Descends into whichever
/// subcommand was used, and stops at the deepest one.
fn resolve(runtfile: &Runtfile, matches: &ArgMatches, cmd: &Command) -> (Command, Vec<String>) {
    for subcommand_index in cmd.subcommands.iter() {
        let subcommand = runtfile.command(*subcommand_index);
        if let Some(sub_matches) = matches.subcommand_matches(subcommand.name.as_str()) {
            return resolve(runtfile, sub_matches, subcommand);
        }
    }
    let args = matches
        .try_get_many::<String>(SCRIPT_ARGS)
        .ok()
        .flatten()
        .map(|args| args.cloned().collect())
        .unwrap_or_default();
    (cmd.clone(), args)
}
