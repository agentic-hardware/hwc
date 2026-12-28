//! S-expression parser for KiCad `.kicad_pcb`, `.kicad_sch`, and `.net` files.

use std::iter::Peekable;
use std::str::CharIndices;

/// Deeper nesting than any KiCad file; stops hostile input from exhausting the stack.
const MAX_DEPTH: usize = 256;

#[derive(Debug, Clone, PartialEq)]
pub enum Sexp {
    Atom(String),
    List(Vec<Sexp>),
}

impl Sexp {
    pub fn as_atom(&self) -> Option<&str> {
        match self {
            Self::Atom(s) => Some(s.as_str()),
            Self::List(_) => None,
        }
    }

    pub fn as_list(&self) -> Option<&[Sexp]> {
        match self {
            Self::List(items) => Some(items.as_slice()),
            Self::Atom(_) => None,
        }
    }

    pub fn head(&self) -> Option<&str> {
        self.as_list()?.first()?.as_atom()
    }

    /// Child lists whose first atom is `name`.
    pub fn children<'a>(&'a self, name: &'a str) -> impl Iterator<Item = &'a Sexp> {
        self.as_list()
            .unwrap_or(&[])
            .iter()
            .skip(1)
            .filter(move |c| c.head() == Some(name))
    }

    pub fn child(&self, name: &str) -> Option<&Sexp> {
        self.as_list()?
            .iter()
            .skip(1)
            .find(|c| c.head() == Some(name))
    }

    /// Atom at position `idx` of this list; the head is position 0.
    pub fn atom(&self, idx: usize) -> Option<&str> {
        self.as_list()?.get(idx)?.as_atom()
    }

    /// Finite number at position `idx` of this list.
    pub fn num(&self, idx: usize) -> Option<f64> {
        self.atom(idx)?.parse().ok().filter(|v: &f64| v.is_finite())
    }

    /// First value of the child list `name`, such as `(width 0.2)`.
    pub fn child_atom(&self, name: &str) -> Option<&str> {
        self.child(name)?.atom(1)
    }

    pub fn child_num(&self, name: &str) -> Option<f64> {
        self.child(name)?.num(1)
    }

    /// Coordinates of the child list `name`, such as `(start 1 2)`.
    pub fn child_xy(&self, name: &str) -> Option<(f64, f64)> {
        let c = self.child(name)?;
        Some((c.num(1)?, c.num(2)?))
    }

    /// Whether this list holds the bare atom `word`.
    pub fn has_word(&self, word: &str) -> bool {
        self.as_list()
            .is_some_and(|l| l.iter().skip(1).any(|c| c.as_atom() == Some(word)))
    }

    /// Value of the footprint or symbol property `key`.
    pub fn property(&self, key: &str) -> Option<&str> {
        self.children("property")
            .find(|p| p.atom(1) == Some(key))
            .and_then(|p| p.atom(2))
    }
}

/// Parse exactly one S-expression. Text after it is an error.
pub fn parse_sexp(input: &str) -> Result<Sexp, String> {
    let mut chars = input
        .strip_prefix('\u{feff}')
        .unwrap_or(input)
        .char_indices()
        .peekable();
    let node = parse_one(&mut chars, 0)?;
    skip_ws(&mut chars);
    match chars.peek() {
        Some((at, _)) => Err(format!(
            "unexpected text after the S-expression at byte {at}"
        )),
        None => Ok(node),
    }
}

fn skip_ws(chars: &mut Peekable<CharIndices<'_>>) {
    while chars.next_if(|(_, c)| c.is_whitespace()).is_some() {}
}

fn parse_one(chars: &mut Peekable<CharIndices<'_>>, depth: usize) -> Result<Sexp, String> {
    if depth > MAX_DEPTH {
        return Err(format!("S-expression nests deeper than {MAX_DEPTH} levels"));
    }
    skip_ws(chars);
    match chars.peek().copied() {
        None => Err("unexpected end of S-expression".to_string()),
        Some((at, ')')) => Err(format!("unmatched ')' at byte {at}")),
        Some((at, '(')) => {
            chars.next();
            let mut items = Vec::new();
            loop {
                skip_ws(chars);
                match chars.peek() {
                    Some((_, ')')) => {
                        chars.next();
                        return Ok(Sexp::List(items));
                    }
                    Some(_) => items.push(parse_one(chars, depth + 1)?),
                    None => return Err(format!("unclosed '(' opened at byte {at}")),
                }
            }
        }
        Some((at, '"')) => {
            chars.next();
            parse_string(chars).ok_or_else(|| format!("unclosed string opened at byte {at}"))
        }
        Some(_) => {
            let mut s = String::new();
            while let Some((_, c)) =
                chars.next_if(|(_, c)| !(c.is_whitespace() || matches!(c, '(' | ')')))
            {
                s.push(c);
            }
            Ok(Sexp::Atom(s))
        }
    }
}

fn parse_string(chars: &mut Peekable<CharIndices<'_>>) -> Option<Sexp> {
    let mut s = String::new();
    while let Some((_, c)) = chars.next() {
        match c {
            '"' => return Some(Sexp::Atom(s)),
            '\\' => match chars.next()?.1 {
                'n' => s.push('\n'),
                't' => s.push('\t'),
                'r' => s.push('\r'),
                other => s.push(other),
            },
            other => s.push(other),
        }
    }
    None
}

/// Quote and escape a string for a KiCad file.
pub fn quote(v: &str) -> String {
    let mut out = String::with_capacity(v.len() + 2);
    out.push('"');
    for c in v.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            other => out.push(other),
        }
    }
    out.push('"');
    out
}
