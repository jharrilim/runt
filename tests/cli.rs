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
