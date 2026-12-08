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
    let mut has_title = false;

    // Only top-level blocks matter: headings declare commands, and the
    // paragraphs and code blocks after a heading belong to its command.
    for node in root.children() {
        match &node.data.borrow().value {
            NodeValue::FrontMatter(source) => {
                front_matter = Some(source.clone());
            }
            NodeValue::Heading(heading) => {
                let title = text_of(node);
                let title = title.trim();
                let name = title
                    .split_whitespace()
                    .collect::<Vec<_>>()
                    .join("-")
                    .to_lowercase();

                // The first top-level heading is the title of the Runtfile.
                if heading.level == 1 {
                    if has_title {
                        bail!(
                            "A Runtfile can only have one `#` title, but found a second: `# {title}`.\n\
                             Use `##` or deeper for commands."
                        );
                    }
                    has_title = true;
                    runtfile.command_mut(root_cmd).name = name;
                    cmd_idx = root_cmd;
                    continue;
                }

                let Some(parent_index) = runtfile.find_parent(heading.level) else {
                    let hashes = "#".repeat(heading.level as usize);
                    let parent_hashes = "#".repeat(heading.level as usize - 1);
                    bail!(
                        "The heading `{hashes} {title}` skips a level: \
                         there is no `{parent_hashes}` heading above it to nest it under."
                    );
                };
                let mut command = new_command(heading.level);
                command.name = name;
                let index = runtfile.add_command(command);
                runtfile.command_mut(parent_index).subcommands.push(index);
                cmd_idx = index;
            }
            NodeValue::Paragraph => {
                let text = text_of(node);
                let cmd = runtfile.command_mut(cmd_idx);
                if !cmd.description.is_empty() {
                    cmd.description.push_str("\n\n");
                }
                cmd.description.push_str(text.trim());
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
        }
    }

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

/// The plain text of a heading or paragraph, with any formatting (links,
/// emphasis, inline code) reduced to the words inside it.
fn text_of<'a>(node: &'a AstNode<'a>) -> String {
    let mut text = String::new();
    collect_text(node, &mut text);
    text
}

fn collect_text<'a>(node: &'a AstNode<'a>, text: &mut String) {
    for child in node.children() {
        match &child.data.borrow().value {
            NodeValue::Text(literal) => text.push_str(literal),
            NodeValue::Code(code) => text.push_str(&code.literal),
            NodeValue::SoftBreak | NodeValue::LineBreak => text.push(' '),
            _ => collect_text(child, text),
        }
    }
}
