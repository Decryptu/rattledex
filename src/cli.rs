// The command line: a few flags, and Pokemon named by every other argument.

#[derive(Clone, Copy, PartialEq)]
pub enum Flag {
    Name,
    Help,
    Random,
    Shiny,
    HideName,
    Unknown,
}

#[derive(Default)]
pub struct Args {
    pub help: bool,
    pub random: bool,
    pub shiny: bool,
    pub hide_name: bool,
    pub name_count: usize,
    pub unknown: bool,
}

pub fn flag(arg: &[u8]) -> Flag {
    match arg {
        b"-h" | b"--help" => Flag::Help,
        b"-r" | b"--random" | b"random" => Flag::Random,
        b"-s" | b"--shiny" => Flag::Shiny,
        b"--hide-name" => Flag::HideName,
        // No name starts with a dash, so this is a mistyped option.
        _ => {
            if !arg.is_empty() && arg[0] == b'-' {
                Flag::Unknown
            } else {
                Flag::Name
            }
        }
    }
}

/// Every argument that is not a flag names a Pokemon; no name starts with a dash.
pub fn is_name(arg: &[u8]) -> bool {
    flag(arg) == Flag::Name
}

impl Args {
    pub fn add(&mut self, arg: &[u8]) {
        match flag(arg) {
            Flag::Name => self.name_count += 1,
            Flag::Help => self.help = true,
            Flag::Random => self.random = true,
            Flag::Shiny => self.shiny = true,
            Flag::HideName => self.hide_name = true,
            Flag::Unknown => self.unknown = true,
        }
    }
}

pub const USAGE: &[u8] = b"rattledex - Display Pokemon sprites in your terminal

Usage: rattledex [options] [pokemon...]

Options:
  -r, --random, random    Display a random pokemon (1/128 chance for shiny)
  -s, --shiny             Show shiny variant
  --hide-name             Don't print the Pokemon's name
  -h, --help              Show this help

Examples:
  rattledex pikachu
  rattledex pikachu --shiny --hide-name
  rattledex bulbasaur charmander squirtle
  rattledex random
  rattledex --random
  rattledex 1 25 150
";
