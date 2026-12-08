//! End-to-end tests: run the built binary against a Runtfile in a temp dir.

use std::fs;
use std::io::Write;
use std::path::Path;
use std::process::{Command, Output, Stdio};

struct Run {
    status: i32,
    stdout: String,
    stderr: String,
}

impl From<Output> for Run {
    fn from(output: Output) -> Self {
        Run {
            status: output.status.code().expect("runt was killed by a signal"),
            stdout: String::from_utf8(output.stdout).unwrap(),
            stderr: String::from_utf8(output.stderr).unwrap(),
        }
    }
}

fn runt_with_stdin(runtfile: &str, args: &[&str], stdin: &str) -> Run {
    let dir = tempfile::tempdir().unwrap();
    fs::write(dir.path().join("Runtfile"), runtfile).unwrap();

    let mut child = Command::new(env!("CARGO_BIN_EXE_runt"))
        .args(args)
        .current_dir(dir.path())
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child.stdin.take().unwrap().write_all(stdin.as_bytes()).unwrap();
    child.wait_with_output().unwrap().into()
}

fn runt(runtfile: &str, args: &[&str]) -> Run {
    runt_with_stdin(runtfile, args, "")
}

/// A Runtfile with one command, `go`, made of the given code block.
fn one_command(info: &str, code: &str) -> String {
    format!("# runt\n\n## go\n\n```{info}\n{code}\n```\n")
}

fn installed(program: &str) -> bool {
    Command::new(program)
        .arg("--version")
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .is_ok()
}

