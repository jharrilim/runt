use crate::runtfile::{Command, Runtfile};
use clap::{Arg, ArgMatches, Command as ClapCommand};

pub fn build_cli_from_runtfile(runtfile: &Runtfile) -> ClapCommand {
    let root_cmd = runtfile.root_command();
    let mut cli = ClapCommand::new(root_cmd.name.clone()).about(root_cmd.description.clone());
    cli = cli.name(root_cmd.name.clone());

    for c in root_cmd.subcommands.iter() {
        cli = cli.subcommand(build_command(runtfile, runtfile.command(*c)));
    }
    cli
}

fn build_command(runtfile: &Runtfile, cmd: &Command) -> ClapCommand {
    let mut subcommand = ClapCommand::new(cmd.name.clone()).about(cmd.description.clone());
    if !cmd.code.is_empty() {
        subcommand = subcommand
            .arg(Arg::new("--").help("Arguments coming after this are passed to the script."));
    }

    for subcommand_index in cmd.subcommands.iter() {
        subcommand =
            subcommand.subcommand(build_command(runtfile, runtfile.command(*subcommand_index)));
    }
    subcommand
}

/// Finds the command the user asked for, and the argument to pass to it.
///
/// The root command is the Runtfile itself (its title is the first heading),
/// so the top-level matches belong to it whatever it is called.
pub fn match_command(runtfile: &Runtfile, matches: &ArgMatches) -> (Command, Option<String>) {
    resolve(runtfile, matches, runtfile.root_command())
}

/// `matches` are the matches for `cmd` itself. Descends into whichever
/// subcommand was used, and stops at the deepest one.
fn resolve(runtfile: &Runtfile, matches: &ArgMatches, cmd: &Command) -> (Command, Option<String>) {
    for subcommand_index in cmd.subcommands.iter() {
        let subcommand = runtfile.command(*subcommand_index);
        if let Some(sub_matches) = matches.subcommand_matches(subcommand.name.as_str()) {
            return resolve(runtfile, sub_matches, subcommand);
        }
    }
    (
        cmd.clone(),
        matches.try_get_one::<String>("--").ok().flatten().cloned(),
    )
}
