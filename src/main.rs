use runt::compile::{
    build_cli_from_runtfile, match_command, runt_options, styles, COMPLETIONS_OPTION,
    FILE_OPTION,
};
use runt::completions::{self, COMPLETE_COMMAND, SHELLS};
use runt::eval;
use runt::locate::{self, Location};
use runt::parser::parse;
use runt::runtfile::{ABOUT, DEFAULT_LANG, VERSION};

use std::env;
use std::fs;
use std::path::Path;
use std::process::ExitCode;

use anyhow::{bail, Context, Result};

use clap::error::ErrorKind;
use clap::Command as ClapCommand;

fn main() -> ExitCode {
    match start() {
        Ok(code) => code,
        Err(error) => {
            // Styled like clap's own errors, and plain when stderr isn't a
            // terminal or NO_COLOR is set.
            let style = styles();
            let label = style.get_error();
            anstream::eprintln!("{label}error:{label:#} {error:#}");
            ExitCode::FAILURE
        }
    }
}

fn start() -> Result<ExitCode> {
    let mut args: Vec<String> = env::args().skip(1).collect();

    // The completion scripts call `runt __complete <shell> -- <words>`.
    if args.first().map(String::as_str) == Some(COMPLETE_COMMAND) {
        print_candidates(&args[1..]);
        return Ok(ExitCode::SUCCESS);
    }

    // These two are read before anything else, because the command line
    // can't be understood until the Runtfile has been found and read.
    if let Some(shell) = leading_option(&mut args, COMPLETIONS_OPTION)? {
        return print_completions(&shell);
    }
    let location = match leading_option(&mut args, FILE_OPTION)? {
        Some(path) => Some(locate::at(Path::new(&path))?),
        None => locate::find_upwards(&env::current_dir()?)?,
    };

    match location {
        Some(location) => run(&location, args),
        None => without_a_runtfile(args),
    }
}

/// Takes `--name value` or `--name=value` off the front of `args`.
fn leading_option(args: &mut Vec<String>, name: &str) -> Result<Option<String>> {
    let flag = format!("--{name}");
    let Some(first) = args.first() else {
        return Ok(None);
    };
    if let Some(value) = first.strip_prefix(&format!("{flag}=")) {
        let value = value.to_string();
        args.remove(0);
        return Ok(Some(value));
    }
    if *first == flag {
        if args.len() < 2 {
            bail!("`{flag}` needs a value.");
        }
        let value = args.remove(1);
        args.remove(0);
        return Ok(Some(value));
    }
    Ok(None)
}

fn run(location: &Location, args: Vec<String>) -> Result<ExitCode> {
    let source = fs::read_to_string(&location.file)
        .with_context(|| format!("Couldn't read `{}`.", location.file.display()))?;
    let runtfile = parse(&source)?;
    let cli = build_cli_from_runtfile(&runtfile);
    let matches = cli.get_matches_from(std::iter::once("runt".to_string()).chain(args));

    // Reaching here with either of these set means it wasn't the first
    // argument, so it wasn't acted on before the Runtfile was read.
    if matches.get_one::<String>(FILE_OPTION).is_some() {
        bail!("`--{FILE_OPTION}` has to be the first argument: runt --{FILE_OPTION} <PATH> <COMMAND>");
    }
    if let Some(shell) = matches.get_one::<String>(COMPLETIONS_OPTION) {
        return print_completions(shell);
    }

    let invocation = match_command(&runtfile, &matches);
    let cmd = &invocation.command;
    if cmd.code.is_empty() {
        bail!("The command `{}` has no code block to run.", cmd.name);
    }
    let interpreter = runtfile.interpreter_for(cmd)?;
    let lang = cmd.lang.as_deref().unwrap_or(DEFAULT_LANG);
    let status = eval::run(&interpreter, lang, &cmd.code, &invocation, location)?;
    // A script killed by a signal has no exit code; report it as a failure.
    let code = status.code().unwrap_or(1);
    Ok(ExitCode::from(u8::try_from(code).unwrap_or(1)))
}

