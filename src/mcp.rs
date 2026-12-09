//! An MCP server that offers a Runtfile's commands to agents as tools.
//!
//! It speaks the Model Context Protocol over stdio: one JSON-RPC message
//! per line on stdin, and one per line on stdout. Only the parts tools need
//! are implemented: `initialize`, `ping`, `tools/list` and `tools/call`,
//! plus a notification when the Runtfile changes.
//!
//! A call goes through the same command line definition as a terminal
//! would, so it is checked, defaulted and run exactly as `runt` would run it.

use std::collections::HashMap;
use std::fs;
use std::io::{self, BufRead, Read, Seek, SeekFrom, Write};
use std::path::PathBuf;
use std::process::ExitCode;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

use anyhow::{anyhow, Result};
use clap::Command as ClapCommand;
use serde_json::{json, Map, Value};

use crate::args::{ArgSpec, Constraint, Kind};
use crate::compile::{build_cli_from_runtfile, match_command};
use crate::deps;
use crate::eval::{self, SpawnFailure};
use crate::locate::{self, Location};
use crate::parser::parse;
use crate::runtfile::{Command, Runtfile, VERSION};

/// Protocol versions this server can speak, newest first.
const PROTOCOL_VERSIONS: [&str; 4] = ["2025-11-25", "2025-06-18", "2025-03-26", "2024-11-05"];

/// The most output sent back from one call. Beyond this, the start is cut.
const OUTPUT_LIMIT: u64 = 50 * 1024;

/// How often the Runtfile is checked for changes.
const POLL_INTERVAL: Duration = Duration::from_secs(1);

/// The tool input of a command that declares no arguments.
const ARGS_INPUT: &str = "args";

/// Where the Runtfile to serve comes from.
#[derive(Debug, Clone)]
pub enum Source {
    /// Named with `--file`.
    File(Location),
    /// The nearest one at or above this directory, looked for each time, so
    /// one created after the server starts is found.
    Search(PathBuf),
}

impl Source {
    fn locate(&self) -> Result<Option<Location>> {
        match self {
            Source::File(location) => Ok(Some(location.clone())),
            Source::Search(dir) => locate::find_upwards(dir),
        }
    }

    /// What the Runtfile is right now: where it is and what it says.
    fn fingerprint(&self) -> Option<(PathBuf, String)> {
        let location = self.locate().ok()??;
        let text = fs::read_to_string(&location.file).ok()?;
        Some((location.file, text))
    }
}

/// A Runtfile, read and ready to use.
struct Loaded {
    location: Location,
    runtfile: Runtfile,
    cli: ClapCommand,
}

fn load(source: &Source) -> Result<Option<Loaded>> {
    let Some(location) = source.locate()? else {
        return Ok(None);
    };
    let text = fs::read_to_string(&location.file)
        .map_err(|e| anyhow!("Couldn't read the Runtfile `{}`: {e}", location.file.display()))?;
    let runtfile = parse(&text)?;
    let cli = build_cli_from_runtfile(&runtfile);
    Ok(Some(Loaded {
        location,
        runtfile,
        cli,
    }))
}

/// Writes messages to stdout, one per line. Shared with the thread that
/// watches the Runtfile.
#[derive(Clone)]
struct Out(Arc<Mutex<io::Stdout>>);

impl Out {
    fn send(&self, message: &Value) {
        let mut stdout = self.0.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        // If the client has gone, there is no one to tell; reading stdin
        // will end the server.
        let _ = writeln!(stdout, "{message}");
        let _ = stdout.flush();
    }
}

