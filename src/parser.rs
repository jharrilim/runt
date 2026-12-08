use std::collections::HashMap;

use anyhow::{anyhow, bail, Result};
use comrak::nodes::{AstNode, NodeValue};
use comrak::{parse_document, Arena as TypedArena, ComrakOptions};
use la_arena::{Arena, Idx};
use yaml_rust2::{Yaml, YamlLoader};

use crate::runtfile::{canonical_lang, Command, Runtfile};

const FRONT_MATTER_DELIMITER: &str = "---";

/// Parses the Runtfile source into a code-level representation.
/// This is then used further on to generate a clap CLI.
pub fn parse(input: &str) -> Result<Runtfile> {
    let mut runtfile = Runtfile {
        commands: Arena::new(),
        interpreters: HashMap::new(),
    };

    // The returned nodes are created in the supplied Arena, and are bound by its lifetime.
    let arena = TypedArena::new();

    let mut options = ComrakOptions::default();
    options.extension.front_matter_delimiter = Some(FRONT_MATTER_DELIMITER.to_owned());

    let root = parse_document(&arena, input, &options);

    let root_cmd = runtfile.add_command(new_command(1));

    let mut cmd_idx: Idx<Command> = root_cmd;
    let mut front_matter: Option<String> = None;

    iter_nodes(root, &mut |node| match &node.data.borrow().value {
        NodeValue::FrontMatter(source) => {
            front_matter = Some(source.clone());
        }
        NodeValue::Text(text) => {
            let cmd = runtfile.command_mut(cmd_idx);

            if cmd.name.is_empty() {
                cmd.name = text.replace(' ', "-").to_lowercase();
            } else {
                cmd.description = text.clone();
            }
        }
        NodeValue::Heading(heading) => {
            if let Some(parent_index) = runtfile.find_parent(heading.level) {
                let index = runtfile.add_command(new_command(heading.level));
                let parent = runtfile.command_mut(parent_index);
                parent.subcommands.push(index);
                cmd_idx = index;
            }
        }
        NodeValue::CodeBlock(code) => {
            let cmd = runtfile.command_mut(cmd_idx);
            cmd.code = code.literal.clone();

            // The first word of the info string is the language, which is
            // also what GitHub highlights by. Anything after it names the
            // interpreter to run this block with.
            let mut words = code.info.split_whitespace();
            cmd.lang = words.next().map(canonical_lang);
            let interpreter: Vec<String> = words.map(String::from).collect();
            cmd.interpreter = (!interpreter.is_empty()).then_some(interpreter);
        }
        _ => (),
    });

    if let Some(front_matter) = front_matter {
        runtfile.interpreters = parse_front_matter(&front_matter)?;
    }

    Ok(runtfile)
}

fn new_command(level: u8) -> Command {
    Command {
        name: String::new(),
        description: String::new(),
        lang: None,
        interpreter: None,
        code: String::new(),
        level,
        subcommands: vec![],
    }
}

/// Reads the `interpreters` mapping out of the front matter. Each value is
/// either a string, split on whitespace, or a list of strings.
fn parse_front_matter(source: &str) -> Result<HashMap<String, Vec<String>>> {
    let source = source.trim();
    let source = source.strip_prefix(FRONT_MATTER_DELIMITER).unwrap_or(source);
    let source = source.strip_suffix(FRONT_MATTER_DELIMITER).unwrap_or(source);

    let docs = YamlLoader::load_from_str(source)
        .map_err(|e| anyhow!("The Runtfile's front matter is not valid YAML: {e}"))?;

    let mut interpreters = HashMap::new();
    let Some(doc) = docs.first() else {
        return Ok(interpreters);
    };

    let section = &doc["interpreters"];
    if section.is_badvalue() {
        return Ok(interpreters);
    }
    let Some(section) = section.as_hash() else {
        bail!("`interpreters` in the Runtfile's front matter must be a mapping of language to command.");
    };

    for (lang, value) in section {
        let Some(lang) = lang.as_str() else {
            bail!("Each key under `interpreters` in the front matter must be a language name.");
        };
        let interpreter: Vec<String> = match value {
            Yaml::String(command) => command.split_whitespace().map(String::from).collect(),
            Yaml::Array(parts) => parts
                .iter()
                .map(|part| part.as_str().map(String::from))
                .collect::<Option<_>>()
                .unwrap_or_default(),
            _ => vec![],
        };
        if interpreter.is_empty() {
            bail!("The interpreter for `{lang}` in the front matter must be a command, as a string or a list of strings.");
        }
        interpreters.insert(canonical_lang(lang), interpreter);
    }

    Ok(interpreters)
}

fn iter_nodes<'a, F>(node: &'a AstNode<'a>, f: &mut F)
where
    F: FnMut(&'a AstNode<'a>),
{
    f(node);
    for c in node.children() {
        iter_nodes(c, f);
    }
}
