use std::collections::HashMap;

use anyhow::{anyhow, bail, Result};
use comrak::nodes::{AstNode, NodeValue};
use comrak::{parse_document, Arena as TypedArena, Options};
use la_arena::{Arena, Idx};
use yaml_rust2::{Yaml, YamlLoader};

use crate::args::{check_together, parse_declaration};
use crate::compile::{
    COMPLETIONS_OPTION, FILE_OPTION, INTERACTIVE_OPTION, INTERACTIVE_SHORT, MCP_OPTION,
};
use crate::deps::{self, Inline};
use crate::runtfile::{canonical_lang, Block, Command, Runtfile};

const FRONT_MATTER_DELIMITER: &str = "---";

/// The words a list item starts with to say how agents may use a command.
const AGENTS_MARKER: &str = "Agents:";

/// Parses the Runtfile source into a code-level representation.
/// This is then used further on to generate a clap CLI.
pub fn parse(input: &str) -> Result<Runtfile> {
    let mut runtfile = Runtfile {
        commands: Arena::new(),
        interpreters: HashMap::new(),
    };

    // The returned nodes are created in the supplied Arena, and are bound by its lifetime.
    let arena = TypedArena::new();

    let mut options = Options::default();
    options.extension.front_matter_delimiter = Some(FRONT_MATTER_DELIMITER.to_owned());

    let root = parse_document(&arena, input, &options);

    let root_cmd = runtfile.add_command(new_command(1));

    let mut cmd_idx: Idx<Command> = root_cmd;
    let mut front_matter: Option<String> = None;
    let mut has_title = false;
    let mut anchors = HashMap::new();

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
                let anchor = deps::anchor(title, &mut anchors);

                // The first top-level heading is the title of the Runtfile.
                if heading.level == 1 {
                    if has_title {
                        bail!(
                            "A Runtfile can only have one `#` title, but found a second: `# {title}`.\n\
                             Use `##` or deeper for commands."
                        );
                    }
                    has_title = true;
                    let root = runtfile.command_mut(root_cmd);
                    root.name = name;
                    root.anchor = anchor;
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
                let parent_path = &runtfile.command(parent_index).path;
                command.path = if parent_path.is_empty() {
                    name.clone()
                } else {
                    format!("{parent_path} {name}")
                };
                command.name = name;
                command.anchor = anchor;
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
                // An empty block has nothing to run.
                if code.literal.trim().is_empty() {
                    continue;
                }

                // The first word of the info string is the language, which is
                // also what GitHub highlights by. Anything after it names the
                // interpreter to run this block with.
                let mut words = code.info.split_whitespace();
                let lang = words.next().map(canonical_lang);
                let interpreter: Vec<String> = words.map(String::from).collect();
                runtfile.command_mut(cmd_idx).blocks.push(Block {
                    lang,
                    interpreter: (!interpreter.is_empty()).then_some(interpreter),
                    // A Runtfile saved with Windows line endings would
                    // otherwise hand `\r` to the script, which breaks shells.
                    code: code.literal.replace("\r\n", "\n"),
                });
            }
            NodeValue::List(_) => {
                for item in node.children() {
                    if let Some(setting) = agents_setting(item) {
                        let cmd = runtfile.command_mut(cmd_idx);
                        match setting.as_str() {
                            "hidden" => cmd.hidden = true,
                            other => bail!(
                                "`Agents: {other}` under `{}` isn't a setting runt knows. \
                                 The only one is `Agents: hidden`.",
                                display_name(cmd)
                            ),
                        }
                        continue;
                    }
                    if let Some(found) = deps::read_item(inlines_of(item)) {
                        let cmd = runtfile.command_mut(cmd_idx);
                        let found = found.map_err(|reason| {
                            anyhow!(
                                "Can't read the dependencies of `{}`: {reason}.",
                                display_name(cmd)
                            )
                        })?;
                        cmd.deps.extend(found);
                        continue;
                    }
                    let Some((declaration, help)) = declaration_in(item) else {
                        continue;
                    };
                    let cmd = runtfile.command_mut(cmd_idx);
                    let spec = parse_declaration(&declaration, &help).map_err(|reason| {
                        anyhow!(
                            "Can't read the argument `{declaration}` of `{}`: {reason}.",
                            display_name(cmd)
                        )
                    })?;
                    cmd.args.push(spec);
                }
            }
            _ => (),
        }
    }

    // The top-level command already has runt's own options.
    let reserved = [FILE_OPTION, COMPLETIONS_OPTION, MCP_OPTION, INTERACTIVE_OPTION];
    if let Some(taken) = runtfile.root_command().args.iter().find(|arg| {
        reserved.contains(&arg.id().as_str()) || arg.short == Some(INTERACTIVE_SHORT)
    }) {
        bail!(
            "The Runtfile's own command can't declare `{}`: `--{FILE_OPTION}`, \
             `--{COMPLETIONS_OPTION}`, `--{MCP_OPTION}` and `-{INTERACTIVE_SHORT}, \
             --{INTERACTIVE_OPTION}` belong to runt there. Rename it, or move it to a command.",
            taken.name
        );
    }

    for (_, cmd) in runtfile.commands.iter() {
        if cmd.args.is_empty() {
            continue;
        }
        check_together(&cmd.args)
            .map_err(|reason| anyhow!("In the arguments of `{}`: {reason}.", display_name(cmd)))?;
        if !cmd.has_code() {
            bail!(
                "`{}` declares arguments but has no code block to pass them to.",
                display_name(cmd)
            );
        }
    }

    for (_, cmd) in runtfile.commands.iter() {
        deps::check_references(cmd).map_err(|reason| {
            anyhow!("In the dependencies of `{}`: {reason}.", display_name(cmd))
        })?;
    }
    deps::resolve(&mut runtfile)?;

    if let Some(front_matter) = front_matter {
        runtfile.interpreters = parse_front_matter(&front_matter)?;
    }

    Ok(runtfile)
}

