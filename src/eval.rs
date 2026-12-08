use std::fmt;
use std::io::{self, Write};
use std::process::{Command, ExitStatus};

use anyhow::{Context, Result};

use crate::compile::Invocation;
use crate::locate::Location;
use crate::runtfile::extension;

/// The interpreter for a block couldn't be started.
#[derive(Debug)]
pub struct SpawnFailure {
    source: io::Error,
}

impl SpawnFailure {
    /// The status a shell reports for the same failure: 127 when the
    /// program isn't found, 126 when it can't be executed.
    pub fn exit_code(&self) -> u8 {
        match self.source.kind() {
            io::ErrorKind::NotFound => 127,
            io::ErrorKind::PermissionDenied => 126,
            _ => 1,
        }
    }
}

impl fmt::Display for SpawnFailure {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.source.fmt(f)
    }
}

impl std::error::Error for SpawnFailure {}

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
        .context("The interpreter for this command is empty")?;

    let mut script = tempfile::Builder::new()
        .prefix("runt-")
        .suffix(&format!(".{}", extension(lang)))
        .tempfile()
        .context("Couldn't create a temporary file for the script")?;
    script.write_all(code.as_bytes())?;
    script.flush()?;
    // Closed before it is run: Windows won't let some interpreters read a
    // file another process still has open. It is removed when `script` goes
    // out of scope, after the child exits.
    let script = script.into_temp_path();

    let mut command = Command::new(program);
    command
        .args(program_args)
        .arg(&*script)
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

    command.status().map_err(|source| {
        let hint = match source.kind() {
            io::ErrorKind::NotFound => "Is it installed?",
            io::ErrorKind::PermissionDenied => "It isn't executable.",
            _ => "It couldn't be started.",
        };
        anyhow::Error::new(SpawnFailure { source })
            .context(format!("Couldn't run `{}`. {hint}", interpreter.join(" ")))
    })
}

/// The exit status to pass on for a finished script: its own exit code, or
/// 128 plus the signal number when a signal ended it, as shells report it.
pub fn exit_code(status: ExitStatus) -> u8 {
    if let Some(code) = status.code() {
        return u8::try_from(code).unwrap_or(1);
    }
    #[cfg(unix)]
    {
        use std::os::unix::process::ExitStatusExt;
        if let Some(signal) = status.signal() {
            return u8::try_from(128 + signal).unwrap_or(1);
        }
    }
    1
}