/// Serves until the client closes stdin.
pub fn serve(source: Source) -> Result<ExitCode> {
    let out = Out(Arc::new(Mutex::new(io::stdout())));
    let initialized = Arc::new(AtomicBool::new(false));
    watch(source.clone(), out.clone(), initialized.clone());

    for line in io::stdin().lock().lines() {
        let line = line?;
        if line.trim().is_empty() {
            continue;
        }
        let message: Value = match serde_json::from_str(&line) {
            Ok(message) => message,
            Err(e) => {
                out.send(&error(Value::Null, -32700, &format!("Parse error: {e}")));
                continue;
            }
        };
        let Some(method) = message.get("method").and_then(Value::as_str) else {
            // A response to something the server never asks, or junk.
            if message.get("id").is_none() || message.is_array() {
                out.send(&error(Value::Null, -32600, "Invalid request"));
            }
            continue;
        };
        let Some(id) = message.get("id").cloned() else {
            // A notification needs no answer.
            if method == "notifications/initialized" {
                initialized.store(true, Ordering::SeqCst);
            }
            continue;
        };
        let params = message.get("params").cloned().unwrap_or(Value::Null);
        let reply = match method {
            "initialize" => success(id, initialize(&params)),
            "ping" => success(id, json!({})),
            "tools/list" => match list(&source) {
                Ok(tools) => success(id, json!({ "tools": tools })),
                Err(e) => error(id, -32603, &format!("{e:#}")),
            },
            "tools/call" => match call(&source, &params) {
                Ok(result) => success(id, result),
                Err(e) => error(id, -32602, &format!("{e:#}")),
            },
            _ => error(id, -32601, &format!("Method not found: {method}")),
        };
        out.send(&reply);
    }
    Ok(ExitCode::SUCCESS)
}

fn success(id: Value, result: Value) -> Value {
    json!({ "jsonrpc": "2.0", "id": id, "result": result })
}

fn error(id: Value, code: i64, message: &str) -> Value {
    json!({ "jsonrpc": "2.0", "id": id, "error": { "code": code, "message": message } })
}

fn initialize(params: &Value) -> Value {
    // Use the client's version if it's one this server knows, and otherwise
    // offer the newest, as the protocol asks.
    let asked = params.get("protocolVersion").and_then(Value::as_str);
    let version = asked
        .filter(|asked| PROTOCOL_VERSIONS.contains(asked))
        .unwrap_or(PROTOCOL_VERSIONS[0]);
    json!({
        "protocolVersion": version,
        "capabilities": { "tools": { "listChanged": true } },
        "serverInfo": { "name": "runt", "version": VERSION },
        "instructions": "These tools are the commands in this project's Runtfile. \
            Prefer them to running the same steps through a shell."
    })
}

/// Tells the client when the Runtfile changes, so it asks for the tools
/// again.
///
/// The Runtfile is first looked at here, before the server reads any
/// request, so a change made once the client has started talking is always
/// a change from this. A change found before the client is ready is
/// announced once it is.
fn watch(source: Source, out: Out, initialized: Arc<AtomicBool>) {
    let mut announced = source.fingerprint();
    thread::spawn(move || loop {
        thread::sleep(POLL_INTERVAL);
        let now = source.fingerprint();
        if now != announced && initialized.load(Ordering::SeqCst) {
            out.send(&json!({
                "jsonrpc": "2.0",
                "method": "notifications/tools/list_changed"
            }));
            announced = now;
        }
    });
}

/// A command offered as a tool.
struct Tool<'a> {
    name: String,
    command: &'a Command,
}

/// The commands agents may call: every one with code, except those hidden
/// and those in a hidden group.
fn tools(runtfile: &Runtfile) -> Result<Vec<Tool<'_>>> {
    fn visit<'a>(
        runtfile: &'a Runtfile,
        command: &'a Command,
        hidden_above: bool,
        found: &mut Vec<Tool<'a>>,
    ) {
        let hidden = hidden_above || command.hidden;
        if !hidden && command.has_code() {
            found.push(Tool {
                name: tool_name(command),
                command,
            });
        }
        for &subcommand in &command.subcommands {
            visit(runtfile, runtfile.command(subcommand), hidden, found);
        }
    }

    let mut found = vec![];
    visit(runtfile, runtfile.root_command(), false, &mut found);

    let mut names: HashMap<&str, &Command> = HashMap::new();
    for tool in &found {
        if let Some(other) = names.insert(&tool.name, tool.command) {
            return Err(anyhow!(
                "`{}` and `{}` would both be the tool `{}`. Rename one of them, \
                 or hide one with `- Agents: hidden`.",
                deps::display_name(other),
                deps::display_name(tool.command),
                tool.name
            ));
        }
    }
    Ok(found)
}

