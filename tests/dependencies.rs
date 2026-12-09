//! Dependencies: `- Depends on: [Build](#build)` and what it runs.

use std::collections::HashMap;
use std::fs;
use std::process::Command;

use runt::deps::{anchor, split, Piece};

struct Run {
    status: i32,
    stdout: String,
    stderr: String,
}

fn runt(runtfile: &str, args: &[&str]) -> Run {
    let dir = tempfile::tempdir().unwrap();
    fs::write(dir.path().join("Runtfile"), runtfile).unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_runt"))
        .args(args)
        .current_dir(dir.path())
        .env("NO_COLOR", "1")
        .output()
        .unwrap();
    Run {
        status: output.status.code().unwrap(),
        stdout: String::from_utf8(output.stdout).unwrap().replace("\r\n", "\n"),
        stderr: String::from_utf8(output.stderr).unwrap().replace("\r\n", "\n"),
    }
}

/// A command that echoes its name, the arguments it got and any extra
/// lines of Markdown (dependencies, declarations) under its heading.
fn command(heading: &str, lines: &str) -> String {
    let name = heading.trim_start_matches('#').trim().to_lowercase();
    format!("{heading}\n\n{lines}\n\n```bash\necho \"{name} $*\"\n```\n\n")
}

fn ok(run: &Run) {
    assert_eq!(run.status, 0, "stdout:\n{}\nstderr:\n{}", run.stdout, run.stderr);
}

fn fails_with(run: &Run, message: &str) {
    assert_ne!(run.status, 0, "expected a failure, got:\n{}", run.stdout);
    assert!(
        run.stderr.contains(message),
        "expected `{message}` in:\n{}",
        run.stderr
    );
}

#[test]
fn dependencies_run_first_in_order() {
    let file = [
        command("## Build", ""),
        command("## Test", ""),
        command("## Deploy", "- Depends on: [Build](#build), [Test](#test)"),
    ]
    .concat();
    let run = runt(&file, &["deploy"]);
    ok(&run);
    assert_eq!(run.stdout, "build \ntest \ndeploy \n");
}

#[test]
fn dependencies_of_dependencies_run_before_them() {
    let file = [
        command("## Fetch", ""),
        command("## Build", "- Depends on: [Fetch](#fetch)"),
        command("## Deploy", "- Depends on: [Build](#build)"),
    ]
    .concat();
    let run = runt(&file, &["deploy"]);
    ok(&run);
    assert_eq!(run.stdout, "fetch \nbuild \ndeploy \n");
}

#[test]
fn a_shared_dependency_runs_once() {
    let file = [
        command("## Build", ""),
        command("## Test", "- Depends on: [Build](#build)"),
        command("## Deploy", "- Depends on: [Build](#build), [Test](#test)"),
    ]
    .concat();
    let run = runt(&file, &["deploy"]);
    ok(&run);
    assert_eq!(run.stdout, "build \ntest \ndeploy \n");
}

#[test]
fn different_arguments_are_different_runs() {
    let file = [
        command("## Build", ""),
        command("## Deploy", "- Depends on: [Build](#build), [Build](#build) `--release`, [Build](#build)"),
    ]
    .concat();
    let run = runt(&file, &["deploy"]);
    ok(&run);
    assert_eq!(run.stdout, "build \nbuild --release\ndeploy \n");
}

#[test]
fn several_lists_add_up() {
    let file = [
        command("## A", ""),
        command("## B", ""),
        command("## Go", "- Depends on: [A](#a)\n- Depends on: [B](#b)"),
    ]
    .concat();
    let run = runt(&file, &["go"]);
    ok(&run);
    assert_eq!(run.stdout, "a \nb \ngo \n");
}

#[test]
fn link_text_is_only_for_display() {
    let file = [
        command("## Build", ""),
        command("## Go", "- Depends on: [the build step](#build)"),
    ]
    .concat();
    let run = runt(&file, &["go"]);
    ok(&run);
    assert_eq!(run.stdout, "build \ngo \n");
}

