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
            // Programs on Windows end lines with \r\n; the tests don't care.
            stdout: String::from_utf8(output.stdout).unwrap().replace("\r\n", "\n"),
            stderr: String::from_utf8(output.stderr).unwrap().replace("\r\n", "\n"),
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

/// What runt runs a `python` block with on this platform.
const PYTHON: &str = if cfg!(windows) { "python" } else { "python3" };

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
    // 127 is what a shell reports for a command it can't find.
    assert_eq!(run.status, 127);
    assert!(run.stderr.contains("Couldn't run `runt-test-no-such-program --flag`. Is it installed?"), "{}", run.stderr);
    assert!(run.stderr.contains("caused by: "), "{}", run.stderr);
}

#[test]
fn invalid_front_matter_fails() {
    let run = runt("---\ninterpreters: nope\n---\n\n# runt\n", &["--help"]);
    assert_eq!(run.status, 1);
    assert!(run.stderr.contains("front matter"), "{}", run.stderr);
}

#[test]
fn python_block_runs_with_python3() {
    if !installed(PYTHON) {
        eprintln!("skipped: {PYTHON} is not installed");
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
    assert!(run.stderr.contains("Usage: runt [OPTIONS] <COMMAND>"), "{}", run.stderr);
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

fn runt_without_a_runtfile(args: &[&str]) -> Run {
    let dir = tempfile::tempdir().unwrap();
    Command::new(env!("CARGO_BIN_EXE_runt"))
        .args(args)
        .current_dir(dir.path())
        .output()
        .unwrap()
        .into()
}

#[test]
fn help_and_version_work_without_a_runtfile() {
    for args in [&["--help"][..], &["-h"][..]] {
        let run = runt_without_a_runtfile(args);
        assert_eq!(run.status, 0, "{args:?}: {}", run.stderr);
        assert!(run.stdout.contains("A Runtfile wasn't detected"), "{args:?}: {}", run.stdout);
    }
}

#[test]
fn bare_runt_without_a_runtfile_is_a_usage_error_like_with_one() {
    let without = runt_without_a_runtfile(&[]);
    assert_eq!(without.status, 2);
    assert_eq!(without.stdout, "");
    assert!(without.stderr.contains("A Runtfile wasn't detected"), "{}", without.stderr);
    assert!(without.stderr.contains("Usage: runt"), "{}", without.stderr);

    let with = runt(GROUPS, &[]);
    assert_eq!(with.status, without.status);
}

#[test]
fn asking_for_a_command_without_a_runtfile_fails() {
    for args in [&["build"][..], &["db", "seed", "50"][..], &["--release"][..]] {
        let run = runt_without_a_runtfile(args);
        assert_eq!(run.status, 1, "{args:?}");
        assert_eq!(run.stdout, "", "{args:?}");
        assert!(run.stderr.contains("A Runtfile wasn't detected"), "{args:?}: {}", run.stderr);
        assert!(run.stderr.contains(&format!("`runt {}`", args.join(" "))), "{args:?}: {}", run.stderr);
    }
}

// ---- declared arguments ----

const DEPLOY: &str = r#"# runt

## Deploy

Ship the current branch.

- `env`: where to deploy to
- `[count: int = 1]`: how many copies
- `--tag <tag = latest>`: image tag to deploy
- `--region <us|eu>`: which region
- `-n, --dry-run`: print what would happen
- `npm` must be installed

```bash
echo "env=$runt_env count=$runt_count tag=$runt_tag region=${runt_region-unset} dry=${runt_dry_run-unset} argv=[$*]"
```
"#;

#[test]
fn declared_arguments_arrive_as_prefixed_variables() {
    let run = runt(DEPLOY, &["deploy", "prod", "3", "--tag", "v2", "--region", "eu", "-n"]);
    assert_eq!(run.status, 0, "{}", run.stderr);
    assert_eq!(run.stdout, "env=prod count=3 tag=v2 region=eu dry=true argv=[prod 3]\n");
}

#[test]
fn defaults_are_filled_in_and_absent_values_are_unset() {
    let run = runt(DEPLOY, &["deploy", "prod"]);
    assert_eq!(run.stdout, "env=prod count=1 tag=latest region=unset dry=unset argv=[prod 1]\n", "{}", run.stderr);
}

#[test]
fn options_can_come_before_positionals_and_use_equals() {
    let run = runt(DEPLOY, &["deploy", "--tag=v3", "--dry-run", "prod"]);
    assert_eq!(run.stdout, "env=prod count=1 tag=v3 region=unset dry=true argv=[prod 1]\n", "{}", run.stderr);
}

#[test]
fn an_inherited_variable_cannot_pose_as_an_argument() {
    let dir = tempfile::tempdir().unwrap();
    fs::write(dir.path().join("Runtfile"), DEPLOY).unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_runt"))
        .args(["deploy", "prod"])
        .env("runt_region", "from-the-shell")
        .env("runt_dry_run", "true")
        .current_dir(dir.path())
        .output()
        .unwrap();
    assert_eq!(
        String::from_utf8(output.stdout).unwrap(),
        "env=prod count=1 tag=latest region=unset dry=unset argv=[prod 1]\n"
    );
}

#[test]
fn declared_arguments_are_validated_before_the_script_runs() {
    for (args, expected) in [
        (&["deploy"][..], "required arguments were not provided"),
        (&["deploy", "prod", "many"][..], "`many` is not a whole number"),
        (&["deploy", "prod", "--region", "asia"][..], "possible values: us, eu"),
        (&["deploy", "prod", "--bogus"][..], "unexpected argument '--bogus'"),
        (&["deploy", "prod", "1", "extra"][..], "unexpected argument 'extra'"),
    ] {
        let run = runt(DEPLOY, args);
        assert_eq!(run.status, 2, "{args:?}");
        assert_eq!(run.stdout, "", "{args:?} ran the script");
        assert!(run.stderr.contains(expected), "{args:?} gave: {}", run.stderr);
    }
}

#[test]
fn extra_arguments_go_through_after_a_double_dash() {
    let run = runt(DEPLOY, &["deploy", "prod", "--", "--bogus", "x"]);
    assert_eq!(run.stdout, "env=prod count=1 tag=latest region=unset dry=unset argv=[prod 1 --bogus x]\n", "{}", run.stderr);
}

#[test]
fn negative_numbers_are_values_not_flags() {
    let run = runt(DEPLOY, &["deploy", "prod", "-5"]);
    assert_eq!(run.stdout, "env=prod count=-5 tag=latest region=unset dry=unset argv=[prod -5]\n", "{}", run.stderr);
}

#[test]
fn help_lists_declared_arguments() {
    let run = runt(DEPLOY, &["deploy", "--help"]);
    assert_eq!(run.status, 0);
    for expected in [
        "Usage: runt deploy [OPTIONS] <env> [count]",
        "<env>      where to deploy to",
        "how many copies [default: 1]",
        "--tag <tag>        image tag to deploy [default: latest]",
        "--region <region>  which region [possible values: us, eu]",
        "-n, --dry-run          print what would happen",
    ] {
        assert!(run.stdout.contains(expected), "missing {expected:?} in:\n{}", run.stdout);
    }
    assert!(!run.stdout.contains("npm"), "{}", run.stdout);
}

#[test]
fn variadic_values_are_arguments_and_one_per_line_in_the_variable() {
    let runtfile = "# runt\n\n## Send\n\n- `files...`: files to send\n\n```bash\nprintf '[%s]' \"$@\"; echo; echo \"$runt_files\"\n```\n";
    let run = runt(runtfile, &["send", "a", "b c", "d"]);
    assert_eq!(run.stdout, "[a][b c][d]\na\nb c\nd\n", "{}", run.stderr);

    let none = runt(runtfile, &["send"]);
    assert_eq!(none.status, 2);
}

#[test]
fn declared_arguments_reach_other_languages() {
    if !installed(PYTHON) {
        eprintln!("skipped: {PYTHON} is not installed");
        return;
    }
    let runtfile = "# runt\n\n## Go\n\n- `name`: who\n- `--loud`: shout\n\n```python\nimport os, sys\nprint(os.environ['runt_name'], os.environ.get('runt_loud'), sys.argv[1:])\n```\n";
    let run = runt(runtfile, &["go", "ada", "--loud"]);
    assert_eq!(run.stdout, "ada true ['ada']\n", "{}", run.stderr);
}

#[test]
fn a_command_with_arguments_can_still_have_subcommands() {
    let runtfile = "# runt\n\n## Build\n\n- `target`: what to build\n\n```bash\necho \"build $runt_target\"\n```\n\n### Docs\n\n```bash\necho docs\n```\n";
    assert_eq!(runt(runtfile, &["build", "web"]).stdout, "build web\n");
    let docs = runt(runtfile, &["build", "docs"]);
    assert_eq!(docs.stdout, "docs\n", "{}", docs.stderr);
}

#[test]
fn commands_without_declarations_still_pass_everything_through() {
    let runtfile = "# runt\n\n## Go\n\n- just a note\n- `make` must be installed\n\n```bash\nprintf '[%s]' \"$@\"\n```\n";
    let run = runt(runtfile, &["go", "--anything", "x"]);
    assert_eq!(run.stdout, "[--anything][x]", "{}", run.stderr);
}

#[test]
fn a_bad_declaration_is_reported_with_its_command() {
    let run = runt("# runt\n\n## Go\n\n- `<n: integer>`: how many\n\n```bash\ntrue\n```\n", &["--help"]);
    assert_eq!(run.status, 1);
    assert!(run.stderr.contains("Can't read the argument `<n: integer>` of `go`"), "{}", run.stderr);
}

// ---- colour ----

fn runt_with_env(runtfile: &str, args: &[&str], env: &[(&str, &str)]) -> Run {
    let dir = tempfile::tempdir().unwrap();
    fs::write(dir.path().join("Runtfile"), runtfile).unwrap();
    Command::new(env!("CARGO_BIN_EXE_runt"))
        .args(args)
        // Start from a known state, whatever the environment running the tests has.
        .env_remove("NO_COLOR")
        .env_remove("CLICOLOR_FORCE")
        .envs(env.iter().copied())
        .current_dir(dir.path())
        .output()
        .unwrap()
        .into()
}

const ESCAPE: &str = "\u{1b}[";

#[test]
fn output_is_plain_when_it_is_not_going_to_a_terminal() {
    let help = runt_with_env(DEPLOY, &["deploy", "--help"], &[]);
    assert!(!help.stdout.contains(ESCAPE), "{:?}", help.stdout);

    let usage_error = runt_with_env(DEPLOY, &["deploy"], &[]);
    assert!(!usage_error.stderr.contains(ESCAPE), "{:?}", usage_error.stderr);

    let own_error = runt_with_env("# One\n\n# Two\n", &["--help"], &[]);
    assert!(own_error.stderr.starts_with("error: "), "{:?}", own_error.stderr);
}

#[test]
fn help_and_errors_are_coloured_when_colour_is_forced() {
    let force = [("CLICOLOR_FORCE", "1")];

    let help = runt_with_env(DEPLOY, &["deploy", "--help"], &force);
    assert!(help.stdout.contains(ESCAPE), "{:?}", help.stdout);
    // The text is all still there underneath.
    assert!(help.stdout.contains("where to deploy to"));

    // Errors from clap and errors from runt both get a coloured label.
    let usage_error = runt_with_env(DEPLOY, &["deploy"], &force);
    assert!(usage_error.stderr.contains(ESCAPE), "{:?}", usage_error.stderr);
    let own_error = runt_with_env("# One\n\n# Two\n", &["--help"], &force);
    assert!(own_error.stderr.contains(ESCAPE), "{:?}", own_error.stderr);
    assert!(own_error.stderr.contains("only have one `#` title"));
}

#[test]
fn no_color_turns_colour_off() {
    let env = [("CLICOLOR_FORCE", "1"), ("NO_COLOR", "1")];
    let help = runt_with_env(DEPLOY, &["deploy", "--help"], &env);
    assert!(!help.stdout.contains(ESCAPE), "{:?}", help.stdout);
    let own_error = runt_with_env("# One\n\n# Two\n", &["--help"], &env);
    assert!(!own_error.stderr.contains(ESCAPE), "{:?}", own_error.stderr);
}

#[test]
fn a_scripts_own_output_is_never_touched() {
    // Colour a script prints passes through as it is, forced or not.
    let runtfile = one_command("bash", r"printf '\033[31mred\033[0m\n'");
    for env in [&[][..], &[("NO_COLOR", "1")][..]] {
        let run = runt_with_env(&runtfile, &["go"], env);
        assert_eq!(run.stdout, "\u{1b}[31mred\u{1b}[0m\n");
    }
}

// ---- several code blocks ----

#[test]
fn several_code_blocks_run_in_order() {
    let runtfile = "# runt\n\n## Go\n\n```bash\necho one $1\n```\n\nSome prose between them.\n\n```sh\necho two $1\n```\n\n```bash\necho three $1\n```\n";
    let run = runt(runtfile, &["go", "x"]);
    assert_eq!(run.status, 0, "{}", run.stderr);
    assert_eq!(run.stdout, "one x\ntwo x\nthree x\n");
}

#[test]
fn code_blocks_can_be_in_different_languages() {
    if !installed(PYTHON) {
        eprintln!("skipped: {PYTHON} is not installed");
        return;
    }
    let runtfile = "# runt\n\n## Go\n\n- `name`: who\n\n```bash\necho \"bash $runt_name\"\n```\n\n```python\nimport os\nprint('python', os.environ['runt_name'])\n```\n";
    let run = runt(runtfile, &["go", "ada"]);
    assert_eq!(run.stdout, "bash ada\npython ada\n", "{}", run.stderr);
}

#[test]
fn a_failing_block_stops_the_rest_and_sets_the_status() {
    let runtfile = "# runt\n\n## Go\n\n```bash\necho one\n```\n\n```bash\necho two; exit 4\n```\n\n```bash\necho three\n```\n";
    let run = runt(runtfile, &["go"]);
    assert_eq!(run.status, 4);
    assert_eq!(run.stdout, "one\ntwo\n");
}

#[test]
fn an_unknown_language_in_a_later_block_stops_anything_from_running() {
    let runtfile = "# runt\n\n## Go\n\n```bash\necho one\n```\n\n```brainfuck\n+++\n```\n";
    let run = runt(runtfile, &["go"]);
    assert_eq!(run.status, 1);
    assert_eq!(run.stdout, "", "the first block ran");
    assert!(run.stderr.contains("No interpreter is known for `brainfuck`"), "{}", run.stderr);
}

#[test]
fn an_empty_code_block_is_not_code() {
    // Only an empty block: the command is a group, as if it had none.
    let run = runt("# runt\n\n## Go\n\nNothing yet\n\n```bash\n```\n", &["go"]);
    assert_eq!(run.status, 2);

    // Beside a real block, it is skipped.
    let run = runt("# runt\n\n## Go\n\n```bash\n\n```\n\n```bash\necho ran\n```\n", &["go"]);
    assert_eq!(run.stdout, "ran\n", "{}", run.stderr);
}

// ---- exit statuses ----

#[cfg(unix)]
#[test]
fn a_script_ended_by_a_signal_reports_128_plus_the_signal() {
    for (signal, expected) in [("TERM", 143), ("INT", 130), ("KILL", 137)] {
        let run = runt(&one_command("bash", &format!("kill -{signal} $$; sleep 5")), &["go"]);
        assert_eq!(run.status, expected, "{signal}: {}", run.stderr);
    }
}

#[cfg(unix)]
#[test]
fn runt_outlives_an_interrupt_to_report_it_and_clean_up() {
    // Ctrl-C goes to runt and the script together. The script prints where
    // it lives, then both are interrupted: runt first.
    let code = r#"echo "$0"; kill -INT $PPID; sleep 0.3; kill -INT $$; sleep 5"#;
    let run = runt(&one_command("bash", code), &["go"]);
    assert_eq!(run.status, 130, "{}", run.stderr);

    let script = run.stdout.trim();
    assert!(script.contains("runt-"), "{script}");
    assert!(!Path::new(script).exists(), "left behind: {script}");
}

#[cfg(unix)]
#[test]
fn an_interpreter_that_is_not_executable_reports_126() {
    use std::os::unix::fs::PermissionsExt;

    let dir = tempfile::tempdir().unwrap();
    let not_a_program = dir.path().join("not-a-program");
    fs::write(&not_a_program, "just text").unwrap();
    fs::set_permissions(&not_a_program, fs::Permissions::from_mode(0o644)).unwrap();
    fs::write(
        dir.path().join("Runtfile"),
        format!("---\ninterpreters:\n  python: [\"{}\"]\n---\n\n# runt\n\n## Go\n\n```python\npass\n```\n", not_a_program.display()),
    )
    .unwrap();

    let run: Run = Command::new(env!("CARGO_BIN_EXE_runt"))
        .arg("go")
        .current_dir(dir.path())
        .output()
        .unwrap()
        .into();
    assert_eq!(run.status, 126, "{}", run.stderr);
    assert!(run.stderr.contains("It isn't executable."), "{}", run.stderr);
}

// ---- a Runtfile that can't be read ----

fn runt_in_dir(dir: &Path, args: &[&str]) -> Run {
    Command::new(env!("CARGO_BIN_EXE_runt"))
        .args(args)
        .current_dir(dir)
        .output()
        .unwrap()
        .into()
}

#[test]
fn a_runtfile_that_is_not_text_is_reported() {
    let dir = tempfile::tempdir().unwrap();
    fs::write(dir.path().join("Runtfile"), [0xff, 0xfe, 0x00, 0x41]).unwrap();

    let run = runt_in_dir(dir.path(), &["go"]);
    assert_eq!(run.status, 1);
    assert!(run.stderr.contains("error: Couldn't read the Runtfile"), "{}", run.stderr);
    assert!(run.stderr.contains("caused by: "), "{}", run.stderr);
    assert!(run.stderr.contains("UTF-8"), "{}", run.stderr);
}

#[cfg(unix)]
#[test]
fn a_runtfile_without_read_permission_is_reported() {
    use std::os::unix::fs::PermissionsExt;

    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("Runtfile");
    fs::write(&file, one_command("bash", "true")).unwrap();
    fs::set_permissions(&file, fs::Permissions::from_mode(0o000)).unwrap();
    if fs::read(&file).is_ok() {
        eprintln!("skipped: running as a user that can read anything");
        return;
    }

    let run = runt_in_dir(dir.path(), &["go"]);
    assert_eq!(run.status, 1);
    assert!(run.stderr.contains("Couldn't read the Runtfile"), "{}", run.stderr);
    assert!(run.stderr.contains("ermission denied"), "{}", run.stderr);
}

// ---- Windows line endings ----

#[test]
fn a_runtfile_with_windows_line_endings_runs() {
    let runtfile = "# runt\r\n\r\n## Go\r\n\r\nDo it\r\n\r\n- `name`: who\r\n\r\n```bash\r\nif [ -n \"$runt_name\" ]; then\r\n  echo \"Hello $runt_name\"\r\nfi\r\n```\r\n";
    let run = runt(runtfile, &["go", "ada"]);
    assert_eq!(run.status, 0, "{}", run.stderr);
    assert_eq!(run.stdout, "Hello ada\n");

    let help = runt(runtfile, &["--help"]);
    assert!(help.stdout.contains("go    Do it\n"), "{:?}", help.stdout);
}

// ---- PowerShell and cmd ----

#[test]
fn pwsh_block_runs_wherever_powershell_7_is_installed() {
    if !installed("pwsh") {
        eprintln!("skipped: pwsh is not installed");
        return;
    }
    let runtfile = "# runt\n\n## Go\n\n- `name`: who\n\n```pwsh\nWrite-Output \"Hello $($args[0]) and $env:runt_name\"\nexit 3\n```\n";
    let run = runt(runtfile, &["go", "ada"]);
    assert_eq!(run.stdout, "Hello ada and ada\n", "{}", run.stderr);
    assert_eq!(run.status, 3);
}

#[cfg(windows)]
#[test]
fn powershell_block_runs_with_windows_powershell() {
    // $PSVersionTable tells Windows PowerShell (5) apart from PowerShell 7.
    let runtfile = "# runt\n\n## Go\n\n- `name`: who\n- `--loud`: shout\n\n```powershell\nWrite-Output \"Hello $($args[0]), $env:runt_name, loud=$env:runt_loud, v$($PSVersionTable.PSVersion.Major)\"\n```\n";
    let run = runt(runtfile, &["go", "ada", "--loud"]);
    assert_eq!(run.status, 0, "{}", run.stderr);
    assert_eq!(run.stdout, "Hello ada, ada, loud=true, v5\n");

    // `ps1` is the same language.
    let alias = runt(&one_command("ps1", "Write-Output \"alias $($args[0])\""), &["go", "x"]);
    assert_eq!(alias.stdout, "alias x\n", "{}", alias.stderr);
}

#[cfg(windows)]
#[test]
fn powershell_exit_status_and_errors_come_through() {
    let run = runt(&one_command("powershell", "Write-Output before\nexit 7"), &["go"]);
    assert_eq!((run.status, run.stdout.as_str()), (7, "before\n"), "{}", run.stderr);

    let thrown = runt(&one_command("powershell", "throw 'it broke'"), &["go"]);
    assert_ne!(thrown.status, 0);
    assert!(thrown.stderr.contains("it broke"), "{}", thrown.stderr);
}

#[cfg(windows)]
#[test]
fn powershell_scripts_keep_characters_outside_ascii() {
    // Windows PowerShell misreads a script without a byte-order mark, and
    // would count this one character as two.
    let run = runt(&one_command("powershell", "Write-Output ('é'.Length)"), &["go"]);
    assert_eq!(run.stdout, "1\n", "{}", run.stderr);
}

#[cfg(windows)]
#[test]
fn cmd_block_runs_as_a_batch_file() {
    let runtfile = "# runt\n\n## Go\n\n- `name`: who\n\n```cmd\necho Hello %1 and %runt_name%\n```\n";
    let run = runt(runtfile, &["go", "ada"]);
    assert_eq!(run.status, 0, "{}", run.stderr);
    // Only what the script echoes: the commands themselves aren't printed.
    assert_eq!(run.stdout, "Hello ada and ada\n");

    for alias in ["bat", "batch"] {
        let run = runt(&one_command(alias, "echo alias %1"), &["go", "x"]);
        assert_eq!(run.stdout, "alias x\n", "{alias}: {}", run.stderr);
    }
}

#[cfg(windows)]
#[test]
fn cmd_block_gets_arguments_with_spaces_whole() {
    let run = runt(&one_command("cmd", "echo [%~1][%~2]"), &["go", "two words", "three"]);
    assert_eq!(run.stdout, "[two words][three]\n", "{}", run.stderr);
}

#[cfg(windows)]
#[test]
fn cmd_block_supports_labels_and_exit_statuses() {
    // `goto` needs Windows line endings in the file, whatever the Runtfile has.
    let code = "goto :skip\necho not this\n:skip\necho reached\nexit /b 5";
    let run = runt(&one_command("cmd", code), &["go"]);
    assert_eq!((run.status, run.stdout.as_str()), (5, "reached\n"), "{}", run.stderr);
}

#[cfg(not(windows))]
#[test]
fn cmd_block_is_refused_away_from_windows() {
    let run = runt(&one_command("cmd", "echo hi"), &["go"]);
    assert_eq!(run.status, 1);
    assert_eq!(run.stdout, "");
    assert!(run.stderr.contains("`cmd` code block, which only runs on Windows"), "{}", run.stderr);

    // Unless the Runtfile says what to run it with.
    let overridden = runt(&one_command("cmd sh", "echo hi"), &["go"]);
    assert!(!overridden.stderr.contains("only runs on Windows"), "{}", overridden.stderr);
}