/// The command line runt has when there is no Runtfile to add commands.
fn bare_cli() -> ClapCommand {
    let warning = format!(
        "{ABOUT}\n👷 A Runtfile wasn't detected in this directory or any above it. No commands loaded."
    );
    ClapCommand::new("runt")
        .version(VERSION)
        .styles(styles())
        .about(warning)
        .args(runt_options())
}

fn without_a_runtfile(args: Vec<String>) -> Result<ExitCode> {
    let mut cli = bare_cli();
    // `runt --version` and `runt --help` work anywhere, and so does bare
    // `runt`. Asking for a command is an error: there are none to run.
    let asked = args.join(" ");
    if let Err(error) = cli
        .clone()
        .try_get_matches_from(std::iter::once("runt".to_string()).chain(args))
    {
        match error.kind() {
            ErrorKind::DisplayVersion => error.exit(),
            ErrorKind::DisplayHelp => {}
            _ => bail!(
                "A Runtfile wasn't detected in this directory or any above it, \
                 so `runt {asked}` has nothing to run.\n\
                 runt looks for a file named `Runtfile` or `Runtfile.md`, \
                 or takes one with `runt --file <PATH>`."
            ),
        }
    }
    cli.print_help()?;
    Ok(ExitCode::SUCCESS)
}

fn print_completions(shell: &str) -> Result<ExitCode> {
    match completions::script(shell) {
        Some(script) => {
            print!("{script}");
            Ok(ExitCode::SUCCESS)
        }
        None => bail!(
            "There are no completions for `{shell}`. Choose one of: {}.",
            SHELLS.join(", ")
        ),
    }
}

/// Answers a completion script: `<shell> -- <words typed after runt>`.
///
/// This runs while someone is typing, so it never reports an error: when
/// anything is wrong it prints nothing, and the shell offers file names.
fn print_candidates(args: &[String]) {
    let Some((shell, rest)) = args.split_first() else {
        return;
    };
    let mut words: Vec<String> = rest.iter().skip_while(|arg| *arg != "--").skip(1).cloned().collect();

    // Honour a leading `--file`, as a real run would. The words are left as
    // they are apart from that, so the option itself can be completed too.
    let mut leading = words.clone();
    let file = leading_option(&mut leading, FILE_OPTION).ok().flatten();
    let completing_past_file = file.is_some() && !leading.is_empty();
    let location = match &file {
        Some(path) if completing_past_file => locate::at(Path::new(path)).ok(),
        _ => env::current_dir()
            .ok()
            .and_then(|dir| locate::find_upwards(&dir).ok().flatten()),
    };
    if completing_past_file {
        words = leading;
    }

    let cli = location
        .and_then(|location| fs::read_to_string(location.file).ok())
        .and_then(|source| parse(&source).ok())
        .map(|runtfile| build_cli_from_runtfile(&runtfile))
        .unwrap_or_else(bare_cli);

    for candidate in completions::complete(&cli, &words) {
        println!("{}", candidate.render(shell));
    }
}

#[cfg(test)]
mod tests {
    use crate::parse;
    use runt::compile;

    use dedent_macro::dedent;
    #[test]
    fn parses_markdown_command() {
        let runtfile = parse(dedent!(
            "
            # Chocolate

            ## Rain

            Some stay high while others feel the pain

            ```sh
            echo chocolate rain
            ```
        "
        ))
        .unwrap();

        // Test that we parse it correctly
        println!("{:?}", runtfile);
        assert_eq!(runtfile.root_command().name, "chocolate".to_string());
        let command = runtfile.find_command_by_name("rain");
        assert!(command.is_some());
        let command = command.unwrap();
        assert_eq!(command.lang.as_deref(), Some("sh"));

        // Test that we generate the correct CLI
        let cli = compile::build_cli_from_runtfile(&runtfile);
        assert_eq!(cli.get_name(), "chocolate".to_string());

        let subcommand = cli.find_subcommand("rain");
        assert!(subcommand.is_some());
        let subcommand = subcommand.unwrap();

        let about = subcommand.get_about();
        assert!(about.is_some());
        let about = about.unwrap();
        assert!(about.to_string().contains("feel the pain"));
    }
}
