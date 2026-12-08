use std::collections::HashMap;

use anyhow::{bail, Result};
use la_arena::{Arena, Idx};

use crate::args::ArgSpec;

pub const ABOUT: &str = "Run commands defined in a Runtfile.";

/// The version of runt itself, as shown by `runt --version`.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

/// The language assumed for a code block that has no info string.
pub const DEFAULT_LANG: &str = "bash";

/// One fenced code block of a command.
#[derive(Debug, Clone, PartialEq)]
pub struct Block {
    /// The language tag (the first word of the info string), in canonical
    /// form. `None` when the block has no tag.
    pub lang: Option<String>,
    /// An interpreter given in the info string after the language tag.
    /// Takes precedence over everything else.
    pub interpreter: Option<Vec<String>>,
    pub code: String,
}

impl Block {
    /// The language used to pick an interpreter and a file extension.
    pub fn language(&self) -> &str {
        self.lang.as_deref().unwrap_or(DEFAULT_LANG)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Command {
    pub name: String,
    pub description: String,
    /// The code blocks under the heading. They run in order, and each can
    /// be in a different language.
    pub blocks: Vec<Block>,
    /// The arguments declared in lists under the heading. When there are
    /// none, everything on the command line is passed to the script as is.
    pub args: Vec<ArgSpec>,
    pub level: u8,
    pub subcommands: Vec<Idx<Command>>,
}

impl Command {
    /// Whether there is anything to run. A command without code is a group.
    pub fn has_code(&self) -> bool {
        !self.blocks.is_empty()
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Runtfile {
    pub commands: Arena<Command>,
    /// Interpreters declared in the front matter, keyed by canonical language.
    pub interpreters: HashMap<String, Vec<String>>,
}

impl Runtfile {
    pub fn add_command(&mut self, command: Command) -> Idx<Command> {
        self.commands.alloc(command)
    }

    /// The command a new heading of this level belongs under: the most
    /// recent command one level up.
    pub fn find_parent(&self, level: u8) -> Option<Idx<Command>> {
        self.commands
            .iter()
            .rev()
            .find(|(_, command)| command.level == level - 1)
            .map(|(index, _)| index)
    }

    pub fn command(&self, index: Idx<Command>) -> &Command {
        &self.commands[index]
    }

    pub fn command_mut(&mut self, index: Idx<Command>) -> &mut Command {
        &mut self.commands[index]
    }

    pub fn find_command_by_name(&self, name: &str) -> Option<&Command> {
        self.commands.iter().find(|c| c.1.name == name).map(|c| c.1)
    }

    pub fn root_command(&self) -> &Command {
        self.commands.iter().next().unwrap().1
    }

    /// Works out the program (and leading arguments) used to run a block.
    ///
    /// Precedence: the code block's own info string, then the front matter,
    /// then the built-in defaults.
    pub fn interpreter_for(&self, command: &Command, block: &Block) -> Result<Vec<String>> {
        if let Some(interpreter) = &block.interpreter {
            return Ok(interpreter.clone());
        }
        let lang = block.language();
        if let Some(interpreter) = self.interpreters.get(lang) {
            return Ok(interpreter.clone());
        }
        if let Some(interpreter) = default_interpreter(lang) {
            return Ok(interpreter);
        }
        bail!(
            "No interpreter is known for `{lang}` (command `{name}`).\n\
             Name one after the language in the code block, e.g. ```{lang} my-interpreter,\n\
             or add it to the front matter of the Runtfile:\n\n\
             ---\n\
             interpreters:\n  {lang}: my-interpreter\n\
             ---",
            name = command.name,
        )
    }
}

/// Folds language aliases and casing into one name, so that `py` and
/// `Python` both look up the same interpreter.
pub fn canonical_lang(lang: &str) -> String {
    let lang = lang.to_lowercase();
    match lang.as_str() {
        "py" => "python".to_string(),
        "js" => "javascript".to_string(),
        "ts" => "typescript".to_string(),
        "rb" => "ruby".to_string(),
        "shell" => "sh".to_string(),
        _ => lang,
    }
}

/// The interpreter used for a (canonical) language when the Runtfile doesn't
/// say otherwise.
pub fn default_interpreter(lang: &str) -> Option<Vec<String>> {
    let program = match lang {
        "bash" => "bash",
        "sh" => "sh",
        "zsh" => "zsh",
        "fish" => "fish",
        // Windows installs of Python have no `python3`.
        "python" if cfg!(windows) => "python",
        "python" => "python3",
        "javascript" => "node",
        "ruby" => "ruby",
        "perl" => "perl",
        "php" => "php",
        "lua" => "lua",
        _ => return None,
    };
    Some(vec![program.to_string()])
}

/// The file extension a script in this (canonical) language is saved with.
/// Unknown languages use the language tag itself.
pub fn extension(lang: &str) -> &str {
    match lang {
        "bash" | "sh" => "sh",
        "python" => "py",
        "javascript" => "js",
        "typescript" => "ts",
        "ruby" => "rb",
        "perl" => "pl",
        _ => lang,
    }
}