/// A command's name as a tool: its path with spaces as underscores, and
/// only the characters tool names may have.
fn tool_name(command: &Command) -> String {
    if command.path.is_empty() {
        return "runt".to_string();
    }
    command
        .path
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                c
            } else {
                '_'
            }
        })
        .collect()
}

fn list(source: &Source) -> Result<Vec<Value>> {
    let Some(loaded) = load(source)? else {
        return Ok(vec![]);
    };
    let runtfile = &loaded.runtfile;
    Ok(tools(runtfile)?
        .iter()
        .map(|tool| {
            json!({
                "name": tool.name,
                "description": description(runtfile, tool.command),
                "inputSchema": input_schema(tool.command),
            })
        })
        .collect())
}

fn description(runtfile: &Runtfile, command: &Command) -> String {
    let mut text = if command.description.is_empty() {
        format!("Runs `runt {}`.", command.path)
    } else {
        command.description.clone()
    };
    if !command.deps.is_empty() {
        let listed: Vec<String> = command
            .deps
            .iter()
            .map(|dep| {
                let target = dep.target.map(|target| runtfile.command(target));
                let name = match target {
                    Some(target) if !target.path.is_empty() => target.path.as_str(),
                    _ => "runt",
                };
                if dep.written.is_empty() {
                    name.to_string()
                } else {
                    format!("{name} {}", dep.written)
                }
            })
            .collect();
        text.push_str(&format!("\n\nRuns first: {}", listed.join(", ")));
    }
    text
}

fn input_schema(command: &Command) -> Value {
    let mut properties = Map::new();
    let mut required = vec![];

    if command.args.is_empty() {
        properties.insert(
            ARGS_INPUT.to_string(),
            json!({
                "type": "array",
                "items": { "type": "string" },
                "description": format!(
                    "Arguments for the script, as they would be typed after `{}`. \
                     They are passed to it in order, as they are.",
                    format!("runt {}", command.path).trim_end()
                )
            }),
        );
    }
    for spec in &command.args {
        properties.insert(spec.name.clone(), input_of(spec));
        if spec.kind == Kind::Positional && spec.required {
            required.push(spec.name.clone());
        }
    }

    let mut schema = json!({
        "type": "object",
        "properties": properties,
        "additionalProperties": false,
    });
    if !required.is_empty() {
        schema["required"] = json!(required);
    }
    schema
}

fn input_of(spec: &ArgSpec) -> Value {
    let mut input = if spec.kind == Kind::Flag {
        json!({ "type": "boolean" })
    } else {
        let mut value = json!({
            "type": match spec.constraint {
                Constraint::Int => "integer",
                Constraint::Number => "number",
                _ => "string",
            }
        });
        if let Constraint::Choices(choices) = &spec.constraint {
            value["enum"] = json!(choices);
        }
        if spec.variadic {
            json!({ "type": "array", "items": value, "minItems": 1 })
        } else {
            value
        }
    };
    if let Some(default) = &spec.default {
        input["default"] = match spec.constraint {
            Constraint::Int => default.parse::<i64>().map(Value::from).unwrap_or(json!(default)),
            Constraint::Number => default
                .parse::<f64>()
                .ok()
                .and_then(|n| serde_json::Number::from_f64(n).map(Value::Number))
                .unwrap_or(json!(default)),
            _ => json!(default),
        };
    }
    if !spec.help.is_empty() {
        input["description"] = json!(spec.help);
    }
    input
}

/// Runs a tool. Problems with the call itself, such as an unknown tool, are
/// errors; anything about the command, from arguments that don't fit to a
/// script that fails, is a result marked as an error, which the agent sees
/// and can act on.
fn call(source: &Source, params: &Value) -> Result<Value> {
    let name = params
        .get("name")
        .and_then(Value::as_str)
        .ok_or_else(|| anyhow!("A tool call needs the name of the tool."))?;
    let arguments = match params.get("arguments") {
        None | Some(Value::Null) => Map::new(),
        Some(Value::Object(arguments)) => arguments.clone(),
        Some(_) => return Err(anyhow!("A tool's arguments must be an object.")),
    };

    let loaded = load(source)?.ok_or_else(|| {
        anyhow!("There is no Runtfile here, so there is no tool called `{name}`.")
    })?;
    let tools = tools(&loaded.runtfile)?;
    let tool = tools
        .iter()
        .find(|tool| tool.name == name)
        .ok_or_else(|| anyhow!("There is no tool called `{name}`."))?;

    Ok(match run(&loaded, tool.command, &arguments) {
        Ok((transcript, status)) => tool_result(transcript, status != 0),
        Err(e) => tool_result(format!("{e:#}"), true),
    })
}

