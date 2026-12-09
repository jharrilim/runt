//! Shell completions.
//!
//! A Runtfile's commands are only known when runt reads it, so completions
//! can't be a fixed script. Each shell gets a few lines that call back into
//! runt (`runt __complete <shell> -- <words>`) to ask what could come next
//! for the Runtfile in effect.

use clap::{Arg, Command};

/// The hidden command the shell scripts call.
pub const COMPLETE_COMMAND: &str = "__complete";

pub const SHELLS: [&str; 3] = ["bash", "zsh", "fish"];

/// The script to load into a shell to turn completions on.
pub fn script(shell: &str) -> Option<&'static str> {
    match shell {
        "bash" => Some(BASH),
        "zsh" => Some(ZSH),
        "fish" => Some(FISH),
        _ => None,
    }
}

const BASH: &str = r#"# runt completions for bash. Load with:
#   eval "$(runt --completions bash)"
_runt() {
    # The words after `runt`, up to the one being completed. They are taken
    # before IFS changes: bash 3.2, which macOS ships, joins a sliced array
    # into one word when IFS has no space in it.
    local words=("${COMP_WORDS[@]:1:$COMP_CWORD}")
    local IFS=$'\n'
    COMPREPLY=($(runt __complete bash -- "${words[@]}" 2>/dev/null))
}
# When runt has nothing to suggest, fall back to file names.
complete -o default -F _runt runt
"#;

const ZSH: &str = r#"#compdef runt
# runt completions for zsh. Load with:
#   source <(runt --completions zsh)
# near the end of ~/.zshrc, after anything that runs compinit (running it
# again clears this), or save this as a file named _runt on your $fpath.
_runt() {
    local -a candidates
    candidates=("${(@f)$(runt __complete zsh -- "${(@)words[2,CURRENT]}" 2>/dev/null)}")
    if [[ -n "${candidates[1]}" ]]; then
        _describe 'runt' candidates
    else
        # When runt has nothing to suggest, fall back to file names.
        _files
    fi
}

if [ "$funcstack[1]" = "_runt" ]; then
    _runt "$@"
else
    compdef _runt runt
fi
"#;

const FISH: &str = r#"# runt completions for fish. Load with:
#   runt --completions fish | source
function __runt_complete
    set -l words (commandline -opc) (commandline -ct)
    set -l candidates (runt __complete fish -- $words[2..-1] 2>/dev/null)
    if test (count $candidates) -gt 0
        printf '%s\n' $candidates
    else
        # When runt has nothing to suggest, fall back to file names.
        __fish_complete_path (commandline -ct)
    end
end
complete -c runt -f -a '(__runt_complete)'
"#;

/// Something that could be typed next, and what it is.
#[derive(Debug, Clone, PartialEq)]
pub struct Candidate {
    pub value: String,
    pub help: String,
}

impl Candidate {
    fn new(value: impl Into<String>, help: impl Into<String>) -> Candidate {
        // Help is shown on one line beside the value.
        let help: String = help.into();
        let help = help.lines().next().unwrap_or_default().trim().to_string();
        Candidate {
            value: value.into(),
            help,
        }
    }

    /// The line a shell's completion script expects for this candidate.
    pub fn render(&self, shell: &str) -> String {
        match shell {
            // `_describe` takes `value:description`; a colon in the value
            // has to be escaped.
            "zsh" if !self.help.is_empty() => {
                format!("{}:{}", self.value.replace(':', "\\:"), self.help)
            }
            "fish" if !self.help.is_empty() => format!("{}\t{}", self.value, self.help),
            _ => self.value.clone(),
        }
    }
}

/// What could complete the last of `words`, given the ones before it.
///
/// `words` is everything typed after `runt`, ending with the word being
/// completed, which is empty when the cursor follows a space.
pub fn complete(cli: &Command, words: &[String]) -> Vec<Candidate> {
    let Some((current, earlier)) = words.split_last() else {
        return vec![];
    };

    // Walk the earlier words to find which command we are in, and whether
    // the word being completed is the value of an option.
    let mut command = cli;
    let mut is_root = true;
    let mut positionals_seen = 0;
    let mut awaiting_value: Option<&Arg> = None;
    let mut passthrough = false;

    for word in earlier {
        if passthrough {
            continue;
        }
        if awaiting_value.take().is_some() {
            continue;
        }
        if word == "--" {
            passthrough = true;
        } else if let Some(long) = word.strip_prefix("--") {
            // `--name=value` carries its value with it.
            if !long.contains('=') {
                awaiting_value = option(command, |arg| arg.get_long() == Some(long));
            }
        } else if let Some(short) = short_flag(word) {
            awaiting_value = option(command, |arg| arg.get_short() == Some(short));
        } else if let Some(subcommand) = subcommand(command, word, positionals_seen) {
            command = subcommand;
            is_root = false;
            positionals_seen = 0;
        } else {
            positionals_seen += 1;
        }
    }

    if passthrough {
        return vec![];
    }

    let mut candidates = vec![];
    if let Some(arg) = awaiting_value {
        candidates.extend(values_of(arg));
    } else if current.starts_with('-') {
        for arg in command.get_arguments() {
            if let Some(long) = arg.get_long().filter(|_| !arg.is_hide_set()) {
                candidates.push(Candidate::new(format!("--{long}"), help_of(arg)));
            }
        }
        candidates.push(Candidate::new("--help", "Print help"));
        if is_root {
            candidates.push(Candidate::new("--version", "Print version"));
        }
    } else {
        if positionals_seen == 0 {
            let mut has_subcommands = false;
            for subcommand in command.get_subcommands() {
                has_subcommands = true;
                let about = subcommand.get_about().map(|about| about.to_string());
                candidates.push(Candidate::new(
                    subcommand.get_name(),
                    about.unwrap_or_default(),
                ));
            }
            if has_subcommands {
                candidates.push(Candidate::new("help", "Print help for a command"));
            }
        }
        if let Some(arg) = command.get_positionals().nth(positionals_seen) {
            candidates.extend(values_of(arg));
        }
    }

    candidates.retain(|candidate| candidate.value.starts_with(current.as_str()));
    candidates
}

/// The option of `command` matching `is_it`, if it takes a value.
fn option(command: &Command, is_it: impl Fn(&Arg) -> bool) -> Option<&Arg> {
    command
        .get_arguments()
        .find(|arg| is_it(arg))
        .filter(|arg| arg.get_action().takes_values())
}

/// `-n` is a short flag; `-`, `--` and `-nv` are not treated as one.
fn short_flag(word: &str) -> Option<char> {
    let mut letters = word.strip_prefix('-')?.chars();
    match (letters.next(), letters.next()) {
        (Some(letter), None) if letter != '-' => Some(letter),
        _ => None,
    }
}

/// A subcommand can only be named before any positional has been given.
fn subcommand<'a>(command: &'a Command, name: &str, positionals_seen: usize) -> Option<&'a Command> {
    if positionals_seen > 0 {
        return None;
    }
    command
        .get_subcommands()
        .find(|subcommand| subcommand.get_name() == name)
}

/// The values an argument is limited to, when it has choices.
fn values_of(arg: &Arg) -> Vec<Candidate> {
    arg.get_possible_values()
        .iter()
        .filter(|value| !value.is_hide_set())
        .map(|value| Candidate::new(value.get_name(), ""))
        .collect()
}

fn help_of(arg: &Arg) -> String {
    arg.get_help().map(|help| help.to_string()).unwrap_or_default()
}