fn new_command(level: u8) -> Command {
    Command {
        name: String::new(),
        description: String::new(),
        blocks: vec![],
        args: vec![],
        deps: vec![],
        hidden: false,
        anchor: String::new(),
        path: String::new(),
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

/// How a command is referred to in an error message.
fn display_name(cmd: &Command) -> &str {
    if cmd.name.is_empty() {
        "the Runtfile"
    } else {
        &cmd.name
    }
}

/// If a list item declares an argument, its declaration and help text.
///
/// An item declares an argument when it starts with inline code that is
/// either followed by a colon or is the whole item:
///
/// ```text
/// - `--tag <tag>`: image tag to deploy
/// - `--dry-run`
/// ```
///
/// Anything else, such as "`npm` must be installed", is an ordinary note.
fn declaration_in<'a>(item: &'a AstNode<'a>) -> Option<(String, String)> {
    let mut blocks = item.children();
    let paragraph = blocks.next()?;
    if !matches!(paragraph.data.borrow().value, NodeValue::Paragraph) {
        return None;
    }

    let mut inlines = paragraph.children();
    let declaration = match &inlines.next()?.data.borrow().value {
        NodeValue::Code(code) => code.literal.clone(),
        _ => return None,
    };

    let mut rest = String::new();
    for inline in inlines {
        match &inline.data.borrow().value {
            NodeValue::Text(literal) => rest.push_str(literal),
            NodeValue::Code(code) => rest.push_str(&code.literal),
            NodeValue::SoftBreak | NodeValue::LineBreak => rest.push(' '),
            _ => collect_text(inline, &mut rest),
        }
    }

    if rest.trim().is_empty() {
        // The code is the whole first line; it must be the whole item too.
        return blocks.next().is_none().then_some((declaration, String::new()));
    }
    let help = rest.trim_start().strip_prefix(':')?;
    Some((declaration, help.trim().to_string()))
}

/// The words after `Agents:`, when a list item starts with it.
fn agents_setting<'a>(item: &'a AstNode<'a>) -> Option<String> {
    let paragraph = item.first_child()?;
    if !matches!(paragraph.data.borrow().value, NodeValue::Paragraph) {
        return None;
    }
    let text = text_of(paragraph);
    let setting = text.trim_start().strip_prefix(AGENTS_MARKER)?;
    Some(setting.trim().to_string())
}

/// The inline content of a list item's first paragraph, in the terms
/// dependencies are read in.
fn inlines_of<'a>(item: &'a AstNode<'a>) -> Vec<Inline> {
    let Some(paragraph) = item.first_child() else {
        return vec![];
    };
    if !matches!(paragraph.data.borrow().value, NodeValue::Paragraph) {
        return vec![];
    }
    paragraph
        .children()
        .map(|inline| match &inline.data.borrow().value {
            NodeValue::Text(text) => Inline::Text(text.to_string()),
            NodeValue::SoftBreak | NodeValue::LineBreak => Inline::Text(" ".to_string()),
            NodeValue::Link(link) => Inline::Link(link.url.clone()),
            NodeValue::Code(code) => Inline::Code(code.literal.clone()),
            _ => Inline::Other,
        })
        .collect()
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