fn tool_result(text: String, is_error: bool) -> Value {
    json!({
        "content": [{ "type": "text", "text": text }],
        "isError": is_error,
    })
}

/// Runs a command and its dependencies, returning what they printed and
/// the exit status.
fn run(loaded: &Loaded, command: &Command, arguments: &Map<String, Value>) -> Result<(String, u8)> {
    let Loaded {
        location,
        runtfile,
        cli,
    } = loaded;

    let words = command_line(command, arguments).map_err(|reason| anyhow!("{reason}"))?;
    deps::check_literal(runtfile, cli)?;
    let matches = cli
        .clone()
        .try_get_matches_from(std::iter::once("runt".to_string()).chain(words.clone()))
        .map_err(|e| {
            let message = e.render().to_string();
            let first = message.lines().next().unwrap_or_default();
            anyhow!("{}", first.strip_prefix("error: ").unwrap_or(first))
        })?;
    let invocation = match_command(runtfile, &matches);
    let plan = deps::plan(runtfile, cli, words, invocation)?;

    // As on the command line, everything is worked out before anything runs.
    let mut interpreters = vec![];
    for step in &plan {
        let command = &step.invocation.command;
        let mut for_step = vec![];
        for block in &command.blocks {
            for_step.push(runtfile.interpreter_for(command, block)?);
        }
        interpreters.push(for_step);
    }

    let mut transcript = String::new();
    let mut dropped = 0;
    let mut status = 0;
    for (step, interpreters) in plan.iter().zip(interpreters) {
        transcript.push_str(&format!("$ runt {}\n", shell_words(&step.words)));
        let output = tempfile::tempfile()?;
        let mut failed_to_start = None;
        for (block, interpreter) in step.invocation.command.blocks.iter().zip(interpreters) {
            let ran = eval::run(
                &interpreter,
                block.language(),
                &block.code,
                &step.invocation,
                location,
                Some(&output),
            );
            match ran {
                Ok(exit) => status = eval::exit_code(exit),
                Err(e) => {
                    status = e
                        .chain()
                        .find_map(|cause| cause.downcast_ref::<SpawnFailure>())
                        .map_or(1, SpawnFailure::exit_code);
                    failed_to_start = Some(e);
                }
            }
            if status != 0 {
                break;
            }
        }
        let (text, cut) = tail(&output)?;
        dropped += cut;
        transcript.push_str(&text);
        if !text.is_empty() && !text.ends_with('\n') {
            transcript.push('\n');
        }
        if let Some(e) = failed_to_start {
            transcript.push_str(&format!("{e:#}\n"));
        }
        transcript.push('\n');
        if status != 0 {
            break;
        }
    }
    transcript.push_str(&format!("Exited with status {status}."));

    // Keep the end, which is where the outcome is.
    let limit = OUTPUT_LIMIT as usize;
    if transcript.len() > limit {
        let mut start = transcript.len() - limit;
        while !transcript.is_char_boundary(start) {
            start += 1;
        }
        dropped += start as u64;
        transcript = transcript[start..].to_string();
    }
    if dropped > 0 {
        transcript = format!(
            "[The first {} of output was left out.]\n{transcript}",
            size(dropped)
        );
    }
    Ok((transcript, status))
}

/// The end of what was written to `output`, and how many bytes before it
/// were left out.
fn tail(output: &fs::File) -> Result<(String, u64)> {
    let mut output = output;
    let length = output.seek(SeekFrom::End(0))?;
    let start = length.saturating_sub(OUTPUT_LIMIT);
    output.seek(SeekFrom::Start(start))?;
    let mut bytes = vec![];
    output.read_to_end(&mut bytes)?;
    output.seek(SeekFrom::End(0))?;
    Ok((String::from_utf8_lossy(&bytes).into_owned(), start))
}