#[test]
fn other_links_are_not_dependencies() {
    let file = [
        command("## Build", ""),
        command("## Go", "See [Build](#build) for details.\n\n- Read [Build](#build) first"),
    ]
    .concat();
    let run = runt(&file, &["go"]);
    ok(&run);
    assert_eq!(run.stdout, "go \n");
}

#[test]
fn a_failing_dependency_stops_everything_with_its_status() {
    let file = format!(
        "## Broken\n\n```bash\necho broken\nexit 3\n```\n\n{}{}",
        command("## After", ""),
        command("## Go", "- Depends on: [Broken](#broken), [After](#after)"),
    );
    let run = runt(&file, &["go"]);
    assert_eq!(run.status, 3);
    assert_eq!(run.stdout, "broken\n");
}

#[test]
fn literal_arguments_are_split_like_a_shell() {
    let file = [
        command("## Say", ""),
        command("## Go", r#"- Depends on: [Say](#say) `one "two words" 'three $HOME' four\ five`"#),
    ]
    .concat();
    let file = file.replace("echo \"say $*\"", "printf '[%s]' \"$@\"; echo");
    let run = runt(&file, &["go"]);
    ok(&run);
    assert_eq!(run.stdout, "[one][two words][three $HOME][four five]\ngo \n");
}

#[test]
fn literal_arguments_are_checked_against_declarations() {
    let file = [
        command("## Build", "- `--release`: optimise"),
        command("## Deploy", "- Depends on: [Build](#build) `--relase`"),
        command("## Other", ""),
    ]
    .concat();
    // A mistake is found whichever command is run.
    let run = runt(&file, &["other"]);
    fails_with(&run, "`deploy` depends on `build --relase`, which can't run with those arguments");
    assert!(run.stderr.contains("--relase"), "{}", run.stderr);
}

#[test]
fn literal_arguments_fill_declared_arguments() {
    let file = "\
## Build

- `--release`: optimise

```bash
echo \"build release=$runt_release\"
```

## Push

- `env`
- `--tag <tag>`

```bash
echo \"push $1 env=$runt_env tag=$runt_tag\"
```

## Deploy

Ship the current branch

- Depends on: [Build](#build) `--release`, [Push](#push) `{env} --tag=foo`
- `env`: where to deploy to

```bash
echo \"deploy $runt_env\"
```
";
    let run = runt(file, &["deploy", "prod"]);
    ok(&run);
    assert_eq!(
        run.stdout,
        "build release=true\npush prod env=prod tag=foo\ndeploy prod\n"
    );
}

#[test]
fn a_literal_can_fill_a_required_positional() {
    let file = [
        command("## Push", "- `env`: where"),
        command("## Go", "- Depends on: [Push](#push) `staging`"),
    ]
    .concat();
    let run = runt(&file, &["go"]);
    ok(&run);
    assert_eq!(run.stdout, "push staging\ngo \n");
}

#[test]
fn a_missing_required_argument_is_reported() {
    let file = [
        command("## Push", "- `env`: where"),
        command("## Deploy", "- Depends on: [Push](#push)"),
    ]
    .concat();
    let run = runt(&file, &["deploy"]);
    fails_with(&run, "`deploy` depends on `push`, which can't run with those arguments");
}

const FORWARDING: &str = "\
## Show

- `first`
- `--tag <tag>`
- `--mode <mode>`
- `--fast`
- `rest...`

```bash
echo \"show $* tag=${runt_tag-unset} mode=${runt_mode-unset} fast=${runt_fast-unset}\"
```

## Go

- Depends on: [Show](#show) `{env} {--tag} --mode={mode} {--fast} {files...}`
- `env`
- `files...`
- `--tag <tag = latest>`
- `--mode <mode>`
- `--fast`

```bash
echo \"go $*\"
```
";

#[test]
fn references_pass_on_the_commands_own_arguments() {
    let run = runt(FORWARDING, &["go", "prod", "a", "b", "--mode", "quick", "--fast", "--tag", "v2"]);
    ok(&run);
    assert_eq!(
        run.stdout,
        "show prod a b tag=v2 mode=quick fast=true\ngo prod a b\n"
    );
}

#[test]
fn references_to_unset_values_are_left_out() {
    // `--tag` has a default, so it's passed on; `--mode` and `--fast` aren't.
    let run = runt(FORWARDING, &["go", "prod", "a"]);
    ok(&run);
    assert_eq!(
        run.stdout,
        "show prod a tag=latest mode=unset fast=unset\ngo prod a\n"
    );
}

#[test]
fn forwarded_arguments_are_checked_before_anything_runs() {
    let file = [
        command("## Build", "- `--level <level: int>`"),
        command("## First", ""),
        command(
            "## Go",
            "- Depends on: [First](#first), [Build](#build) `--level={level}`\n- `level`",
        ),
    ]
    .concat();
    let run = runt(&file, &["go", "high"]);
    fails_with(&run, "`go` depends on `build --level=high`, which can't run");
    assert_eq!(run.stdout, "", "nothing should have run");
}

#[test]
fn dependencies_without_declarations_get_arguments_as_they_are() {
    let file = [
        command("## Test", ""),
        command("## Go", "- Depends on: [Test](#test) `--nocapture -- --exact {name}`\n- `name`"),
    ]
    .concat();
    let run = runt(&file, &["go", "parses"]);
    ok(&run);
    assert_eq!(run.stdout, "test --nocapture -- --exact parses\ngo parses\n");
}

#[test]
fn subcommands_can_be_dependencies() {
    let file = format!(
        "## Db\n\n{}{}{}",
        command("### Up", ""),
        command("### Seed", "- Depends on: [Up](#up)"),
        command("## Go", "- Depends on: [Seed](#seed)"),
    );
    let run = runt(&file, &["go"]);
    ok(&run);
    assert_eq!(run.stdout, "up \nseed \ngo \n");
}

#[test]
fn repeated_headings_are_told_apart_like_github() {
    let file = format!(
        "## Web\n\n{}## Api\n\n{}{}",
        command("### Up", ""),
        command("### Up", "").replace("echo \"up", "echo \"api up"),
        command("## Go", "- Depends on: [Api up](#up-1)"),
    );
    let run = runt(&file, &["go"]);
    ok(&run);
    assert_eq!(run.stdout, "api up \ngo \n");
}

#[test]
fn help_lists_dependencies() {
    let file = [
        command("## Build", "- `--release`"),
        command("## Test", ""),
        command(
            "## Deploy",
            "Ship it\n\n- Depends on: [Build](#build) `{--release}`, [Test](#test)\n- `--release`",
        ),
    ]
    .concat();
    let run = runt(&file, &["deploy", "--help"]);
    ok(&run);
    assert!(
        run.stdout.starts_with("Ship it\n\nDepends on: build {--release}, test\n\nUsage: runt deploy"),
        "{}",
        run.stdout
    );
}

#[test]
fn help_lists_dependencies_without_a_description() {
    let file = [
        command("## Build", ""),
        command("## Deploy", "- Depends on: [Build](#build)"),
    ]
    .concat();
    let run = runt(&file, &["deploy", "-h"]);
    ok(&run);
    assert!(
        run.stdout.starts_with("Depends on: build\n\nUsage: runt deploy"),
        "{}",
        run.stdout
    );
}

#[test]
fn an_unknown_link_is_an_error() {
    let file = [command("## Build", ""), command("## Go", "- Depends on: [Biuld](#biuld)")].concat();
    fails_with(
        &runt(&file, &["build"]),
        "The dependency link `#biuld` of `go` doesn't match any command's heading.",
    );
}

#[test]
fn a_link_to_another_file_is_an_error() {
    let file = command("## Go", "- Depends on: [Setup](other.md#setup)");
    fails_with(&runt(&file, &["go"]), "the link `other.md#setup` doesn't point to a heading in this Runtfile");
}

#[test]
fn a_group_cant_be_a_dependency() {
    let file = format!("## Db\n\n{}{}", command("### Up", ""), command("## Go", "- Depends on: [Db](#db)"));
    fails_with(&runt(&file, &["go"]), "`go` depends on `db`, which has no code block to run.");
}

#[test]
fn a_group_cant_have_dependencies() {
    let file = format!(
        "{}## Db\n\n- Depends on: [Build](#build)\n\n{}",
        command("## Build", ""),
        command("### Up", "")
    );
    fails_with(&runt(&file, &["build"]), "`db` has dependencies but no code block to run after them.");
}

#[test]
fn a_loop_is_an_error() {
    let file = [
        command("## Build", "- Depends on: [Deploy](#deploy)"),
        command("## Test", "- Depends on: [Build](#build)"),
        command("## Deploy", "- Depends on: [Test](#test)"),
    ]
    .concat();
    fails_with(
        &runt(&file, &["test"]),
        "These commands depend on each other in a loop, so none could run first: build → deploy → test → build.",
    );
}

#[test]
fn depending_on_itself_is_a_loop() {
    let file = command("## Go", "- Depends on: [Go](#go)");
    fails_with(&runt(&file, &["go"]), "in a loop, so none could run first: go → go.");
}

#[test]
fn a_reference_must_be_declared() {
    let file = [command("## Build", ""), command("## Go", "- Depends on: [Build](#build) `{--release}`")].concat();
    fails_with(
        &runt(&file, &["go"]),
        "In the dependencies of `go`: `{--release}` refers to an argument it doesn't declare.",
    );
}

#[test]
fn references_must_fit_what_they_refer_to() {
    let cases = [
        ("`{--env}`", "`{--env}` refers to the positional `env`. Write `{env}` to pass its value"),
        ("`{files}`", "`files` takes several values. Write `{files...}` to pass them all"),
        ("`{env...}`", "`{env...}` is for arguments that take several values. Write `{env}`"),
        ("`x{files...}`", "`{files...}` stands for several arguments, so it can't be part of a larger one"),
        ("`--x{--tag}`", "`{--tag}` stands for a whole option, so it has to be an argument on its own"),
    ];
    for (args, message) in cases {
        let file = [
            command("## Build", ""),
            command(
                "## Go",
                &format!("- Depends on: [Build](#build) {args}\n- `env`\n- `files...`\n- `--tag <tag>`"),
            ),
        ]
        .concat();
        fails_with(&runt(&file, &["go"]), message);
    }
}

#[test]
fn unreadable_lists_are_errors() {
    let cases = [
        ("- Depends on: build", "expected a link to a command, found `build`"),
        ("- Depends on:", "no commands are linked after `Depends on:`"),
        ("- Depends on: [Build](#build) and [Test](#test)", "expected a comma and another link, found `and`"),
        ("- Depends on: `--release` [Build](#build)", "the arguments `--release` don't follow a link"),
        ("- Depends on: [Build](#build) `\"open`", "a double quote isn't closed"),
        ("- Depends on: [Build](#build) `{oops`", "`{oops` has no closing brace"),
    ];
    for (line, message) in cases {
        let file = [command("## Build", ""), command("## Test", ""), command("## Go", line)].concat();
        fails_with(&runt(&file, &["go"]), message);
    }
}

#[test]
fn splitting() {
    let words = split(r#"a "b c" 'd {e}' {{f}} g\ h "" {env}"#).unwrap();
    let text = |s: &str| vec![Piece::Text(s.to_string())];
    assert_eq!(
        words,
        vec![
            text("a"),
            text("b c"),
            text("d {e}"),
            text("{f}"),
            text("g h"),
            vec![],
            vec![Piece::Value("env".to_string())],
        ]
    );
    assert_eq!(
        split("--tag={tag}").unwrap(),
        vec![vec![Piece::Text("--tag=".to_string()), Piece::Value("tag".to_string())]]
    );
    assert!(split("}").is_err());
    assert!(split("'open").is_err());
}

#[test]
fn anchors_follow_github() {
    let mut taken = HashMap::new();
    assert_eq!(anchor("Build", &mut taken), "build");
    assert_eq!(anchor("Run Migrations!", &mut taken), "run-migrations");
    assert_eq!(anchor("C++ and  Rust", &mut taken), "c-and--rust");
    assert_eq!(anchor("snake_case", &mut taken), "snake_case");
    assert_eq!(anchor("Build", &mut taken), "build-1");
    assert_eq!(anchor("Build", &mut taken), "build-2");
}