#[test]
fn runs_a_bash_block_and_passes_the_argument() {
    let run = runt(&one_command("bash", r#"echo "Hello $1""#), &["go", "world"]);
    assert_eq!(run.status, 0, "{}", run.stderr);
    // Exactly what the script printed, with nothing added.
    assert_eq!(run.stdout, "Hello world\n");
}

#[test]
fn untagged_block_runs_with_bash() {
    let run = runt(&one_command("", r#"echo "${BASH_VERSION:+is bash}""#), &["go"]);
    assert_eq!(run.stdout, "is bash\n", "{}", run.stderr);
}

#[test]
fn info_string_chooses_the_interpreter() {
    // Tagged python for highlighting, but run with bash.
    let run = runt(&one_command("python bash", r#"echo "ran by bash: $1""#), &["go", "x"]);
    assert_eq!(run.status, 0, "{}", run.stderr);
    assert_eq!(run.stdout, "ran by bash: x\n");
}

#[test]
fn info_string_interpreter_can_have_arguments() {
    let run = runt(&one_command("python env GREETING=hi bash", r#"echo "$GREETING $1""#), &["go", "you"]);
    assert_eq!(run.stdout, "hi you\n", "{}", run.stderr);
}

#[test]
fn front_matter_chooses_the_interpreter() {
    let runtfile = format!(
        "---\ninterpreters:\n  python: env GREETING=hi bash\n---\n\n{}",
        one_command("py", r#"echo "$GREETING $1""#)
    );
    let run = runt(&runtfile, &["go", "you"]);
    assert_eq!(run.stdout, "hi you\n", "{}", run.stderr);
}

#[test]
fn info_string_beats_front_matter() {
    let runtfile = format!(
        "---\ninterpreters:\n  python: runt-test-no-such-program\n---\n\n{}",
        one_command("python bash", "echo ok")
    );
    let run = runt(&runtfile, &["go"]);
    assert_eq!(run.stdout, "ok\n", "{}", run.stderr);
}

#[test]
fn script_is_a_temp_file_with_the_languages_extension_and_is_cleaned_up() {
    let run = runt(&one_command("python bash", r#"printf %s "$0""#), &["go"]);
    assert_eq!(run.status, 0, "{}", run.stderr);
    assert!(run.stdout.ends_with(".py"), "{}", run.stdout);
    assert!(!Path::new(&run.stdout).exists(), "left behind: {}", run.stdout);
}

#[test]
fn exit_code_is_passed_through() {
    let run = runt(&one_command("bash", "exit 3"), &["go"]);
    assert_eq!(run.status, 3);
}

#[test]
fn stderr_reaches_the_user() {
    let run = runt(&one_command("bash", "echo oops >&2"), &["go"]);
    assert_eq!(run.stderr, "oops\n");
    assert_eq!(run.stdout, "");
}

#[test]
fn script_can_read_stdin() {
    let run = runt_with_stdin(&one_command("bash", r#"read line; echo "got $line""#), &["go"], "input\n");
    assert_eq!(run.stdout, "got input\n", "{}", run.stderr);
}

#[test]
fn unknown_language_fails_with_guidance() {
    let runtfile = one_command("brainfuck", "+++");
    let run = runt(&runtfile, &["go"]);
    assert_eq!(run.status, 1);
    assert!(run.stderr.contains("No interpreter is known for `brainfuck`"), "{}", run.stderr);

    // Help for the rest of the file still works.
    let help = runt(&runtfile, &["--help"]);
    assert_eq!(help.status, 0);
    assert!(help.stdout.contains("go"));
}

#[test]
fn missing_interpreter_fails_with_its_name() {
    let run = runt(&one_command("python runt-test-no-such-program --flag", "pass"), &["go"]);
    assert_eq!(run.status, 1);
    assert!(run.stderr.contains("Couldn't run `runt-test-no-such-program --flag`"), "{}", run.stderr);
}

#[test]
fn invalid_front_matter_fails() {
    let run = runt("---\ninterpreters: nope\n---\n\n# runt\n", &["--help"]);
    assert_eq!(run.status, 1);
    assert!(run.stderr.contains("front matter"), "{}", run.stderr);
}

#[test]
fn python_block_runs_with_python3() {
    if !installed("python3") {
        eprintln!("skipped: python3 is not installed");
        return;
    }
    let run = runt(&one_command("python", "import sys\nprint('Hello', sys.argv[1])"), &["go", "py"]);
    assert_eq!(run.stdout, "Hello py\n", "{}", run.stderr);
}

#[test]
fn javascript_block_runs_with_node() {
    if !installed("node") {
        eprintln!("skipped: node is not installed");
        return;
    }
    let run = runt(&one_command("js", "console.log('Hello', process.argv[2])"), &["go", "js"]);
    assert_eq!(run.stdout, "Hello js\n", "{}", run.stderr);
}

#[test]
fn the_title_can_be_anything() {
    for title in ["runt", "Containers", "My Project", "ls"] {
        let runtfile = format!(
            "# {title}\n\n## ls\n\n```bash\necho top $1\n```\n\n## Images\n\n### ls\n\n```bash\necho nested $1\n```\n"
        );
        let top = runt(&runtfile, &["ls", "a"]);
        assert_eq!(top.stdout, "top a\n", "title `{title}`: {}", top.stderr);

        let nested = runt(&runtfile, &["images", "ls", "b"]);
        assert_eq!(nested.stdout, "nested b\n", "title `{title}`: {}", nested.stderr);
    }
}

#[test]
fn the_title_is_not_a_command() {
    let run = runt(&one_command("bash", "echo hi").replace("# runt", "# Containers"), &["containers", "go"]);
    assert_eq!(run.status, 2, "{}", run.stdout);
}

#[test]
fn all_arguments_are_passed_to_the_script() {
    let run = runt(&one_command("bash", r#"printf '[%s]' "$@""#), &["go", "one", "two words", "three"]);
    assert_eq!(run.stdout, "[one][two words][three]", "{}", run.stderr);
}

#[test]
fn arguments_that_look_like_flags_are_passed_to_the_script() {
    let code = r#"printf '[%s]' "$@""#;
    let run = runt(&one_command("bash", code), &["go", "build", "--release", "-v"]);
    assert_eq!(run.stdout, "[build][--release][-v]", "{}", run.stderr);

    let run = runt(&one_command("bash", code), &["go", "--release", "x"]);
    assert_eq!(run.stdout, "[--release][x]", "{}", run.stderr);

    // Everything after `--` goes through, even `--help`.
    let run = runt(&one_command("bash", code), &["go", "--", "--help"]);
    assert_eq!(run.stdout, "[--help]", "{}", run.stderr);
}

#[test]
fn help_for_a_command_still_works() {
    let run = runt(&one_command("bash", "echo should not run"), &["go", "--help"]);
    assert_eq!(run.status, 0);
    assert!(run.stdout.contains("Usage: runt go [ARGS]..."), "{}", run.stdout);
    assert!(!run.stdout.contains("should not run"));
}

#[test]
fn no_arguments_is_fine() {
    let run = runt(&one_command("bash", r#"echo "count: $#""#), &["go"]);
    assert_eq!(run.stdout, "count: 0\n", "{}", run.stderr);
}

const GROUPS: &str = "# My Project\n\n## Containers\n\nManage containers\n\n### ls\n\nList them\n\n```bash\necho listing\n```\n";

#[test]
fn bare_runt_shows_help_instead_of_running_nothing() {
    let run = runt(GROUPS, &[]);
    assert_eq!(run.status, 2);
    assert_eq!(run.stdout, "");
    assert!(run.stderr.contains("Usage: runt <COMMAND>"), "{}", run.stderr);
    assert!(run.stderr.contains("containers  Manage containers"), "{}", run.stderr);
}

#[test]
fn a_group_shows_help_instead_of_running_nothing() {
    let run = runt(GROUPS, &["containers"]);
    assert_eq!(run.status, 2);
    assert!(run.stderr.contains("Usage: runt containers <COMMAND>"), "{}", run.stderr);
    assert!(run.stderr.contains("ls    List them"), "{}", run.stderr);
}

#[test]
fn a_heading_with_no_code_or_subcommands_does_not_run() {
    let run = runt("# runt\n\n## Empty\n\nNothing here yet\n", &["empty"]);
    assert_eq!(run.status, 2);
    assert!(run.stderr.contains("Nothing here yet"), "{}", run.stderr);
}

#[test]
fn a_command_can_have_both_code_and_subcommands() {
    let runtfile = "# runt\n\n## Build\n\n```bash\necho build $1\n```\n\n### Docs\n\n```bash\necho docs $1\n```\n";
    assert_eq!(runt(runtfile, &["build"]).stdout, "build\n");
    assert_eq!(runt(runtfile, &["build", "docs", "x"]).stdout, "docs x\n");
    // Anything that isn't a subcommand is an argument.
    assert_eq!(runt(runtfile, &["build", "fast"]).stdout, "build fast\n");
}

#[test]
fn code_under_the_title_runs_for_bare_runt() {
    let runtfile = "# runt\n\n```bash\necho root $1\n```\n\n## Other\n\n```bash\necho other\n```\n";
    assert_eq!(runt(runtfile, &["x"]).stdout, "root x\n");
    assert_eq!(runt(runtfile, &["other"]).stdout, "other\n");
}

#[test]
fn a_runtfile_needs_no_title() {
    let run = runt("## Go\n\n```bash\necho went\n```\n", &["go"]);
    assert_eq!(run.stdout, "went\n", "{}", run.stderr);
}

const DESCRIBED: &str = "# runt\n\nTasks for *this* project.\n\n## Deploy\n\nShip it to\nproduction.\n\nNeeds a [VPN](https://example.com) and `kubectl`, **really**.\n\n```bash\ntrue\n```\n";

#[test]
fn command_list_shows_the_first_paragraph() {
    let run = runt(DESCRIBED, &["--help"]);
    assert!(run.stdout.starts_with("Tasks for this project.\n"), "{}", run.stdout);
    assert!(run.stdout.contains("deploy  Ship it to production.\n"), "{}", run.stdout);
    assert!(!run.stdout.contains("VPN"), "{}", run.stdout);
}

#[test]
fn long_help_shows_the_whole_description_as_plain_text() {
    let run = runt(DESCRIBED, &["deploy", "--help"]);
    assert!(
        run.stdout.starts_with("Ship it to production.\n\nNeeds a VPN and kubectl, really.\n"),
        "{}",
        run.stdout
    );

    let short = runt(DESCRIBED, &["deploy", "-h"]);
    assert!(short.stdout.starts_with("Ship it to production.\n\nUsage"), "{}", short.stdout);
}

#[test]
fn headings_can_be_formatted() {
    let runtfile = "# runt\n\n## `Clean`  *All* [things](https://example.com)\n\n```bash\necho cleaned\n```\n";
    let run = runt(runtfile, &["clean-all-things"]);
    assert_eq!(run.stdout, "cleaned\n", "{}", run.stderr);
}

#[test]
fn a_second_title_is_an_error() {
    let run = runt("# runt\n\n## Go\n\n```bash\ntrue\n```\n\n# Another\n", &["go"]);
    assert_eq!(run.status, 1);
    assert!(run.stderr.contains("only have one `#` title"), "{}", run.stderr);
    assert!(run.stderr.contains("# Another"), "{}", run.stderr);
}

#[test]
fn a_skipped_heading_level_is_an_error() {
    let run = runt("# runt\n\n## Go\n\n```bash\necho go\n```\n\n#### Deep\n\n```bash\necho deep\n```\n", &["go"]);
    assert_eq!(run.status, 1);
    assert!(run.stderr.contains("`#### Deep` skips a level"), "{}", run.stderr);
}

#[test]
fn help_has_no_blank_line_when_there_is_no_description() {
    let run = runt(&one_command("bash", "true"), &["--help"]);
    assert!(run.stdout.starts_with("Usage: runt"), "{:?}", run.stdout);
}

#[test]
fn version_is_runts_own_whatever_the_title() {
    let expected = format!("runt {}\n", env!("CARGO_PKG_VERSION"));

    let run = runt(&one_command("bash", "true").replace("# runt", "# My Project"), &["--version"]);
    assert_eq!(run.status, 0, "{}", run.stderr);
    assert_eq!(run.stdout, expected);
}

#[test]
fn version_works_without_a_runtfile() {
    let dir = tempfile::tempdir().unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_runt"))
        .arg("--version")
        .current_dir(dir.path())
        .output()
        .unwrap();
    assert!(output.status.success());
    assert_eq!(
        String::from_utf8(output.stdout).unwrap(),
        format!("runt {}\n", env!("CARGO_PKG_VERSION"))
    );
}

#[test]
fn no_runtfile_shows_help_with_a_warning() {
    let dir = tempfile::tempdir().unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_runt"))
        .arg("build")
        .current_dir(dir.path())
        .output()
        .unwrap();
    assert!(output.status.success());
    assert!(String::from_utf8(output.stdout).unwrap().contains("A Runtfile wasn't detected"));
}
