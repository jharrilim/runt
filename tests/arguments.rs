//! The syntax for declaring arguments, and how declarations are found in a
//! Runtfile.

use runt::args::{parse_declaration, Constraint, Kind};
use runt::parser::parse;

fn spec(declaration: &str) -> runt::args::ArgSpec {
    parse_declaration(declaration, "").unwrap_or_else(|e| panic!("`{declaration}`: {e}"))
}

fn error(declaration: &str) -> String {
    parse_declaration(declaration, "")
        .expect_err(&format!("`{declaration}` should be refused"))
        .to_string()
}

fn choices(values: &[&str]) -> Constraint {
    Constraint::Choices(values.iter().map(|v| v.to_string()).collect())
}

#[test]
fn positionals() {
    let env = spec("env");
    assert_eq!(env.kind, Kind::Positional);
    assert_eq!(env.name, "env");
    assert!(env.required && !env.variadic);
    assert_eq!(spec("<env>"), env);

    let region = spec("[region]");
    assert!(!region.required);

    let files = spec("files...");
    assert!(files.required && files.variadic);
    assert!(spec("<files>...").variadic);
    assert!(!spec("[files]...").required);
}

#[test]
fn positionals_with_constraints_and_defaults() {
    let env = spec("<env: staging|prod>");
    assert_eq!(env.constraint, choices(&["staging", "prod"]));
    assert!(env.required);

    let count = spec("[count: int = 1]");
    assert_eq!(count.constraint, Constraint::Int);
    assert_eq!(count.default.as_deref(), Some("1"));
    assert!(!count.required);

    // A default makes a value optional whichever brackets it is in.
    assert!(!spec("<count = 1>").required);

    assert_eq!(spec("<ratio: number>").constraint, Constraint::Number);
    assert_eq!(spec("<name: string>").constraint, Constraint::Any);
    assert!(spec("<ports: int>...").variadic);
}

#[test]
fn flags() {
    let dry_run = spec("--dry-run");
    assert_eq!(dry_run.kind, Kind::Flag);
    assert_eq!(dry_run.name, "dry-run");
    assert_eq!(dry_run.short, None);
    assert_eq!(dry_run.env_name(), "runt_dry_run");

    assert_eq!(spec("-n, --dry-run").short, Some('n'));
    assert_eq!(spec("--dry-run, -n").short, Some('n'));
}

#[test]
fn options() {
    let tag = spec("--tag <tag>");
    assert_eq!(tag.kind, Kind::Option);
    assert_eq!(tag.name, "tag");
    assert_eq!(tag.value_name.as_deref(), Some("tag"));
    assert_eq!(tag.constraint, Constraint::Any);
    assert_eq!(tag.default, None);

    assert_eq!(spec("--tag <tag = latest>").default.as_deref(), Some("latest"));
    assert_eq!(spec("--tag <tag=latest>").default.as_deref(), Some("latest"));

    let port = spec("-p, --port <port: int = 8080>");
    assert_eq!(port.short, Some('p'));
    assert_eq!(port.constraint, Constraint::Int);
    assert_eq!(port.default.as_deref(), Some("8080"));

    // The placeholder is only for help; the variable is named after the option.
    let output = spec("--out-dir <path>");
    assert_eq!(output.value_name.as_deref(), Some("path"));
    assert_eq!(output.env_name(), "runt_out_dir");
}

#[test]
fn option_choices_need_no_placeholder() {
    let env = spec("--env <staging|prod>");
    assert_eq!(env.value_name, None);
    assert_eq!(env.constraint, choices(&["staging", "prod"]));

    let with_default = spec("--env <staging|prod = staging>");
    assert_eq!(with_default.default.as_deref(), Some("staging"));

    let named = spec("--env <target: staging|prod>");
    assert_eq!(named.value_name.as_deref(), Some("target"));
    assert_eq!(named.constraint, choices(&["staging", "prod"]));
}

#[test]
fn defaults_must_fit_their_constraint() {
    assert!(error("[count: int = many]").contains("default doesn't fit"));
    assert!(error("--env <staging|prod = dev>").contains("default doesn't fit"));
    assert!(error("--ratio <r: number = half>").contains("default doesn't fit"));
}

