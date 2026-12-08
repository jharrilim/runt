//! Finding the Runtfile to use.

use std::path::{Path, PathBuf};

use anyhow::{bail, Context, Result};

/// The names a Runtfile can have, in the order they are tried.
pub const NAMES: [&str; 2] = ["Runtfile", "Runtfile.md"];

/// A Runtfile on disk.
#[derive(Debug, Clone, PartialEq)]
pub struct Location {
    /// The absolute path of the Runtfile.
    pub file: PathBuf,
    /// The directory it is in, which is where its scripts run.
    pub dir: PathBuf,
}

impl Location {
    fn new(file: PathBuf) -> Result<Location> {
        let file = absolute(&file)
            .with_context(|| format!("Couldn't read the Runtfile `{}`", file.display()))?;
        let dir = file
            .parent()
            .map(Path::to_path_buf)
            .unwrap_or_else(|| PathBuf::from("/"));
        Ok(Location { file, dir })
    }
}

/// The full path of a file that exists.
///
/// On Unix this also resolves symlinks. On Windows it doesn't, because the
/// resolved form (`\\?\C:\...`) is one many programs, `cmd` included, can't
/// use as a working directory or read from a variable.
fn absolute(file: &Path) -> std::io::Result<PathBuf> {
    if cfg!(windows) {
        std::path::absolute(file)
    } else {
        file.canonicalize()
    }
}

/// The Runtfile directly inside `dir`, if there is one.
fn in_dir(dir: &Path) -> Option<PathBuf> {
    NAMES
        .iter()
        .map(|name| dir.join(name))
        .find(|candidate| candidate.is_file())
}

/// Looks for a Runtfile in `start`, then in each directory above it.
pub fn find_upwards(start: &Path) -> Result<Option<Location>> {
    for dir in start.ancestors() {
        if let Some(file) = in_dir(dir) {
            return Location::new(file).map(Some);
        }
    }
    Ok(None)
}

/// The Runtfile named with `--file`: either the file itself, or a directory
/// that contains one.
pub fn at(path: &Path) -> Result<Location> {
    if path.is_dir() {
        match in_dir(path) {
            Some(file) => Location::new(file),
            None => bail!(
                "There is no Runtfile in `{}`. runt looks for a file named `Runtfile` or `Runtfile.md`.",
                path.display()
            ),
        }
    } else if path.is_file() {
        Location::new(path.to_path_buf())
    } else {
        bail!("The Runtfile `{}` doesn't exist.", path.display())
    }
}
