use std::io::Write;
use std::process::{Command, ExitStatus};

use anyhow::{Context, Result};

use crate::compile::Invocation;
use crate::locate::Location;
use crate::runtfile::extension;

/// Runs `code` with the given interpreter.
///
/// The code is written to a temporary file which is passed to the
/// interpreter as its last argument, followed by any script arguments:
///
/// ```text
/// <interpreter...> <file> [args...]
/// ```
///
/// The script runs in the Runtfile's directory. Declared arguments are also
/// set as `runt_<name>` environment variables, alongside `RUNT_FILE` (the
/// Runtfile's path) and `RUNT_INVOCATION_DIR` (where runt was called from).
/// Stdin, stdout and stderr are inherited, so the script can talk to the
/// terminal directly.
pub fn run(
    interpreter: &[String],
    lang: &str,
    code: &str,
    invocation: &Invocation,
    location: &Location,
) -> Result<ExitStatus> {
    let (program, program_args) = interpreter
        .split_first()
        .context("The interpreter for this command is empty.")?;

    let mut script = tempfile::Builder::new()
        .prefix("runt-")
        .suffix(&format!(".{}", extension(lang)))
        .tempfile()
        .context("Couldn't create a temporary file for the script.")?;
    script.write_all(code.as_bytes())?;
    script.flush()?;

    // `script` is removed when it goes out of scope, after the child exits.
    let mut command = Command::new(program);
    command
        .args(program_args)
        .arg(script.path())
        .args(&invocation.args)
        .envs(invocation.env.iter().map(|(name, value)| (name, value)))
        // Scripts run beside their Runtfile wherever runt was called from,
        // and are told where that was.
        .current_dir(&location.dir)
        .env("RUNT_FILE", &location.file);
    if let Ok(invoked_from) = std::env::current_dir() {
        command.env("RUNT_INVOCATION_DIR", invoked_from);
    }
    for name in &invocation.unset {
        command.env_remove(name);
    }
    command
        .status()
        .with_context(|| format!("Couldn't run `{}`. Is it installed?", interpreter.join(" ")))
}