#[test]
fn values_are_checked_against_constraints() {
    assert!(Constraint::Int.check("-12").is_ok());
    assert!(Constraint::Int.check("1.5").is_err());
    assert!(Constraint::Int.check("ten").is_err());
    assert!(Constraint::Number.check("1.5").is_ok());
    assert!(Constraint::Number.check("-3").is_ok());
    assert!(Constraint::Number.check("nan").is_err());
    assert!(Constraint::Number.check("inf").is_err());
    assert!(choices(&["a", "b"]).check("a").is_ok());
    assert!(choices(&["a", "b"]).check("A").is_err());
}

#[test]
fn malformed_declarations_are_refused() {
    for declaration in [
        "",
        "two words",
        "<>",
        "<: int>",
        "<staging|prod>",
        "<count: integer>",
        "<count: >",
        "<count = >",
        "<env: a|>",
        "<env: a|a>",
        "<9lives>",
        "files... = a",
        "<files = a>...",
        "-n",
        "--",
        "--tag [tag]",
        "--tag tag",
        "--tag <tag>...",
        "-nn, --dry-run",
        "--a, --b",
        "--help",
        "-h, --host <host>",
        "--version",
    ] {
        error(declaration);
    }
}

// ---- in a Runtfile ----

fn runtfile(list: &str) -> String {
    format!("# runt\n\n## Go\n\nDo it\n\n{list}\n\n```bash\ntrue\n```\n")
}

fn declared(list: &str) -> Vec<String> {
    let parsed = parse(&runtfile(list)).unwrap();
    let go = parsed.find_command_by_name("go").unwrap();
    go.args.iter().map(|arg| arg.name.clone()).collect()
}

#[test]
fn list_items_starting_with_code_and_a_colon_declare_arguments() {
    let parsed = parse(&runtfile(
        "- `env`: where to *deploy* to\n- `--tag <tag>`: the `image` tag,\n  on two lines\n- `--dry-run`",
    ))
    .unwrap();
    let go = parsed.find_command_by_name("go").unwrap();

    assert_eq!(go.args.len(), 3);
    assert_eq!(go.args[0].help, "where to deploy to");
    assert_eq!(go.args[1].help, "the image tag, on two lines");
    assert_eq!(go.args[2].help, "");
    // The description is untouched by the list.
    assert_eq!(go.description, "Do it");
}

#[test]
fn other_list_items_are_notes() {
    assert_eq!(
        declared(
            "- `npm` must be installed\n\
             - Run `make` first: it matters\n\
             - plain note\n\
             - `env`: the only argument\n\
             - [`link`](https://example.com): not code first"
        ),
        ["env"]
    );
}

#[test]
fn ordered_lists_and_separate_lists_both_count() {
    assert_eq!(declared("1. `first`: one\n2. `second`: two"), ["first", "second"]);
    assert_eq!(declared("- `first`: one\n\nSome prose.\n\n- `--flag`: two"), ["first", "flag"]);
}

#[test]
fn a_bad_declaration_fails_the_runtfile_and_names_the_command() {
    let error = parse(&runtfile("- `<count: integer>`: how many")).unwrap_err().to_string();
    assert!(error.contains("`<count: integer>`"), "{error}");
    assert!(error.contains("of `go`"), "{error}");
    assert!(error.contains("isn't a type"), "{error}");
}

#[test]
fn declarations_are_checked_against_each_other() {
    for (list, expected) in [
        ("- `a`: x\n- `a`: y", "declared twice"),
        ("- `--dry-run`: x\n- `dry_run`: y", "declared twice"),
        ("- `-a, --alpha`: x\n- `-a, --all`: y", "two options"),
        ("- `files...`: x\n- `last`: y", "must be the last positional"),
        ("- `[maybe]`: x\n- `must`: y", "required ones first"),
    ] {
        let error = parse(&runtfile(list)).unwrap_err().to_string();
        assert!(error.contains(expected), "{list:?} gave: {error}");
    }
}

#[test]
fn arguments_need_a_code_block() {
    let error = parse("# runt\n\n## Group\n\n- `env`: where\n\n### Child\n\n```bash\ntrue\n```\n")
        .unwrap_err()
        .to_string();
    assert!(error.contains("no code block"), "{error}");
}
