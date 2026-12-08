use std::io::Write;
use std::process::{Command, ExitStatus};

use anyhow::{Context, Result};

use crate::compile::Invocation;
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
/// Declared arguments are also set as `runt_<name>` environment variables.
/// Stdin, stdout and stderr are inherited, so the script can talk to the
/// terminal directly.
pub fn run(
    interpreter: &[String],
    lang: &str,
    code: &str,
    invocation: &Invocation,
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
        .envs(invocation.env.iter().map(|(name, value)| (name, value)));
    for name in &invocation.unset {
        command.env_remove(name);
    }
    command
        .status()
        .with_context(|| format!("Couldn't run `{}`. Is it installed?", interpreter.join(" ")))
}
