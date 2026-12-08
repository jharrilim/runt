//! Where runt finds its Runtfile: the directories above, or `--file`.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use tempfile::TempDir;

struct Run {
    status: i32,
    stdout: String,
    stderr: String,
}

fn runt_in(dir: &Path, args: &[&str]) -> Run {
    let output = Command::new(env!("CARGO_BIN_EXE_runt"))
        .args(args)
        .current_dir(dir)
        .output()
        .unwrap();
    Run {
        status: output.status.code().unwrap(),
        stdout: String::from_utf8(output.stdout).unwrap().replace("\r\n", "\n"),
        stderr: String::from_utf8(output.stderr).unwrap().replace("\r\n", "\n"),
    }
}

/// A Runtfile whose `where` command reports what it was given.
fn runtfile(label: &str) -> String {
    format!(
        "# {label}\n\n## Where\n\n```bash\necho \"{label}\"\ncygpath -w \"$PWD\" 2>/dev/null || pwd -P\necho \"$RUNTFILE\"\necho \"$RUNTFILE_INVOCATION_DIR\"\n```\n"
    )
}

/// A temp directory, by the path runt will report for it. On Unix that is
/// its real path (macOS temp paths are symlinks). On Windows runt leaves
/// paths as they are, and resolving one would give the `\\?\` form.
fn sandbox() -> (TempDir, PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let path = if cfg!(windows) {
        dir.path().to_path_buf()
    } else {
        dir.path().canonicalize().unwrap()
    };
    (dir, path)
}

fn lines(run: &Run) -> Vec<&str> {
    run.stdout.lines().collect()
}

#[test]
fn finds_the_runtfile_in_a_directory_above() {
    let (_keep, root) = sandbox();
    let deep = root.join("a").join("b");
    fs::create_dir_all(&deep).unwrap();
    fs::write(root.join("Runtfile"), runtfile("project")).unwrap();

    let run = runt_in(&deep, &["where"]);
    assert_eq!(run.status, 0, "{}", run.stderr);
    assert_eq!(
        lines(&run),
        [
            "project",
            // Scripts run beside the Runtfile...
            root.to_str().unwrap(),
            root.join("Runtfile").to_str().unwrap(),
            // ...and are told where runt was called from.
            deep.to_str().unwrap(),
        ]
    );
}

#[test]
fn the_nearest_runtfile_wins() {
    let (_keep, root) = sandbox();
    let inner = root.join("inner");
    let deep = inner.join("x");
    fs::create_dir_all(&deep).unwrap();
    fs::write(root.join("Runtfile"), runtfile("outer")).unwrap();
    fs::write(inner.join("Runtfile"), runtfile("inner")).unwrap();

    assert_eq!(lines(&runt_in(&deep, &["where"]))[0], "inner");
    assert_eq!(lines(&runt_in(&root, &["where"]))[0], "outer");
}

#[test]
fn runtfile_md_is_found_too_and_runtfile_is_preferred() {
    let (_keep, root) = sandbox();
    let sub = root.join("sub");
    fs::create_dir_all(&sub).unwrap();
    fs::write(root.join("Runtfile.md"), runtfile("markdown")).unwrap();
    assert_eq!(lines(&runt_in(&sub, &["where"]))[0], "markdown");

    fs::write(root.join("Runtfile"), runtfile("plain")).unwrap();
    assert_eq!(lines(&runt_in(&sub, &["where"]))[0], "plain");
}

#[test]
fn a_directory_called_runtfile_is_not_a_runtfile() {
    let (_keep, root) = sandbox();
    let sub = root.join("sub");
    fs::create_dir_all(sub.join("Runtfile")).unwrap();
    fs::write(root.join("Runtfile"), runtfile("real")).unwrap();

    assert_eq!(lines(&runt_in(&sub, &["where"]))[0], "real");
}

#[test]
fn file_option_names_a_runtfile_anywhere() {
    let (_keep, root) = sandbox();
    let project = root.join("project");
    let elsewhere = root.join("elsewhere");
    fs::create_dir_all(&project).unwrap();
    fs::create_dir_all(&elsewhere).unwrap();
    fs::write(project.join("tasks.md"), runtfile("named")).unwrap();
    let path = project.join("tasks.md");

    for args in [
        vec!["--file", path.to_str().unwrap(), "where"],
        vec!["--file=../project/tasks.md", "where"],
    ] {
        let run = runt_in(&elsewhere, &args);
        assert_eq!(run.status, 0, "{args:?}: {}", run.stderr);
        assert_eq!(
            lines(&run),
            [
                "named",
                project.to_str().unwrap(),
                path.to_str().unwrap(),
                elsewhere.to_str().unwrap(),
            ],
            "{args:?}"
        );
    }
}

