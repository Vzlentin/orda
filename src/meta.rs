//! The `meta` of a workflow script, `export const meta = { … }`. workflows gives no JSON of it, so Orda finds the script
//! and parses the literal: objects, arrays, strings, numbers, booleans and `null`, with comments and trailing commas.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use serde_json::{Map, Number, Value};

use crate::env::Env;
use crate::model::chain::Meta;

/// The start of the declaration of `meta` in a script.
const DECLARATION: &str = "export const meta";

/// The meta of `workflow`, from its script in the folder `folder`, `<folder>/.workflows/scripts/<workflow>.js`, else
/// in the package of `workflows`, `<package>/workflows/scripts/<workflow>.js`, as a run in the folder reads them.
pub fn read(env: &Env, folder: &Path, workflow: &str) -> Result<Meta, String> {
    let name = format!("{workflow}.js");
    let dirs = [
        Some(folder.join(".workflows")),
        package(env).map(|package| package.join("workflows")),
    ];

    for path in dirs
        .into_iter()
        .flatten()
        .map(|dir| dir.join("scripts").join(&name))
    {
        match fs::read_to_string(&path) {
            Ok(script) => {
                return parse(&script).map_err(|error| format!("{}: {error}", path.display()));
            }
            Err(error) if error.kind() == io::ErrorKind::NotFound => {}
            Err(error) => return Err(format!("{}: {error}", path.display())),
        }
    }

    Err(format!("{workflow}: no script {name}"))
}

/// The folder of the package of `workflows`: the parent of the parent of the real path of the last word of its command
/// line, such as `<package>/dist/cli.js` or `<package>/src/cli.ts`. A word with no `/` is found on the `PATH` of `env`,
/// such as the link `bin/workflows` to `<package>/dist/cli.js`.
pub fn package(env: &Env) -> Option<PathBuf> {
    let last = env.workflows.args.last().unwrap_or(&env.workflows.name);
    let path = if last.contains('/') {
        PathBuf::from(last)
    } else {
        std::env::split_paths(env.path.as_ref()?)
            .map(|dir| dir.join(last))
            .find(|path| path.is_file())?
    };
    let real = fs::canonicalize(path).ok()?;

    Some(real.parent()?.parent()?.to_path_buf())
}

/// The meta of the text of a script. A script without `meta` takes no arguments.
pub fn parse(script: &str) -> Result<Meta, String> {
    let Some(start) = script.find(DECLARATION) else {
        return Ok(Meta::default());
    };
    let rest = &script[start + DECLARATION.len()..];
    let Some(value) = rest.trim_start().strip_prefix('=') else {
        return Err("meta: no `=` after `export const meta`".to_owned());
    };
    let mut parser = Parser {
        chars: script.chars().collect(),
        at: script[..script.len() - value.len()].chars().count(),
    };
    let value = parser.value()?;

    serde_json::from_value(value).map_err(|error| format!("meta: {error}"))
}

/// A parser of a JavaScript literal in the text `chars`, from the character `at`.
struct Parser {
    chars: Vec<char>,
    at: usize,
}

impl Parser {
    fn peek(&self) -> Option<char> {
        self.chars.get(self.at).copied()
    }

    fn fail<T>(&self, problem: &str) -> Result<T, String> {
        let line = self.chars[..self.at.min(self.chars.len())]
            .iter()
            .filter(|char| **char == '\n')
            .count();

        Err(format!("meta: {problem} on line {}", line + 1))
    }

    /// Skips the white space and the comments.
    fn skip(&mut self) {
        loop {
            match (self.peek(), self.chars.get(self.at + 1)) {
                (Some(char), _) if char.is_whitespace() => self.at += 1,
                (Some('/'), Some('/')) => {
                    while self.peek().is_some_and(|char| char != '\n') {
                        self.at += 1;
                    }
                }
                (Some('/'), Some('*')) => {
                    self.at += 2;
                    while self.peek().is_some()
                        && !(self.peek() == Some('*') && self.chars.get(self.at + 1) == Some(&'/'))
                    {
                        self.at += 1;
                    }
                    self.at += 2;
                }
                _ => return,
            }
        }
    }