fn size(bytes: u64) -> String {
    if bytes >= 1024 * 1024 {
        format!("{:.1} MB", bytes as f64 / (1024.0 * 1024.0))
    } else if bytes >= 1024 {
        format!("{:.1} KB", bytes as f64 / 1024.0)
    } else {
        format!("{bytes} bytes")
    }
}

/// A command line as it could be typed, quoting words that need it.
fn shell_words(words: &[String]) -> String {
    words
        .iter()
        .map(|word| {
            let plain = !word.is_empty()
                && word
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || "-_=./:,@+%".contains(c));
            if plain {
                word.clone()
            } else {
                format!("'{}'", word.replace('\'', r"'\''"))
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// Turns a tool's inputs into what would be typed after `runt`.
fn command_line(command: &Command, arguments: &Map<String, Value>) -> Result<Vec<String>, String> {
    let mut words: Vec<String> = command.path.split_whitespace().map(String::from).collect();

    if command.args.is_empty() {
        if let Some(name) = arguments.keys().find(|name| *name != ARGS_INPUT) {
            return Err(format!(
                "`{name}` isn't an input of this tool. Pass the command's arguments in `{ARGS_INPUT}`."
            ));
        }
        let values = match arguments.get(ARGS_INPUT) {
            None | Some(Value::Null) => vec![],
            Some(Value::Array(values)) => values.clone(),
            Some(_) => return Err(format!("`{ARGS_INPUT}` must be a list of strings.")),
        };
        if !values.is_empty() {
            // After `--`, everything is the script's, even `--help`.
            words.push("--".to_string());
        }
        for value in &values {
            words.push(scalar(ARGS_INPUT, value)?);
        }
        return Ok(words);
    }

    if let Some(name) = arguments
        .keys()
        .find(|name| !command.args.iter().any(|spec| spec.name == **name))
    {
        let known: Vec<&str> = command.args.iter().map(|spec| spec.name.as_str()).collect();
        return Err(format!(
            "`{name}` isn't an input of this tool. Its inputs are: {}.",
            known.join(", ")
        ));
    }

    let given = |name: &str| arguments.get(name).filter(|value| !value.is_null());

    // Positionals go in order, so a later one can't be given without the
    // ones before it.
    let mut skipped: Option<&str> = None;
    for spec in command.args.iter().filter(|spec| spec.kind == Kind::Positional) {
        let Some(value) = given(&spec.name) else {
            if spec.required {
                return Err(format!("The input `{}` is required.", spec.name));
            }
            skipped.get_or_insert(&spec.name);
            continue;
        };
        if let Some(skipped) = skipped {
            return Err(format!(
                "`{}` was given without `{skipped}`, which comes before it. Give `{skipped}` too.",
                spec.name
            ));
        }
        match value {
            Value::Array(values) if spec.variadic => {
                if values.is_empty() {
                    return Err(format!("`{}` needs at least one value.", spec.name));
                }
                for value in values {
                    words.push(scalar(&spec.name, value)?);
                }
            }
            value => words.push(scalar(&spec.name, value)?),
        }
    }

    for spec in command.args.iter().filter(|spec| spec.kind != Kind::Positional) {
        let Some(value) = given(&spec.name) else {
            continue;
        };
        if spec.kind == Kind::Flag {
            match value {
                Value::Bool(true) => words.push(format!("--{}", spec.name)),
                Value::Bool(false) => {}
                _ => return Err(format!("`{}` must be true or false.", spec.name)),
            }
        } else {
            words.push(format!("--{}={}", spec.name, scalar(&spec.name, value)?));
        }
    }
    Ok(words)
}

/// One value as it would be typed.
fn scalar(name: &str, value: &Value) -> Result<String, String> {
    match value {
        Value::String(text) => Ok(text.clone()),
        Value::Number(number) => Ok(number.to_string()),
        _ => Err(format!("`{name}` must be a string or a number, not {value}.")),
    }
}
