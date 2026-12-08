//! Arguments a command declares in its Runtfile.
//!
//! A declaration is the inline code at the start of a list item:
//!
//! ```text
//! - `env`: where to deploy to
//! - `[count: int = 1]`: how many times
//! - `files...`: the files to send
//! - `-n, --dry-run`: print what would happen
//! - `--tag <tag = latest>`: image tag to deploy
//! - `--env <staging|prod>`: which environment
//! ```
//!
//! Every value is described by a slot with up to three parts, in this order:
//! `name: constraint = default`.

use anyhow::{anyhow, bail, Result};

/// The prefix of the environment variables that carry argument values.
pub const ENV_PREFIX: &str = "runt_";

#[derive(Debug, Clone, PartialEq)]
pub enum Kind {
    /// Identified by its position: `env`, `[region]`, `files...`.
    Positional,
    /// A switch with no value: `--dry-run`.
    Flag,
    /// A named value: `--tag <tag>`.
    Option,
}

/// What a value is allowed to be. runt only checks values against this; the
/// script always receives exactly what was typed.
#[derive(Debug, Clone, PartialEq)]
pub enum Constraint {
    Any,
    Int,
    Number,
    Choices(Vec<String>),
}

impl Constraint {
    /// Checks a value, returning why it was refused.
    pub fn check(&self, value: &str) -> Result<(), String> {
        match self {
            Constraint::Any => Ok(()),
            Constraint::Int => value
                .parse::<i64>()
                .map(|_| ())
                .map_err(|_| format!("`{value}` is not a whole number")),
            Constraint::Number => match value.parse::<f64>() {
                Ok(number) if number.is_finite() => Ok(()),
                _ => Err(format!("`{value}` is not a number")),
            },
            Constraint::Choices(choices) => {
                if choices.iter().any(|choice| choice == value) {
                    Ok(())
                } else {
                    Err(format!("`{value}` is not one of {}", choices.join(", ")))
                }
            }
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct ArgSpec {
    pub kind: Kind,
    /// The positional's name, or the option's long name without its dashes.
    pub name: String,
    pub short: Option<char>,
    /// The placeholder shown for an option's value in help, when one is given.
    pub value_name: Option<String>,
    pub constraint: Constraint,
    pub default: Option<String>,
    /// Only positionals can be required.
    pub required: bool,
    /// Takes one or more values. Only positionals can.
    pub variadic: bool,
    pub help: String,
}

impl ArgSpec {
    /// The name lowercased with hyphens as underscores: `dry-run` is `dry_run`.
    pub fn id(&self) -> String {
        self.name.to_lowercase().replace('-', "_")
    }

    /// The environment variable the script reads the value from.
    pub fn env_name(&self) -> String {
        format!("{ENV_PREFIX}{}", self.id())
    }
}

/// Parses one declaration, such as `--tag <tag = latest>`.
pub fn parse_declaration(declaration: &str, help: &str) -> Result<ArgSpec> {
    let declaration = declaration.trim();
    if declaration.is_empty() {
        bail!("it is empty");
    }
    let mut spec = if declaration.starts_with('-') {
        parse_option(declaration)?
    } else {
        parse_positional(declaration)?
    };

    if let Some(default) = &spec.default {
        spec.constraint
            .check(default)
            .map_err(|reason| anyhow!("its default doesn't fit: {reason}"))?;
    }
    spec.help = help.trim().to_string();
    Ok(spec)
}

/// Checks the arguments of one command against each other.
pub fn check_together(specs: &[ArgSpec]) -> Result<()> {
    for (i, spec) in specs.iter().enumerate() {
        for earlier in &specs[..i] {
            if earlier.id() == spec.id() {
                bail!("`{}` is declared twice", spec.name);
            }
            if spec.short.is_some() && earlier.short == spec.short {
                bail!("`-{}` is used by two options", spec.short.unwrap_or_default());
            }
        }
    }

    let positionals: Vec<&ArgSpec> = specs
        .iter()
        .filter(|spec| spec.kind == Kind::Positional)
        .collect();
    for (i, spec) in positionals.iter().enumerate() {
        let last = i == positionals.len() - 1;
        if spec.variadic && !last {
            bail!(
                "`{}...` takes every remaining value, so it must be the last positional",
                spec.name
            );
        }
        if spec.required && positionals[..i].iter().any(|earlier| !earlier.required) {
            bail!(
                "the required `{}` comes after an optional positional; put required ones first",
                spec.name
            );
        }
    }
    Ok(())
}

fn parse_positional(declaration: &str) -> Result<ArgSpec> {
    let (declaration, variadic) = match declaration.strip_suffix("...") {
        Some(rest) => (rest.trim_end(), true),
        None => (declaration, false),
    };

    let (body, optional) = if let Some(body) = enclosed(declaration, '<', '>') {
        (body, false)
    } else if let Some(body) = enclosed(declaration, '[', ']') {
        (body, true)
    } else if is_name(declaration) {
        (declaration, false)
    } else {
        bail!(
            "write a positional as `name`, `[name]` or `<name: constraint = default>`, \
             and an option as `--name`"
        );
    };

    let slot = parse_slot(body)?;
    let Some(name) = slot.name else {
        bail!("a positional needs a name, like `<env: {body}>`");
    };
    if variadic && slot.default.is_some() {
        bail!("`{name}...` can't have a default");
    }

    Ok(ArgSpec {
        kind: Kind::Positional,
        name,
        short: None,
        value_name: None,
        constraint: slot.constraint,
        required: !optional && slot.default.is_none(),
        default: slot.default,
        variadic,
        help: String::new(),
    })
}

fn parse_option(declaration: &str) -> Result<ArgSpec> {
    if declaration.ends_with("...") {
        bail!("options can't be repeated; only a positional can end in `...`");
    }

    // `-n, --dry-run` or `--tag <tag = latest>`: names, then an optional slot.
    let (names, slot) = match declaration.find(['<', '[']) {
        Some(index) => (declaration[..index].trim(), Some(declaration[index..].trim())),
        None => (declaration, None),
    };

    let mut long = None;
    let mut short = None;
    for part in names.split(',').map(str::trim) {
        if let Some(name) = part.strip_prefix("--") {
            if long.is_some() {
                bail!("it has two long names");
            }
            if !is_name(name) {
                bail!("`{part}` isn't a valid option name");
            }
            long = Some(name.to_string());
        } else if let Some(name) = part.strip_prefix('-') {
            let mut letters = name.chars();
            match (letters.next(), letters.next()) {
                (Some(letter), None) if letter.is_ascii_alphanumeric() && short.is_none() => {
                    short = Some(letter);
                }
                _ => bail!("`{part}` isn't a valid short option; use one letter, like `-n`"),
            }
        } else {
            bail!("`{part}` isn't an option name; options start with `--`");
        }
    }
    let Some(long) = long else {
        bail!("an option needs a long name, like `-n, --name`");
    };
    if long == "help" || long == "version" || short == Some('h') || short == Some('V') {
        bail!("`--help`, `-h`, `--version` and `-V` belong to runt");
    }

    let Some(slot) = slot else {
        return Ok(ArgSpec {
            kind: Kind::Flag,
            name: long,
            short,
            value_name: None,
            constraint: Constraint::Any,
            default: None,
            required: false,
            variadic: false,
            help: String::new(),
        });
    };

    let Some(body) = enclosed(slot, '<', '>') else {
        bail!("write an option's value as `<...>`, like `--{long} <{long}>`");
    };
    let slot = parse_slot(body)?;

    Ok(ArgSpec {
        kind: Kind::Option,
        name: long,
        short,
        value_name: slot.name,
        constraint: slot.constraint,
        default: slot.default,
        required: false,
        variadic: false,
        help: String::new(),
    })
}

struct Slot {
    name: Option<String>,
    constraint: Constraint,
    default: Option<String>,
}

/// Parses the inside of a slot: `name: constraint = default`, where every
/// part is optional. A slot that is only choices (`staging|prod`) has no name.
fn parse_slot(body: &str) -> Result<Slot> {
    let (body, default) = match body.split_once('=') {
        Some((body, default)) => {
            let default = default.trim();
            if default.is_empty() {
                bail!("there is nothing after the `=`");
            }
            (body, Some(default.to_string()))
        }
        None => (body, None),
    };

    let (name, constraint) = match body.split_once(':') {
        Some((name, constraint)) => (name.trim(), parse_constraint(constraint)?),
        None if body.contains('|') => ("", parse_constraint(body)?),
        None => (body.trim(), Constraint::Any),
    };

    let name = if name.is_empty() {
        None
    } else if is_name(name) {
        Some(name.to_string())
    } else {
        bail!("`{name}` isn't a valid name; use letters, digits, `-` and `_`");
    };

    Ok(Slot {
        name,
        constraint,
        default,
    })
}

fn parse_constraint(constraint: &str) -> Result<Constraint> {
    let constraint = constraint.trim();
    if constraint.contains('|') {
        let choices: Vec<String> = constraint
            .split('|')
            .map(|choice| choice.trim().to_string())
            .collect();
        for (i, choice) in choices.iter().enumerate() {
            if choice.is_empty() || choice.contains(char::is_whitespace) {
                bail!("each choice in `{constraint}` must be a single word");
            }
            if choices[..i].contains(choice) {
                bail!("the choice `{choice}` is listed twice");
            }
        }
        return Ok(Constraint::Choices(choices));
    }
    match constraint {
        "string" => Ok(Constraint::Any),
        "int" => Ok(Constraint::Int),
        "number" => Ok(Constraint::Number),
        "" => bail!("there is nothing after the `:`"),
        other => bail!(
            "`{other}` isn't a type; use `int`, `number`, `string`, or choices like `a|b`"
        ),
    }
}

/// The text between `open` and `close`, when they wrap the whole string.
fn enclosed(text: &str, open: char, close: char) -> Option<&str> {
    text.strip_prefix(open)?.strip_suffix(close)
}

fn is_name(text: &str) -> bool {
    let mut letters = text.chars();
    letters.next().is_some_and(|first| first.is_ascii_alphabetic())
        && letters.all(|letter| letter.is_ascii_alphanumeric() || letter == '-' || letter == '_')
}
