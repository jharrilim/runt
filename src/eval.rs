use std::ffi::OsString;
use std::fmt;
use std::io::{self, Write};
use std::fs::File;
use std::process::{Command, ExitStatus, Stdio};

use anyhow::{Context, Result};

use crate::compile::Invocation;
use crate::locate::Location;
use crate::runtfile::{extension, script_text};

/// The variable holding the full path of the Runtfile in use.
pub const RUNTFILE: &str = "RUNTFILE";
/// The variable holding the directory runt was called from.
pub const RUNTFILE_INVOCATION_DIR: &str = "RUNTFILE_INVOCATION_DIR";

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
/// A language with no interpreter, which is how batch files work, has its
/// file run directly: `<file> [args...]`.
///
/// The script runs in the Runtfile's directory. Declared arguments are also
/// set as `runt_<name>` environment variables, alongside `RUNTFILE` (the
/// Runtfile's path) and `RUNTFILE_INVOCATION_DIR` (where runt was called
/// from).
/// Stdin, stdout and stderr are inherited, so the script can talk to the
/// terminal directly, unless `output` is given. Then the script's output
/// and errors both go to that file, in the order they are written, and it
/// has no input.
pub fn run(
    interpreter: &[String],
    lang: &str,
    code: &str,
    invocation: &Invocation,
    location: &Location,
    output: Option<&File>,
) -> Result<ExitStatus> {
    let mut script = tempfile::Builder::new()
        .prefix("runt-")
        .suffix(&format!(".{}", extension(lang)))
        .tempfile()
        .context("Couldn't create a temporary file for the script")?;
    script.write_all(script_text(lang, code).as_bytes())?;
    script.flush()?;
    // Closed before it is run: Windows won't let some interpreters read a
    // file another process still has open. It is removed when `script` goes
    // out of scope, after the child exits.
    let script = script.into_temp_path();

    let mut command = match interpreter.split_first() {
        Some((program, program_args)) => {
            let mut command = Command::new(resolve(program));
            command.args(program_args).arg(&*script);
            command
        }
        // No interpreter: the script is itself the program, as a batch file
        // is. Started this way, Windows quotes its arguments correctly.
        None => Command::new(&*script),
    };
    command
        .args(&invocation.args)
        // Scripts run beside their Runtfile wherever runt was called from.
        .current_dir(&location.dir);

    // Scripts are also told which Runtfile this is and where runt was called
    // from. Neither name can be a declared argument's variable: those all
    // start with `runt_`, and Windows ignores case in variable names.
    command.env(RUNTFILE, &location.file);
    if let Ok(invoked_from) = std::env::current_dir() {
        command.env(RUNTFILE_INVOCATION_DIR, invoked_from);
    }

    for name in &invocation.unset {
        command.env_remove(name);
    }
    command.envs(invocation.env.iter().map(|(name, value)| (name, value)));

    if let Some(output) = output {
        command
            .stdin(Stdio::null())
            .stdout(output.try_clone()?)
            .stderr(output.try_clone()?);
    }

    command.status().map_err(|source| {
        let hint = match source.kind() {
            io::ErrorKind::NotFound => "Is it installed?",
            io::ErrorKind::PermissionDenied => "It isn't executable.",
            _ => "It couldn't be started.",
        };
        let what = if interpreter.is_empty() {
            "the script".to_string()
        } else {
            format!("`{}`", interpreter.join(" "))
        };
        anyhow::Error::new(SpawnFailure { source }).context(format!("Couldn't run {what}. {hint}"))
    })
}

/// Finds the program to start for an interpreter's name.
///
/// On Windows this looks along the PATH itself, trying each extension in
/// PATHEXT. Left to the system, a bare name is looked for in the Windows
/// directories before the PATH, where `bash` is the WSL launcher rather than
/// the bash the user has, and names like `npx` (really `npx.cmd`) aren't
/// found at all.
#[cfg(windows)]
fn resolve(program: &str) -> OsString {
    use std::path::Path;

    // A path, rather than a bare name, is used as it is.
    if Path::new(program).components().count() > 1 {
        return program.into();
    }

    let extensions = std::env::var("PATHEXT").unwrap_or_else(|_| ".COM;.EXE;.BAT;.CMD".into());
    let extensions: Vec<&str> = extensions.split(';').filter(|ext| !ext.is_empty()).collect();
    let named_with_extension = Path::new(program).extension().is_some();

    if let Some(path) = std::env::var_os("PATH") {
        for dir in std::env::split_paths(&path) {
            if named_with_extension {
                let candidate = dir.join(program);
                if candidate.is_file() {
                    return candidate.into_os_string();
                }
            }
            for extension in &extensions {
                let candidate = dir.join(format!("{program}{extension}"));
                if candidate.is_file() {
                    return candidate.into_os_string();
                }
            }
        }
    }
    program.into()
}

#[cfg(not(windows))]
fn resolve(program: &str) -> OsString {
    program.into()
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
