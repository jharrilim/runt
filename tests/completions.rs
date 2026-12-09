//! Shell completions: what runt suggests, and the scripts that ask it.

use std::fs;
use std::path::Path;
use std::process::Command;

use runt::compile::build_cli_from_runtfile;
use runt::completions::{complete, Candidate};
use runt::parser::parse;

const RUNTFILE: &str = r#"# My Project

## Hello

Say hello to someone

```bash
echo hi
```

## Db

Work with the local database

### Seed

Fill the database

```bash
echo seeded
```

## Deploy

Ship it.

More detail that should not appear beside the command.

- `<env: staging|prod>`: where to deploy to
- `[note]`: a note for the log
- `--tag <tag = latest>`: image tag
- `--region <us|eu>`: which region
- `-n, --dry-run`: print only

```bash
echo deploy
```
"#;

fn suggest(words: &[&str]) -> Vec<String> {
    let cli = build_cli_from_runtfile(&parse(RUNTFILE).unwrap());
    let words: Vec<String> = words.iter().map(|word| word.to_string()).collect();
    complete(&cli, &words)
        .into_iter()
        .map(|candidate| candidate.value)
        .collect()
}

#[test]
fn suggests_commands() {
    assert_eq!(suggest(&[""]), ["hello", "db", "deploy", "help"]);
    assert_eq!(suggest(&["d"]), ["db", "deploy"]);
    assert_eq!(suggest(&["x"]), Vec::<String>::new());
}

#[test]
fn suggests_subcommands() {
    assert_eq!(suggest(&["db", ""]), ["seed", "help"]);
    assert_eq!(suggest(&["db", "s"]), ["seed"]);
}

#[test]
fn suggests_options_once_a_dash_is_typed() {
    assert_eq!(
        suggest(&["-"]),
        ["--file", "--completions", "--mcp", "--interactive", "--help", "--version"]
    );
    assert_eq!(
        suggest(&["deploy", "-"]),
        ["--tag", "--region", "--dry-run", "--help"]
    );
    assert_eq!(suggest(&["deploy", "--r"]), ["--region"]);
}

#[test]
fn suggests_the_choices_of_an_option() {
    assert_eq!(suggest(&["deploy", "--region", ""]), ["us", "eu"]);
    assert_eq!(suggest(&["deploy", "--region", "e"]), ["eu"]);
    // An option without choices has nothing to offer, so the shell falls
    // back to file names.
    assert_eq!(suggest(&["deploy", "--tag", ""]), Vec::<String>::new());
    assert_eq!(suggest(&["--completions", ""]), ["bash", "zsh", "fish"]);
}

#[test]
fn suggests_the_choices_of_a_positional() {
    assert_eq!(suggest(&["deploy", ""]), ["staging", "prod"]);
    assert_eq!(suggest(&["deploy", "p"]), ["prod"]);
    // The second positional has no choices.
    assert_eq!(suggest(&["deploy", "prod", ""]), Vec::<String>::new());
}

#[test]
fn options_and_their_values_do_not_count_as_positionals() {
    assert_eq!(suggest(&["deploy", "--tag", "v1", ""]), ["staging", "prod"]);
    assert_eq!(suggest(&["deploy", "--tag=v1", ""]), ["staging", "prod"]);
    assert_eq!(suggest(&["deploy", "-n", ""]), ["staging", "prod"]);
    assert_eq!(suggest(&["deploy", "--dry-run", "--region", "eu", "s"]), ["staging"]);
}

#[test]
fn suggests_nothing_after_a_double_dash() {
    assert_eq!(suggest(&["deploy", "prod", "--", ""]), Vec::<String>::new());
    assert_eq!(suggest(&["deploy", "prod", "--", "-"]), Vec::<String>::new());
}

#[test]
fn candidates_carry_a_one_line_description() {
    let cli = build_cli_from_runtfile(&parse(RUNTFILE).unwrap());
    let candidates = complete(&cli, &["de".to_string()]);
    assert_eq!(
        candidates,
        [Candidate {
            value: "deploy".to_string(),
            help: "Ship it.".to_string()
        }]
    );
    assert_eq!(candidates[0].render("bash"), "deploy");
    assert_eq!(candidates[0].render("zsh"), "deploy:Ship it.");
    assert_eq!(candidates[0].render("fish"), "deploy\tShip it.");
}

// ---- through the binary ----

fn runt_in(dir: &Path, args: &[&str]) -> (i32, String, String) {
    let output = Command::new(env!("CARGO_BIN_EXE_runt"))
        .args(args)
        .current_dir(dir)
        .output()
        .unwrap();
    (
        output.status.code().unwrap(),
        String::from_utf8(output.stdout).unwrap().replace("\r\n", "\n"),
        String::from_utf8(output.stderr).unwrap().replace("\r\n", "\n"),
    )
}

fn project() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    fs::write(dir.path().join("Runtfile"), RUNTFILE).unwrap();
    fs::create_dir_all(dir.path().join("sub/dir")).unwrap();
    dir
}

