//! Interactive mode: picking a command and answering its arguments.

use runt::interactive::words_for;
use runt::parser::parse;

const RUNTFILE: &str = "\
# Demo

## Build

Compile the project.

```bash
echo \"building $*\"
```

## Deploy

Ship the current branch to an environment.

- Depends on: [Build](#build)
- `<env: staging|prod>`: where to deploy to
- `[count: int = 1]`: how many copies
- `--tag <tag = latest>`: image tag to deploy
- `-n, --dry-run`: print what would happen

```bash
echo \"deploying $runt_tag to $runt_env x$runt_count dry=${runt_dry_run:-no}\"
```

## Db

### Seed

Fill the database with sample data.

- `files...`: files to load
- `--rows <rows: int = 100>`: rows per table

```bash
printf '[%s]' \"$@\"; echo \" rows=$runt_rows\"
```

## Scale

- `[count: int = 1]`: how many
- `[region]`: where

```bash
echo \"scale $*\"
```
";

fn answers(values: &[Option<&str>]) -> Vec<Option<String>> {
    values.iter().map(|value| value.map(String::from)).collect()
}

#[test]
fn defaults_are_left_out_of_the_command_line() {
    let runtfile = parse(RUNTFILE).unwrap();
    let deploy = runtfile.find_command_by_name("deploy").unwrap();
    let words = words_for(deploy, &answers(&[Some("prod"), Some("1"), Some("latest"), None]), &[]);
    assert_eq!(words, ["deploy", "prod"]);
}

#[test]
fn answers_become_the_command_line() {
    let runtfile = parse(RUNTFILE).unwrap();
    let deploy = runtfile.find_command_by_name("deploy").unwrap();
    let words = words_for(
        deploy,
        &answers(&[Some("staging"), Some("3"), Some("v2"), Some("true")]),
        &["--verbose".to_string()],
    );
    assert_eq!(
        words,
        ["deploy", "staging", "3", "--tag=v2", "--dry-run", "--", "--verbose"]
    );
}

#[test]
fn a_default_positional_stays_when_one_follows_it() {
    let runtfile = parse(RUNTFILE).unwrap();
    let scale = runtfile.find_command_by_name("scale").unwrap();
    assert_eq!(words_for(scale, &answers(&[Some("1"), Some("eu")]), &[]), ["scale", "1", "eu"]);
    assert_eq!(words_for(scale, &answers(&[Some("1"), None]), &[]), ["scale"]);
}

#[test]
fn list_values_are_split_like_a_shell() {
    let runtfile = parse(RUNTFILE).unwrap();
    let seed = runtfile.find_command_by_name("seed").unwrap();
    let words = words_for(seed, &answers(&[Some("a.sql 'b c.sql'"), Some("100")]), &[]);
    assert_eq!(words, ["db", "seed", "a.sql", "b c.sql"]);
}

#[test]
fn i_needs_a_terminal() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("Runtfile"), RUNTFILE).unwrap();
    let output = std::process::Command::new(env!("CARGO_BIN_EXE_runt"))
        .args(["-i", "deploy"])
        .current_dir(dir.path())
        .env("NO_COLOR", "1")
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(1));
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("Interactive mode needs a terminal"), "{stderr}");
}

#[test]
fn outside_a_terminal_there_is_no_hint() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("Runtfile"), RUNTFILE).unwrap();
    let output = std::process::Command::new(env!("CARGO_BIN_EXE_runt"))
        .args(["deploy"])
        .current_dir(dir.path())
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(2));
    assert!(!String::from_utf8_lossy(&output.stderr).contains("runt -i"));
}

#[test]
fn the_runtfiles_own_command_cant_declare_i() {
    let result = parse("# Demo\n\n- `-i, --into <dir>`\n\n```bash\ntrue\n```\n");
    let message = result.unwrap_err().to_string();
    assert!(message.contains("can't declare `into`"), "{message}");
}

/// Driving runt in a pseudo-terminal, the way a person would.
#[cfg(unix)]
mod terminal {
    use std::fs;
    use std::process::Command;

    use rexpect::process::WaitStatus;
    use rexpect::reader::Options;
    use rexpect::session::{spawn_with_options, PtySession};

    use super::RUNTFILE;

    const DOWN: &str = "\x1b[B";
    const ENTER: &str = "\r";
    const ESCAPE: &str = "\x1b";

    fn start(args: &[&str]) -> (PtySession, tempfile::TempDir) {
        let dir = tempfile::tempdir().unwrap();
        fs::write(dir.path().join("Runtfile"), RUNTFILE).unwrap();
        let mut command = Command::new(env!("CARGO_BIN_EXE_runt"));
        command.args(args).current_dir(dir.path());
        let options = Options::new()
            .timeout_ms(Some(10_000))
            .strip_ansi_escape_codes(true);
        (spawn_with_options(command, options).unwrap(), dir)
    }

    /// Presses keys one at a time, as a person would. The prompts discard
    /// input that arrives before they start reading, so each key waits a
    /// moment for the prompt to be ready.
    fn press(session: &mut PtySession, keys: &str) {
        let keys: Vec<String> = if keys.starts_with('\x1b') || keys == ENTER {
            vec![keys.to_string()]
        } else {
            keys.chars().map(String::from).collect()
        };
        for key in keys {
            std::thread::sleep(std::time::Duration::from_millis(150));
            session.send(&key).unwrap();
            session.flush().unwrap();
        }
    }

    /// Everything runt prints from here to when it exits. rexpect reads
    /// output a byte at a time as Latin-1, so it is put back together as
    /// the UTF-8 it is.
    fn rest(session: &mut PtySession) -> String {
        let bytes: Vec<u8> = session.exp_eof().unwrap().chars().map(|c| c as u8).collect();
        String::from_utf8_lossy(&bytes).replace('\r', "")
    }

