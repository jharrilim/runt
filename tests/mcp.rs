//! The MCP server: `runt --mcp`, driven over stdio as an agent would.

use std::fs;
use std::io::{BufRead, BufReader, Write};
use std::path::Path;
use std::process::{Command, Stdio};
use std::sync::mpsc;
use std::thread;
use std::time::Duration;

use serde_json::{json, Value};

fn runt_mcp(dir: &Path, extra: &[&str]) -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_runt"));
    command
        .args(extra)
        .arg("--mcp")
        .current_dir(dir)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    command
}

/// Sends `requests` after initializing, closes stdin, and returns the
/// replies to the requests (the initialize reply left out).
fn session(runtfile: &str, requests: &[Value]) -> Vec<Value> {
    let dir = tempfile::tempdir().unwrap();
    fs::write(dir.path().join("Runtfile"), runtfile).unwrap();
    session_in(dir.path(), &[], requests)
}

fn session_in(dir: &Path, extra: &[&str], requests: &[Value]) -> Vec<Value> {
    let mut child = runt_mcp(dir, extra).spawn().unwrap();
    let mut stdin = child.stdin.take().unwrap();
    let mut messages = vec![
        json!({"jsonrpc": "2.0", "id": 0, "method": "initialize",
               "params": {"protocolVersion": "2025-06-18", "capabilities": {},
                          "clientInfo": {"name": "test", "version": "1"}}}),
        json!({"jsonrpc": "2.0", "method": "notifications/initialized"}),
    ];
    messages.extend(requests.iter().cloned());
    for message in messages {
        writeln!(stdin, "{message}").unwrap();
    }
    drop(stdin);
    let output = child.wait_with_output().unwrap();
    assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
    let replies: Vec<Value> = String::from_utf8(output.stdout)
        .unwrap()
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .filter(|reply: &Value| reply["id"] != json!(0))
        .collect();
    replies
}

fn request(id: u64, method: &str, params: Value) -> Value {
    json!({"jsonrpc": "2.0", "id": id, "method": method, "params": params})
}

fn list(runtfile: &str) -> Value {
    session(runtfile, &[request(1, "tools/list", json!({}))]).remove(0)
}

fn tool_names(reply: &Value) -> Vec<String> {
    reply["result"]["tools"]
        .as_array()
        .unwrap_or_else(|| panic!("no tools in {reply}"))
        .iter()
        .map(|tool| tool["name"].as_str().unwrap().to_string())
        .collect()
}

fn call(runtfile: &str, name: &str, arguments: Value) -> Value {
    let params = json!({"name": name, "arguments": arguments});
    session(runtfile, &[request(1, "tools/call", params)]).remove(0)
}

/// The text of a tool result, and whether it is marked as an error.
fn result_of(reply: &Value) -> (String, bool) {
    let result = &reply["result"];
    let text = result["content"][0]["text"]
        .as_str()
        .unwrap_or_else(|| panic!("not a tool result: {reply}"))
        .replace("\r\n", "\n");
    (text, result["isError"].as_bool().unwrap())
}

const DEPLOY: &str = "\
# Project

## Build

Compile the project

- `--release`: optimise

```bash
echo \"building release=${runt_release:-no}\"
```

## Test

```bash
echo \"testing $*\"
```

## Deploy

Ship the current branch to an environment.