    /// Skips `char` after the white space, or fails.
    fn expect(&mut self, char: char) -> Result<(), String> {
        self.skip();

        if self.peek() == Some(char) {
            self.at += 1;
            Ok(())
        } else {
            self.fail(&format!("no `{char}`"))
        }
    }

    fn value(&mut self) -> Result<Value, String> {
        self.skip();

        match self.peek() {
            Some('{') => self.object(),
            Some('[') => self.array(),
            Some(quote @ ('"' | '\'' | '`')) => self.string(quote).map(Value::String),
            Some(char) if char == '-' || char.is_ascii_digit() => self.number(),
            Some(char) if is_word(char) => match self.word().as_str() {
                "true" => Ok(Value::Bool(true)),
                "false" => Ok(Value::Bool(false)),
                "null" => Ok(Value::Null),
                word => self.fail(&format!("`{word}` is not a literal")),
            },
            _ => self.fail("no value"),
        }
    }

    fn object(&mut self) -> Result<Value, String> {
        self.at += 1;
        let mut map = Map::new();

        loop {
            self.skip();
            let key = match self.peek() {
                Some('}') => break,
                Some(quote @ ('"' | '\'')) => self.string(quote)?,
                Some(char) if is_word(char) => self.word(),
                _ => return self.fail("no key"),
            };
            self.expect(':')?;
            map.insert(key, self.value()?);
            self.skip();

            match self.peek() {
                Some(',') => self.at += 1,
                Some('}') => break,
                _ => return self.fail("no `,` or `}`"),
            }
        }
        self.at += 1;

        Ok(Value::Object(map))
    }

    fn array(&mut self) -> Result<Value, String> {
        self.at += 1;
        let mut items = Vec::new();

        loop {
            self.skip();
            if self.peek() == Some(']') {
                break;
            }
            items.push(self.value()?);
            self.skip();

            match self.peek() {
                Some(',') => self.at += 1,
                Some(']') => break,
                _ => return self.fail("no `,` or `]`"),
            }
        }
        self.at += 1;

        Ok(Value::Array(items))
    }

    /// A string in `quote`, with its escapes. A template has no `${`.
    fn string(&mut self, quote: char) -> Result<String, String> {
        self.at += 1;
        let mut text = String::new();

        loop {
            let Some(char) = self.peek() else {
                return self.fail("no end of the string");
            };
            self.at += 1;

            match char {
                _ if char == quote => return Ok(text),
                '$' if quote == '`' && self.peek() == Some('{') => {
                    return self.fail("a template has `${`");
                }
                '\\' => {
                    let Some(escaped) = self.peek() else {
                        return self.fail("no end of the string");
                    };
                    self.at += 1;
                    match escaped {
                        'n' => text.push('\n'),
                        't' => text.push('\t'),
                        'r' => text.push('\r'),
                        'u' => {
                            let hex: String = self.chars.iter().skip(self.at).take(4).collect();
                            let Some(code) =
                                u32::from_str_radix(&hex, 16).ok().and_then(char::from_u32)
                            else {
                                return self.fail("a bad `\\u` escape");
                            };
                            self.at += 4;
                            text.push(code);
                        }
                        '\n' => {}
                        other => text.push(other),
                    }
                }
                _ => text.push(char),
            }
        }
    }

    fn number(&mut self) -> Result<Value, String> {
        let start = self.at;

        while self.peek().is_some_and(|char| {
            char.is_ascii_digit() || matches!(char, '-' | '+' | '.' | 'e' | 'E' | '_')
        }) {
            self.at += 1;
        }
        let text: String = self.chars[start..self.at]
            .iter()
            .filter(|char| **char != '_')
            .collect();
        let number = match text.parse::<i64>() {
            Ok(integer) => Some(Number::from(integer)),
            Err(_) => text.parse::<f64>().ok().and_then(Number::from_f64),
        };

        match number {
            Some(number) => Ok(Value::Number(number)),
            None => self.fail(&format!("`{text}` is not a number")),
        }
    }

    fn word(&mut self) -> String {
        let start = self.at;

        while self.peek().is_some_and(is_word) {
            self.at += 1;
        }

        self.chars[start..self.at].iter().collect()
    }
}

/// Whether `char` can be in a name of JavaScript.
fn is_word(char: char) -> bool {
    char.is_alphanumeric() || char == '_' || char == '$'
}
