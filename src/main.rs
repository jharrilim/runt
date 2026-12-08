use runt::compile::{build_cli_from_runtfile, match_command};
use runt::eval;
use runt::parser::parse;
use runt::runtfile::{ABOUT, DEFAULT_LANG, VERSION};

use std::fs::File;
use std::io::{self, Read};
use std::process::ExitCode;

use anyhow::{bail, Result};

use clap::error::ErrorKind;
use clap::Command as ClapCommand;

fn read_runtfile() -> io::Result<String> {
    let mut file = File::open("Runtfile")
        .or_else(|_| File::open("Runtfile.md"))?;
    let mut contents = String::new();
    file.read_to_string(&mut contents)?;
    Ok(contents)
}

pub(crate) fn run(runtfile_source: Option<String>) -> Result<ExitCode> {
    if let Some(runtfile) = runtfile_source {
        let runtfile = parse(&runtfile)?;
        let cli = build_cli_from_runtfile(&runtfile);
        let matches = cli.get_matches();
        let invocation = match_command(&runtfile, &matches);
        let cmd = &invocation.command;
        if cmd.code.is_empty() {
            bail!("The command `{}` has no code block to run.", cmd.name);
        }
        let interpreter = runtfile.interpreter_for(cmd)?;
        let lang = cmd.lang.as_deref().unwrap_or(DEFAULT_LANG);
        let status = eval::run(&interpreter, lang, &cmd.code, &invocation)?;
        // A script killed by a signal has no exit code; report it as a failure.
        let code = status.code().unwrap_or(1);
        Ok(ExitCode::from(u8::try_from(code).unwrap_or(1)))
    } else {
        let warning = format!(
            "{}\n👷 A Runtfile wasn't detected in the current directory. No commands loaded.",
            ABOUT
        );
        let mut cli = ClapCommand::new("runt").version(VERSION).about(warning);
        // `runt --version` and `runt --help` work anywhere, and so does bare
        // `runt`. Asking for a command is an error: there are none to run.
        if let Err(error) = cli.clone().try_get_matches() {
            match error.kind() {
                ErrorKind::DisplayVersion => error.exit(),
                ErrorKind::DisplayHelp => {}
                _ => {
                    let asked: Vec<String> = std::env::args().skip(1).collect();
                    bail!(
                        "A Runtfile wasn't detected in the current directory, \
                         so `runt {}` has nothing to run.\n\
                         runt looks for a file named `Runtfile` or `Runtfile.md` \
                         in the directory it is run from.",
                        asked.join(" ")
                    );
                }
            }
        }
        cli.print_help()?;
        Ok(ExitCode::SUCCESS)
    }
}

fn main() -> Result<ExitCode> {
    run(read_runtfile().ok())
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