- Depends on: [Build](#build), [Test](#test)
- `<env: staging|prod>`: where to deploy to
- `[count: int = 1]`: how many copies
- `--tag <tag = latest>`: image tag to deploy
- `-n, --dry-run`: print what would happen

```bash
echo \"deploying $runt_tag to $runt_env x$runt_count dry=${runt_dry_run:-no}\"
```
";

#[test]
fn initialize_describes_the_server() {
    let dir = tempfile::tempdir().unwrap();
    let mut child = runt_mcp(dir.path(), &[]).spawn().unwrap();
    let mut stdin = child.stdin.take().unwrap();
    let init = request(1, "initialize", json!({"protocolVersion": "2025-06-18", "capabilities": {}}));
    writeln!(stdin, "{init}").unwrap();
    let old = request(2, "initialize", json!({"protocolVersion": "1999-01-01"}));
    writeln!(stdin, "{old}").unwrap();
    drop(stdin);
    let output = child.wait_with_output().unwrap();
    let replies: Vec<Value> = String::from_utf8(output.stdout)
        .unwrap()
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect();

    let result = &replies[0]["result"];
    assert_eq!(result["protocolVersion"], "2025-06-18");
    assert_eq!(result["serverInfo"]["name"], "runt");
    assert_eq!(result["serverInfo"]["version"], env!("CARGO_PKG_VERSION"));
    assert_eq!(result["capabilities"]["tools"]["listChanged"], true);
    // An unknown version is answered with the newest one runt knows.
    assert_eq!(replies[1]["result"]["protocolVersion"], "2025-11-25");
}

#[test]
fn commands_become_tools() {
    let reply = list(DEPLOY);
    assert_eq!(tool_names(&reply), ["build", "test", "deploy"]);

    let deploy = &reply["result"]["tools"][2];
    assert_eq!(
        deploy["description"],
        "Ship the current branch to an environment.\n\nRuns first: build, test"
    );
    assert_eq!(
        deploy["inputSchema"],
        json!({
            "type": "object",
            "properties": {
                "env": {"type": "string", "enum": ["staging", "prod"], "description": "where to deploy to"},
                "count": {"type": "integer", "default": 1, "description": "how many copies"},
                "tag": {"type": "string", "default": "latest", "description": "image tag to deploy"},
                "dry-run": {"type": "boolean", "description": "print what would happen"}
            },
            "required": ["env"],
            "additionalProperties": false
        })
    );
}

#[test]
fn commands_without_declarations_take_a_list_of_arguments() {
    let reply = list(DEPLOY);
    let test = &reply["result"]["tools"][1];
    assert_eq!(test["description"], "Runs `runt test`.");
    assert_eq!(
        test["inputSchema"]["properties"],
        json!({"args": {"type": "array", "items": {"type": "string"},
                        "description": "Arguments for the script, as they would be typed after `runt test`. They are passed to it in order, as they are."}})
    );
}

#[test]
fn other_inputs_map_to_json_types() {
    let file = "\
## Go

- `files...`: the files
- `--ratio <ratio: number = 0.5>`
- `--level <low|high>`

```bash
true
```
";
    let reply = list(file);
    let properties = &reply["result"]["tools"][0]["inputSchema"]["properties"];
    assert_eq!(
        properties["files"],
        json!({"type": "array", "items": {"type": "string"}, "minItems": 1, "description": "the files"})
    );
    assert_eq!(properties["ratio"], json!({"type": "number", "default": 0.5}));
    assert_eq!(properties["level"], json!({"type": "string", "enum": ["low", "high"]}));
}

#[test]
fn groups_are_not_tools_but_subcommands_are() {
    let file = "\
# Title

```bash
echo root
```

## Db

### Seed Data

```bash
true
```
";
    assert_eq!(tool_names(&list(file)), ["runt", "db_seed-data"]);
}

#[test]
fn hidden_commands_and_groups_are_left_out() {
    let file = "\
## Build

```bash
true
```

## Release

- Agents: hidden

```bash
true
```

## Ops

- Agents: hidden

### Restart

```bash
true
```
";
    assert_eq!(tool_names(&list(file)), ["build"]);
    let reply = call(file, "release", json!({}));
    assert_eq!(reply["error"]["message"], "There is no tool called `release`.");
}

#[test]
fn a_hidden_command_still_runs_as_a_dependency() {
    let file = "\
## Setup

- Agents: hidden

```bash
echo setting up
```

## Go

- Depends on: [Setup](#setup)

```bash
echo going
```
";
    let (text, is_error) = result_of(&call(file, "go", json!({})));
    assert!(!is_error, "{text}");
    assert_eq!(text, "$ runt setup\nsetting up\n\n$ runt go\ngoing\n\nExited with status 0.");
}

#[test]
fn an_unknown_agents_setting_is_an_error() {
    let file = "## Go\n\n- Agents: secret\n\n```bash\ntrue\n```\n";
    let reply = list(file);
    let message = reply["error"]["message"].as_str().unwrap();
    assert!(message.contains("`Agents: secret` under `go` isn't a setting runt knows."), "{message}");
}

#[test]
fn clashing_tool_names_are_an_error() {
    let file = "## Db\n\n### Seed\n\n```bash\ntrue\n```\n\n## Db_seed\n\n```bash\ntrue\n```\n";
    let reply = list(file);
    assert_eq!(
        reply["error"]["message"],
        "`db seed` and `db_seed` would both be the tool `db_seed`. Rename one of them, or hide one with `- Agents: hidden`."
    );
}

#[test]
fn a_call_runs_dependencies_then_the_command() {
    let reply = call(DEPLOY, "deploy", json!({"env": "staging", "count": 2, "dry-run": true}));
    let (text, is_error) = result_of(&reply);
    assert!(!is_error, "{text}");
    assert_eq!(
        text,
        "$ runt build\nbuilding release=no\n\n\
         $ runt test\ntesting \n\n\
         $ runt deploy staging 2 --dry-run\ndeploying latest to staging x2 dry=true\n\n\
         Exited with status 0."
    );
}

#[test]
fn arguments_that_dont_fit_are_reported_without_running() {
    let (text, is_error) = result_of(&call(DEPLOY, "deploy", json!({"env": "dev"})));
    assert!(is_error);
    assert!(text.contains("invalid value 'dev' for '<env>'"), "{text}");
    assert!(!text.contains("building"), "nothing should have run: {text}");
}

#[test]
fn inputs_are_checked() {
    let cases = [
        (json!({}), "The input `env` is required."),
        (json!({"env": "prod", "colour": "red"}), "`colour` isn't an input of this tool. Its inputs are: env, count, tag, dry-run."),
        (json!({"env": "prod", "dry-run": "yes"}), "`dry-run` must be true or false."),
        (json!({"env": ["prod"]}), "`env` must be a string or a number, not [\"prod\"]."),
    ];
    for (arguments, message) in cases {
        let (text, is_error) = result_of(&call(DEPLOY, "deploy", arguments));
        assert!(is_error);
        assert_eq!(text, message);
    }
}

#[test]
fn a_later_positional_needs_the_ones_before_it() {
    let file = "## Go\n\n- `[first]`\n- `[second]`\n\n```bash\necho \"$*\"\n```\n";
    let (text, is_error) = result_of(&call(file, "go", json!({"second": "b"})));
    assert!(is_error);
    assert_eq!(text, "`second` was given without `first`, which comes before it. Give `first` too.");
}

#[test]
fn list_arguments_reach_the_script_as_they_are() {
    let file = "## Go\n\n```bash\nprintf '[%s]' \"$@\"; echo\n```\n";
    let (text, is_error) = result_of(&call(file, "go", json!({"args": ["--help", "two words", "-x"]})));
    assert!(!is_error, "{text}");
    assert_eq!(text, "$ runt go -- --help 'two words' -x\n[--help][two words][-x]\n\nExited with status 0.");
}

#[test]
fn variadic_values_are_separate_arguments() {
    let file = "## Go\n\n- `files...`\n\n```bash\nprintf '[%s]' \"$@\"; echo\n```\n";
    let (text, _) = result_of(&call(file, "go", json!({"files": ["a", "b c"]})));
    assert_eq!(text, "$ runt go a 'b c'\n[a][b c]\n\nExited with status 0.");
}

#[test]
fn a_failure_is_marked_as_an_error_and_stops_the_rest() {
    let file = "\
## Check

```bash
echo checking
echo broken >&2
exit 4
```

## Go

- Depends on: [Check](#check)

```bash
echo going
```
";
    let (text, is_error) = result_of(&call(file, "go", json!({})));
    assert!(is_error);
    assert_eq!(text, "$ runt check\nchecking\nbroken\n\nExited with status 4.");
}

#[test]
fn a_missing_interpreter_is_reported() {
    let file = "## Go\n\n```lua no-such-interpreter-here\nprint(1)\n```\n";
    let (text, is_error) = result_of(&call(file, "go", json!({})));
    assert!(is_error);
    assert!(text.contains("Couldn't run `no-such-interpreter-here`. Is it installed?"), "{text}");
    assert!(text.ends_with("Exited with status 127."), "{text}");
}

#[test]
fn scripts_get_no_input() {
    let file = "## Go\n\n```bash\nread -r answer || echo \"no input\"\n```\n";
    let (text, _) = result_of(&call(file, "go", json!({})));
    assert_eq!(text, "$ runt go\nno input\n\nExited with status 0.");
}

#[test]
fn long_output_is_cut_to_its_end() {
    let file = "## Go\n\n```bash\nfor i in $(seq 1 20000); do echo \"line $i\"; done\n```\n";
    let (text, _) = result_of(&call(file, "go", json!({})));
    assert!(text.starts_with("[The first "), "{}", &text[..100]);
    assert!(text.contains(" of output was left out.]\n"));
    assert!(text.ends_with("line 20000\n\nExited with status 0."));
    assert!(text.len() < 52 * 1024, "{} bytes", text.len());
}

#[test]
fn protocol_errors() {
    let replies = session(
        DEPLOY,
        &[
            request(1, "tools/call", json!({"name": "nope"})),
            request(2, "resources/list", json!({})),
            request(3, "ping", json!({})),
        ],
    );
    assert_eq!(replies[0]["error"]["message"], "There is no tool called `nope`.");
    assert_eq!(replies[1]["error"]["code"], -32601);
    assert_eq!(replies[2]["result"], json!({}));
}

#[test]
fn garbage_is_a_parse_error() {
    let dir = tempfile::tempdir().unwrap();
    let mut child = runt_mcp(dir.path(), &[]).spawn().unwrap();
    writeln!(child.stdin.take().unwrap(), "not json").unwrap();
    let output = child.wait_with_output().unwrap();
    let reply: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(reply["error"]["code"], -32700);
}

#[test]
fn without_a_runtfile_there_are_no_tools() {
    let dir = tempfile::tempdir().unwrap();
    let replies = session_in(dir.path(), &[], &[request(1, "tools/list", json!({}))]);
    assert_eq!(replies[0]["result"]["tools"], json!([]));
}

#[test]
fn file_chooses_the_runtfile() {
    let dir = tempfile::tempdir().unwrap();
    fs::write(dir.path().join("tasks.md"), "## Only\n\n```bash\ntrue\n```\n").unwrap();
    let replies = session_in(
        dir.path(),
        &["--file", "tasks.md"],
        &[request(1, "tools/list", json!({}))],
    );
    assert_eq!(tool_names(&replies[0]), ["only"]);
}

#[test]
fn mcp_takes_nothing_after_it() {
    let dir = tempfile::tempdir().unwrap();
    fs::write(dir.path().join("Runtfile"), "## Go\n\n```bash\ntrue\n```\n").unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_runt"))
        .args(["--mcp", "go"])
        .current_dir(dir.path())
        .env("NO_COLOR", "1")
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&output.stderr).contains("`--mcp` takes nothing after it"));
}

#[test]
fn a_changed_runtfile_is_announced_and_reread() {
    let dir = tempfile::tempdir().unwrap();
    let runtfile = dir.path().join("Runtfile");
    fs::write(&runtfile, "## One\n\n```bash\ntrue\n```\n").unwrap();

    let mut child = runt_mcp(dir.path(), &[]).spawn().unwrap();
    let mut stdin = child.stdin.take().unwrap();
    let (sender, replies) = mpsc::channel();
    let stdout = child.stdout.take().unwrap();
    thread::spawn(move || {
        for line in BufReader::new(stdout).lines() {
            let message: Value = serde_json::from_str(&line.unwrap()).unwrap();
            if sender.send(message).is_err() {
                break;
            }
        }
    });
    let next = |waiting_for: &str| {
        replies
            .recv_timeout(Duration::from_secs(10))
            .unwrap_or_else(|_| panic!("runt sent nothing while waiting for {waiting_for}"))
    };

    writeln!(stdin, "{}", request(0, "initialize", json!({"protocolVersion": "2025-06-18"}))).unwrap();
    writeln!(stdin, "{}", json!({"jsonrpc": "2.0", "method": "notifications/initialized"})).unwrap();
    next("the reply to initialize");

    fs::write(&runtfile, "## One\n\n```bash\ntrue\n```\n\n## Two\n\n```bash\ntrue\n```\n").unwrap();
    assert_eq!(next("the change notification")["method"], "notifications/tools/list_changed");

    writeln!(stdin, "{}", request(1, "tools/list", json!({}))).unwrap();
    assert_eq!(tool_names(&next("the new tool list")), ["one", "two"]);

    drop(stdin);
    child.wait().unwrap();
}