#[test]
fn file_option_accepts_a_directory() {
    let (_keep, root) = sandbox();
    let project = root.join("project");
    fs::create_dir_all(&project).unwrap();
    fs::write(project.join("Runtfile"), runtfile("in a directory")).unwrap();

    let run = runt_in(&root, &["--file", "project", "where"]);
    assert_eq!(lines(&run)[0], "in a directory", "{}", run.stderr);

    let empty = root.join("empty");
    fs::create_dir_all(&empty).unwrap();
    let run = runt_in(&root, &["--file", "empty", "where"]);
    assert_eq!(run.status, 1);
    assert!(run.stderr.contains("There is no Runtfile in `empty`"), "{}", run.stderr);
}

#[test]
fn file_option_wins_over_a_runtfile_that_would_be_found() {
    let (_keep, root) = sandbox();
    fs::write(root.join("Runtfile"), runtfile("found")).unwrap();
    fs::write(root.join("other.md"), runtfile("chosen")).unwrap();

    assert_eq!(lines(&runt_in(&root, &["--file", "other.md", "where"]))[0], "chosen");
}

#[test]
fn file_option_mistakes_are_reported() {
    let (_keep, root) = sandbox();
    fs::write(root.join("Runtfile"), runtfile("here")).unwrap();

    let missing = runt_in(&root, &["--file", "nope.md", "where"]);
    assert_eq!(missing.status, 1);
    assert!(missing.stderr.contains("`nope.md` doesn't exist"), "{}", missing.stderr);

    let no_value = runt_in(&root, &["--file"]);
    assert_eq!(no_value.status, 1);
    assert!(no_value.stderr.contains("`--file` needs a value"), "{}", no_value.stderr);
}

#[test]
fn file_option_must_come_first() {
    let (_keep, root) = sandbox();
    // A Runtfile whose own command takes an option, so `--file` can follow it.
    fs::write(
        root.join("Runtfile"),
        "# runt\n\n- `--loud`: shout\n\n```bash\necho ran\n```\n",
    )
    .unwrap();

    let run = runt_in(&root, &["--loud", "--file", "Runtfile"]);
    assert_eq!(run.status, 1);
    assert_eq!(run.stdout, "");
    assert!(run.stderr.contains("`--file` has to be the first argument"), "{}", run.stderr);
}

#[test]
fn a_commands_own_file_option_is_left_alone() {
    let (_keep, root) = sandbox();
    fs::write(
        root.join("Runtfile"),
        "# runt\n\n## Send\n\n- `--file <path>`: what to send\n- `--invocation-dir <dir>`: where from\n\n```bash\necho \"sending $runt_file from $runt_invocation_dir\"\necho \"$RUNTFILE\"\n```\n",
    )
    .unwrap();

    // The command's arguments and runt's own variables are separate, on
    // every platform, including Windows where variable names ignore case.
    let run = runt_in(&root, &["send", "--file", "report.pdf", "--invocation-dir", "here"]);
    assert_eq!(
        lines(&run),
        ["sending report.pdf from here", root.join("Runtfile").to_str().unwrap()],
        "{}",
        run.stderr
    );
}

#[test]
fn the_runtfiles_own_command_cannot_declare_runts_options() {
    let (_keep, root) = sandbox();
    for name in ["--file <path>", "--completions <shell>", "file"] {
        fs::write(
            root.join("Runtfile"),
            format!("# runt\n\n- `{name}`: clashes\n\n```bash\ntrue\n```\n"),
        )
        .unwrap();
        let run = runt_in(&root, &["--help"]);
        assert_eq!(run.status, 1, "{name}");
        assert!(run.stderr.contains("belong to runt"), "{name}: {}", run.stderr);
    }
}

#[test]
fn help_mentions_runts_own_options_only_at_the_top() {
    let (_keep, root) = sandbox();
    fs::write(root.join("Runtfile"), runtfile("help")).unwrap();

    let top = runt_in(&root, &["--help"]);
    assert!(top.stdout.contains("--file <PATH>"), "{}", top.stdout);
    assert!(top.stdout.contains("--completions <SHELL>"), "{}", top.stdout);

    let sub = runt_in(&root, &["where", "--help"]);
    assert!(!sub.stdout.contains("--file"), "{}", sub.stdout);
}