    fn status(session: &mut PtySession) -> i32 {
        match session.process_mut().wait().unwrap() {
            WaitStatus::Exited(_, code) => code,
            other => panic!("runt didn't exit normally: {other:?}"),
        }
    }

    #[test]
    fn picking_a_command_and_answering_its_arguments() {
        let (mut runt, _dir) = start(&["-i"]);
        runt.exp_string("Command").unwrap();
        press(&mut runt, "dep");
        runt.exp_string("deploy").unwrap();
        press(&mut runt, ENTER);

        // env: staging, then prod.
        runt.exp_string("where to deploy to").unwrap();
        press(&mut runt, DOWN);
        press(&mut runt, ENTER);
        // count, tag: keep the defaults.
        runt.exp_string("how many copies").unwrap();
        press(&mut runt, ENTER);
        runt.exp_string("image tag to deploy").unwrap();
        press(&mut runt, ENTER);
        // dry-run: no.
        runt.exp_string("print what would happen").unwrap();
        press(&mut runt, ENTER);

        runt.exp_string("runt deploy prod").unwrap();
        runt.exp_string("Runs first: build").unwrap();
        press(&mut runt, ENTER);

        let output = rest(&mut runt);
        assert!(
            output.contains("→ runt deploy prod\nbuilding \ndeploying latest to prod x1 dry=no\n"),
            "{output}"
        );
        assert_eq!(status(&mut runt), 0);
    }

    #[test]
    fn a_group_lists_only_its_commands() {
        let (mut runt, _dir) = start(&["-i", "db"]);
        runt.exp_string("Command").unwrap();
        runt.exp_string("db seed").unwrap();
        press(&mut runt, ENTER);
        runt.exp_string("files to load").unwrap();
        press(&mut runt, "a.sql 'b c.sql'");
        press(&mut runt, ENTER);
        runt.exp_string("rows per table").unwrap();
        press(&mut runt, ENTER);
        runt.exp_string("runt db seed a.sql 'b c.sql'").unwrap();
        press(&mut runt, ENTER);
        runt.exp_string("[a.sql][b c.sql] rows=100").unwrap();
        runt.exp_eof().unwrap();
        assert_eq!(status(&mut runt), 0);
    }

    #[test]
    fn a_named_command_asks_each_argument_starting_from_what_was_typed() {
        let (mut runt, _dir) = start(&["-i", "deploy", "--tag", "v9"]);
        runt.exp_string("where to deploy to").unwrap();
        press(&mut runt, ENTER);
        runt.exp_string("how many copies").unwrap();
        press(&mut runt, ENTER);
        // The typed tag is filled in, and kept.
        runt.exp_string("image tag to deploy").unwrap();
        press(&mut runt, ENTER);
        runt.exp_string("print what would happen").unwrap();
        press(&mut runt, ENTER);
        runt.exp_string("runt deploy staging --tag=v9").unwrap();
        press(&mut runt, ENTER);
        runt.exp_string("deploying v9 to staging").unwrap();
        runt.exp_eof().unwrap();
        assert_eq!(status(&mut runt), 0);
    }

    #[test]
    fn an_answer_can_be_changed_before_running() {
        let (mut runt, _dir) = start(&["-i", "deploy", "staging"]);
        for question in ["where to deploy to", "how many copies", "image tag to deploy", "print what would happen"] {
            runt.exp_string(question).unwrap();
            press(&mut runt, ENTER);
        }
        runt.exp_string("runt deploy staging").unwrap();
        // Run it, then Change env.
        press(&mut runt, DOWN);
        press(&mut runt, ENTER);
        runt.exp_string("where to deploy to").unwrap();
        press(&mut runt, DOWN);
        press(&mut runt, ENTER);
        runt.exp_string("runt deploy prod").unwrap();
        press(&mut runt, ENTER);
        runt.exp_string("deploying latest to prod").unwrap();
        runt.exp_eof().unwrap();
    }

    #[test]
    fn escape_cancels_without_running_anything() {
        let (mut runt, _dir) = start(&["-i"]);
        runt.exp_string("Command").unwrap();
        // The first leaves the search, the second cancels.
        press(&mut runt, ESCAPE);
        press(&mut runt, ESCAPE);
        let output = rest(&mut runt);
        assert!(!output.contains("→ runt"), "{output}");
        assert_eq!(status(&mut runt), 130);
    }

    #[test]
    fn without_i_bare_runt_prints_help() {
        let (mut runt, _dir) = start(&[]);
        let output = rest(&mut runt);
        assert!(output.contains("Usage: runt [OPTIONS] <COMMAND>"), "{output}");
        assert_eq!(status(&mut runt), 2);
    }

    #[test]
    fn without_i_a_group_prints_help() {
        let (mut runt, _dir) = start(&["db"]);
        let output = rest(&mut runt);
        assert!(output.contains("Usage: runt db <COMMAND>"), "{output}");
        assert_eq!(status(&mut runt), 2);
    }

    #[test]
    fn a_missing_argument_suggests_i() {
        let (mut runt, _dir) = start(&["deploy", "--tag", "v9"]);
        let output = rest(&mut runt);
        assert!(output.contains("the following required arguments were not provided"), "{output}");
        assert!(output.contains("tip: to be asked for it instead, run 'runt -i deploy --tag v9'"), "{output}");
        assert_eq!(status(&mut runt), 2);
    }

    #[test]
    fn a_command_line_that_is_complete_asks_nothing() {
        let (mut runt, _dir) = start(&["deploy", "prod"]);
        let output = rest(&mut runt);
        assert!(output.contains("deploying latest to prod"), "{output}");
        assert!(!output.contains("→ runt"), "{output}");
        assert_eq!(status(&mut runt), 0);
    }
}