#[test]
fn the_complete_command_answers_each_shell() {
    let dir = project();
    let (status, stdout, _) = runt_in(dir.path(), &["__complete", "bash", "--", "d"]);
    assert_eq!(status, 0);
    assert_eq!(stdout, "db\ndeploy\n");

    let (_, zsh, _) = runt_in(dir.path(), &["__complete", "zsh", "--", "d"]);
    assert_eq!(zsh, "db:Work with the local database\ndeploy:Ship it.\n");

    let (_, fish, _) = runt_in(dir.path(), &["__complete", "fish", "--", "db", ""]);
    assert_eq!(fish, "seed\tFill the database\nhelp\tPrint help for a command\n");
}

#[test]
fn completions_use_the_runtfile_a_real_run_would() {
    let dir = project();

    // From a subdirectory, the Runtfile above is found.
    let (_, stdout, _) = runt_in(&dir.path().join("sub/dir"), &["__complete", "bash", "--", "h"]);
    assert_eq!(stdout, "hello\nhelp\n");

    // With --file, that Runtfile is used.
    let other = dir.path().join("sub/other.md");
    fs::write(&other, "# Other\n\n## Only\n\n```bash\ntrue\n```\n").unwrap();
    let (_, stdout, _) = runt_in(
        dir.path(),
        &["__complete", "bash", "--", "--file", "sub/other.md", ""],
    );
    assert_eq!(stdout, "only\nhelp\n");
}

#[test]
fn completions_stay_quiet_when_something_is_wrong() {
    // No Runtfile: only runt's own options exist.
    let empty = tempfile::tempdir().unwrap();
    let (status, stdout, stderr) = runt_in(empty.path(), &["__complete", "bash", "--", ""]);
    assert_eq!((status, stdout.as_str(), stderr.as_str()), (0, "", ""));
    let (_, stdout, _) = runt_in(empty.path(), &["__complete", "bash", "--", "--f"]);
    assert_eq!(stdout, "--file\n");

    // A Runtfile that doesn't parse.
    let broken = tempfile::tempdir().unwrap();
    fs::write(broken.path().join("Runtfile"), "# One\n\n# Two\n").unwrap();
    let (status, stdout, stderr) = runt_in(broken.path(), &["__complete", "bash", "--", ""]);
    assert_eq!((status, stdout.as_str(), stderr.as_str()), (0, "", ""));

    // Called with nothing at all.
    let (status, _, _) = runt_in(empty.path(), &["__complete"]);
    assert_eq!(status, 0);
}

#[test]
fn prints_a_script_for_each_shell_with_or_without_a_runtfile() {
    let empty = tempfile::tempdir().unwrap();
    let dir = project();
    for place in [empty.path(), dir.path()] {
        for (shell, marker) in [
            ("bash", "complete -o default -F _runt runt"),
            ("zsh", "#compdef runt"),
            ("fish", "complete -c runt"),
        ] {
            let (status, stdout, stderr) = runt_in(place, &["--completions", shell]);
            assert_eq!(status, 0, "{shell}: {stderr}");
            assert!(stdout.contains(marker), "{shell}: {stdout}");
            assert!(stdout.contains("runt __complete"), "{shell}: {stdout}");
        }
    }

    let (status, _, stderr) = runt_in(empty.path(), &["--completions", "tcsh"]);
    assert_eq!(status, 1);
    assert!(stderr.contains("no completions for `tcsh`"), "{stderr}");
}

/// Runs `script` in `shell` with the built runt first on the PATH.
fn in_shell(shell: &str, dir: &Path, script: &str) -> Option<String> {
    let runt = Path::new(env!("CARGO_BIN_EXE_runt"));
    let mut dirs = vec![runt.parent().unwrap().to_path_buf()];
    dirs.extend(std::env::split_paths(&std::env::var_os("PATH").unwrap_or_default()));
    let path = std::env::join_paths(dirs).unwrap();
    let output = Command::new(shell)
        .args(["-c", script])
        .current_dir(dir)
        .env("PATH", path)
        .output()
        .ok()?;
    assert!(
        output.status.success(),
        "{shell} failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    Some(String::from_utf8(output.stdout).unwrap().replace("\r\n", "\n"))
}

#[test]
fn the_bash_script_completes_in_a_real_bash() {
    let dir = project();
    // What bash sets up when Tab is pressed after `runt deploy --region `.
    let script = r#"
        eval "$(runt --completions bash)"
        COMP_WORDS=(runt deploy --region "")
        COMP_CWORD=3
        _runt
        printf '%s\n' "${COMPREPLY[@]}"
        COMP_WORDS=(runt d)
        COMP_CWORD=1
        _runt
        printf '%s\n' "${COMPREPLY[@]}"
    "#;
    let Some(stdout) = in_shell("bash", dir.path(), script) else {
        eprintln!("skipped: bash is not installed");
        return;
    };
    assert_eq!(stdout, "us\neu\ndb\ndeploy\n");
}

#[test]
fn the_zsh_script_is_valid_zsh() {
    let dir = project();
    // Check the syntax, then that loading it registers the completion.
    let script = r#"
        runt --completions zsh > _runt
        zsh -n _runt || exit 1
        autoload -Uz compinit && compinit -u -d ./zcompdump
        source ./_runt
        print -r -- "$_comps[runt]"
    "#;
    let Some(stdout) = in_shell("zsh", dir.path(), script) else {
        eprintln!("skipped: zsh is not installed");
        return;
    };
    assert_eq!(stdout, "_runt\n");
}
