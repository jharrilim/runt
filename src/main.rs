use runt::compile::{
    build_cli_from_runtfile, match_command, runt_options, styles, COMPLETIONS_OPTION,
    FILE_OPTION, INTERACTIVE_OPTION, INTERACTIVE_SHORT, MCP_OPTION,
};
use runt::completions::{self, COMPLETE_COMMAND, SHELLS};
use runt::deps;
use runt::interactive::{self, Outcome};
use runt::eval::{self, SpawnFailure};
use runt::locate::{self, Location};
use runt::mcp;
use runt::parser::parse;
use runt::runtfile::{ABOUT, VERSION};

use std::env;
use std::fs;
use std::path::Path;
use std::process::ExitCode;

use anyhow::{bail, Context, Result};

use clap::builder::StyledStr;
use clap::error::{ContextKind, ContextValue, ErrorKind};
use clap::Command as ClapCommand;

fn main() -> ExitCode {
    match start() {
        Ok(code) => code,
        Err(error) => {
            // Styled like clap's own errors, and plain when stderr isn't a
            // terminal or NO_COLOR is set.
            let style = styles();
            let label = style.get_error();
            anstream::eprintln!("{label}error:{label:#} {error}");
            for cause in error.chain().skip(1) {
                anstream::eprintln!("  caused by: {cause}");
            }
            // An interpreter that can't be started is reported the way a
            // shell would; everything else is a plain failure.
            let code = error
                .chain()
                .find_map(|cause| cause.downcast_ref::<SpawnFailure>())
                .map_or(1, SpawnFailure::exit_code);
            ExitCode::from(code)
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
    let file = leading_option(&mut args, FILE_OPTION)?;

    // `runt --mcp` serves the Runtfile to agents instead of running from it.
    if args.first().map(String::as_str) == Some(&format!("--{MCP_OPTION}")) {
        if args.len() > 1 {
            bail!("`--{MCP_OPTION}` takes nothing after it: runt [--{FILE_OPTION} <PATH>] --{MCP_OPTION}");
        }
        let source = match &file {
            Some(path) => mcp::Source::File(locate::at(Path::new(path))?),
            None => mcp::Source::Search(env::current_dir()?),
        };
        return mcp::serve(source);
    }

    // `runt -i` asks for the command and its arguments.
    let interactive = matches!(
        args.first().map(String::as_str),
        Some(first) if first == format!("-{INTERACTIVE_SHORT}") || first == format!("--{INTERACTIVE_OPTION}")
    );
    if interactive {
        args.remove(0);
        if !interactive::available() {
            bail!(
                "Interactive mode needs a terminal to ask questions in. \
                 Give the command and its arguments instead: runt <COMMAND> [ARGS]..."
            );
        }
    }

    let location = match file {
        Some(path) => Some(locate::at(Path::new(&path))?),
        None => locate::find_upwards(&env::current_dir()?)?,
    };

    match location {
        Some(location) => run(&location, args, interactive),
        None if interactive => bail!(
            "A Runtfile wasn't detected in this directory or any above it, \
             so there are no commands to pick from."
        ),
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

fn run(location: &Location, mut args: Vec<String>, interactive: bool) -> Result<ExitCode> {
    let source = fs::read_to_string(&location.file)
        .with_context(|| format!("Couldn't read the Runtfile `{}`", location.file.display()))?;
    let runtfile = parse(&source)?;
    let cli = build_cli_from_runtfile(&runtfile);
    // Dependencies with fixed arguments are checked whatever is run, like
    // the rest of the Runtfile.
    deps::check_literal(&runtfile, &cli)?;

    if interactive {
        match interactive::start(&runtfile, &cli, &args)? {
            Outcome::Unchanged => {}
            Outcome::Run(words) => {
                let style = styles();
                let literal = style.get_literal();
                anstream::eprintln!("{literal}→ runt {}{literal:#}", deps::join_words(&words));
                args = words;
            }
            Outcome::Cancelled => return Ok(ExitCode::from(130)),
        }
    }
    let matches = match cli
        .clone()
        .try_get_matches_from(std::iter::once("runt".to_string()).chain(args.clone()))
    {
        Ok(matches) => matches,
        Err(mut error) => {
            // In a terminal, point out that runt can ask for what's missing.
            if error.kind() == ErrorKind::MissingRequiredArgument && interactive::available() {
                let styles = styles();
                let literal = styles.get_literal();
                let tip = format!(
                    "to be asked for it instead, run '{literal}runt -{INTERACTIVE_SHORT} {}{literal:#}'",
                    deps::join_words(&args)
                );
                error.insert(
                    ContextKind::Suggested,
                    ContextValue::StyledStrs(vec![StyledStr::from(tip)]),
                );
            }
            error.exit()
        }
    };

    // Reaching here with either of these set means it wasn't the first
    // argument, so it wasn't acted on before the Runtfile was read.
    if matches.get_one::<String>(FILE_OPTION).is_some() {
        bail!("`--{FILE_OPTION}` has to be the first argument: runt --{FILE_OPTION} <PATH> <COMMAND>");
    }
    if let Some(shell) = matches.get_one::<String>(COMPLETIONS_OPTION) {
        return print_completions(shell);
    }
    if matches.get_flag(MCP_OPTION) {
        bail!("`--{MCP_OPTION}` has to come first: runt [--{FILE_OPTION} <PATH>] --{MCP_OPTION}");
    }
    if matches.get_flag(INTERACTIVE_OPTION) {
        bail!(
            "`-{INTERACTIVE_SHORT}` has to come before the command: \
             runt [--{FILE_OPTION} <PATH>] -{INTERACTIVE_SHORT} [COMMAND]"
        );
    }

    let invocation = match_command(&runtfile, &matches);
    if !invocation.command.has_code() {
        bail!("The command `{}` has no code block to run", invocation.command.name);
    }

    // Work out everything that will run, dependencies first, and how to run
    // each block, before running any of it. A mistake anywhere is reported
    // before anything has had effects.
    let plan = deps::plan(&runtfile, &cli, args, invocation)?;
    let mut steps = vec![];
    for step in &plan {
        let invocation = &step.invocation;
        let cmd = &invocation.command;
        for block in &cmd.blocks {
            steps.push((runtfile.interpreter_for(cmd, block)?, block, invocation));
        }
    }

    // Ctrl-C reaches the script as well as runt. Staying alive until the
    // script has dealt with it lets runt report how it ended and clean up.
    stay_alive_on_interrupt();

    // Blocks run in order, stopping at the first one that fails.
    for (interpreter, block, invocation) in steps {
        let status = eval::run(&interpreter, block.language(), &block.code, invocation, location, None)?;
        let code = eval::exit_code(status);
        if code != 0 {
            return Ok(ExitCode::from(code));
        }
    }
    Ok(ExitCode::SUCCESS)
}

/// Makes runt outlive Ctrl-C instead of dying alongside the script.
///
/// This installs a handler that does nothing, rather than ignoring the
/// signal: an ignored signal stays ignored in the script runt starts, which
/// must still be interruptible, while a handler is reset when it starts.
#[cfg(unix)]
fn stay_alive_on_interrupt() {
    extern "C" fn do_nothing(_signal: libc::c_int) {}
    let handler = do_nothing as extern "C" fn(libc::c_int) as libc::sighandler_t;
    // SAFETY: the handler is a plain function that touches no state, which
    // is always safe to run from a signal.
    unsafe {
        libc::signal(libc::SIGINT, handler);
    }
}

#[cfg(not(unix))]
fn stay_alive_on_interrupt() {}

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
    let asked = args.join(" ");
    match cli
        .clone()
        .try_get_matches_from(std::iter::once("runt".to_string()).chain(args))
    {
        // Bare `runt`. A command is needed and there are none, so this is
        // the same outcome as leaving the command off when there is a
        // Runtfile: help on stderr and a usage-error status.
        Ok(_) => {
            anstream::eprintln!("{}", cli.render_help().ansi());
            Ok(ExitCode::from(2))
        }
        Err(error) => match error.kind() {
            // `--help` and `--version` work anywhere.
            ErrorKind::DisplayVersion | ErrorKind::DisplayHelp => error.exit(),
            // Asking for a command is an error: there are none to run.
            _ => bail!(
                "A Runtfile wasn't detected in this directory or any above it, \
                 so `runt {asked}` has nothing to run.\n\
                 runt looks for a file named `Runtfile` or `Runtfile.md`, \
                 or takes one with `runt --file <PATH>`."
            ),
        },
    }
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
        assert_eq!(command.blocks[0].lang.as_deref(), Some("sh"));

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
