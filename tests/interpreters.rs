//! How a code block's language tag is turned into the program that runs it.

use runt::parser::parse;
use runt::runtfile::Runtfile;

fn interpreter(runtfile: &Runtfile, command: &str) -> Vec<String> {
    let command = runtfile.find_command_by_name(command).unwrap();
    runtfile.interpreter_for(command, &command.blocks[0]).unwrap()
}

fn runtfile_with_block(info: &str) -> Runtfile {
    parse(&format!("# runt\n\n## go\n\n```{info}\ntrue\n```\n")).unwrap()
}

#[test]
fn built_in_defaults() {
    // Windows installs of Python have no `python3`.
    let python = if cfg!(windows) { "python" } else { "python3" };
    for (info, expected) in [
        ("bash", "bash"),
        ("sh", "sh"),
        ("python", python),
        ("py", python),
        ("Python", python),
        ("javascript", "node"),
        ("js", "node"),
        ("ruby", "ruby"),
        ("rb", "ruby"),
    ] {
        let runtfile = runtfile_with_block(info);
        assert_eq!(interpreter(&runtfile, "go"), [expected], "for `{info}`");
    }
}

#[test]
fn powershell_and_cmd_defaults() {
    // Windows PowerShell on Windows; the cross-platform one everywhere else.
    let windows_flags = ["-NoProfile", "-ExecutionPolicy", "Bypass", "-File"];
    for (info, program) in [("powershell", "powershell"), ("ps1", "powershell"), ("pwsh", "pwsh")] {
        let runtfile = runtfile_with_block(info);
        let interpreter = interpreter(&runtfile, "go");
        if cfg!(windows) {
            assert_eq!(interpreter[0], program, "for `{info}`");
            assert_eq!(interpreter[1..], windows_flags, "for `{info}`");
        } else {
            assert_eq!(interpreter, ["pwsh", "-NoProfile", "-File"], "for `{info}`");
        }
    }

    // A batch file is run directly, so it has no interpreter at all.
    for info in ["cmd", "bat", "batch"] {
        let runtfile = runtfile_with_block(info);
        let command = runtfile.find_command_by_name("go").unwrap();
        let resolved = runtfile.interpreter_for(command, &command.blocks[0]);
        if cfg!(windows) {
            assert_eq!(resolved.unwrap(), Vec::<String>::new(), "for `{info}`");
        } else {
            assert!(resolved.is_err(), "for `{info}`");
        }
    }
}

#[test]
fn scripts_are_written_the_way_their_language_needs() {
    use runt::runtfile::{extension, script_text};

    assert_eq!(script_text("bash", "echo a\necho b\n"), "echo a\necho b\n");
    assert_eq!(script_text("cmd", "echo a\necho b\n"), "@echo off\r\necho a\r\necho b\r\n");
    assert_eq!(script_text("powershell", "Write-Output a"), "\u{feff}Write-Output a");
    assert_eq!(script_text("pwsh", "Write-Output a"), "\u{feff}Write-Output a");

    assert_eq!(extension("powershell"), "ps1");
    assert_eq!(extension("pwsh"), "ps1");
    assert_eq!(extension("cmd"), "bat");
}

#[test]
fn untagged_block_defaults_to_bash() {
    let runtfile = runtfile_with_block("");
    let command = runtfile.find_command_by_name("go").unwrap();
    assert_eq!(command.blocks[0].lang, None);
    assert_eq!(interpreter(&runtfile, "go"), ["bash"]);
}

#[test]
fn info_string_names_the_interpreter() {
    let runtfile = runtfile_with_block("python uv run python");
    let command = runtfile.find_command_by_name("go").unwrap();
    assert_eq!(command.blocks[0].lang.as_deref(), Some("python"));
    assert_eq!(interpreter(&runtfile, "go"), ["uv", "run", "python"]);
}

#[test]
fn front_matter_overrides_the_default() {
    let runtfile = parse(
        "---\ninterpreters:\n  python: uv run python\n---\n\n# runt\n\n## go\n\n```python\npass\n```\n",
    )
    .unwrap();
    assert_eq!(runtfile.root_command().name, "runt");
    assert_eq!(interpreter(&runtfile, "go"), ["uv", "run", "python"]);
}

#[test]
fn front_matter_accepts_a_list() {
    let runtfile = parse(
        "---\ninterpreters:\n  python: [uv, run, python]\n---\n\n# runt\n\n## go\n\n```python\npass\n```\n",
    )
    .unwrap();
    assert_eq!(interpreter(&runtfile, "go"), ["uv", "run", "python"]);
}

#[test]
fn front_matter_and_tags_share_aliases() {
    // Declared as `py`, used as `python`, and the other way round.
    for (declared, used) in [("py", "python"), ("python", "py"), ("js", "javascript")] {
        let runtfile = parse(&format!(
            "---\ninterpreters:\n  {declared}: custom\n---\n\n# runt\n\n## go\n\n```{used}\n1\n```\n"
        ))
        .unwrap();
        assert_eq!(interpreter(&runtfile, "go"), ["custom"]);
    }
}

#[test]
fn info_string_beats_front_matter() {
    let runtfile = parse(
        "---\ninterpreters:\n  python: from-front-matter\n---\n\n# runt\n\n## go\n\n```python from-block\npass\n```\n",
    )
    .unwrap();
    assert_eq!(interpreter(&runtfile, "go"), ["from-block"]);
}

#[test]
fn front_matter_can_teach_a_new_language() {
    let runtfile = parse(
        "---\ninterpreters:\n  typescript: npx tsx\n---\n\n# runt\n\n## go\n\n```ts\n1\n```\n",
    )
    .unwrap();
    assert_eq!(interpreter(&runtfile, "go"), ["npx", "tsx"]);
}

#[test]
fn unknown_language_is_an_error_only_when_resolved() {
    // Parsing succeeds, so the rest of the Runtfile stays usable.
    let runtfile = runtfile_with_block("brainfuck");
    let command = runtfile.find_command_by_name("go").unwrap();
    let error = runtfile.interpreter_for(command, &command.blocks[0]).unwrap_err().to_string();
    assert!(error.contains("No interpreter is known for `brainfuck`"), "{error}");
}

#[test]
fn invalid_front_matter_is_an_error() {
    for front_matter in [
        "interpreters: [unclosed",
        "interpreters: python3",
        "interpreters:\n  python: 3",
        "interpreters:\n  python: \"\"",
    ] {
        let source = format!("---\n{front_matter}\n---\n\n# runt\n");
        assert!(parse(&source).is_err(), "accepted: {front_matter}");
    }
}

#[test]
fn front_matter_without_interpreters_is_fine() {
    let runtfile = parse("---\ntitle: hello\n---\n\n# runt\n").unwrap();
    assert!(runtfile.interpreters.is_empty());
    assert_eq!(runtfile.root_command().name, "runt");
}
