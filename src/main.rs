// qw — quick workflow: a strict, beginner-friendly language that translates to Rust.
//
//   qw run   file.qw    translate -> compile -> run
//   qw show  file.qw    print the generated Rust
//   qw check file.qw    type-check only (fast, no compile)
//   qw build file.qw    translate + compile, keep the .exe
//
// Strict: unknown names, type clashes and bad syntax are refused, never guessed.
// Friendly: rustc-style diagnostics — error code, line, snippet, carets, hint.
// Synonym spellings (say/echo/print/show, yes/no/true/false, is/==) emit identical Rust.

use std::collections::HashMap;
use std::io::IsTerminal;
use std::path::PathBuf;
use std::process::Command;

mod play;
mod prelude;
use prelude::prelude_for;

const VERSION: &str = "qw 0.8.6 — quick workflow: .qw -> rust";

// ---------------- diagnostics ----------------

#[derive(Debug)]
struct Diag {
    line: usize,
    code: &'static str,
    msg: String,
    hint: Option<String>,
}

impl Diag {
    fn new(line: usize, code: &'static str, msg: impl Into<String>) -> Diag {
        Diag { line, code, msg: msg.into(), hint: None }
    }
    fn hint(mut self, h: impl Into<String>) -> Diag {
        self.hint = Some(h.into());
        self
    }
    fn render(&self, filename: &str, src: &str) -> String {
        // colors only for human eyes: a real terminal, and NO_COLOR not set.
        // redirected output (test files, CI logs) stays plain so byte-for-byte
        // frozen tests are stable everywhere.
        let color = std::env::var("NO_COLOR").is_err() && std::io::stderr().is_terminal();
        let (red, bold, dim, off) = if color {
            ("\x1b[31m", "\x1b[1m", "\x1b[2m", "\x1b[0m")
        } else {
            ("", "", "", "")
        };
        let line_text = src.lines().nth(self.line.saturating_sub(1)).unwrap_or("");
        let trimmed = line_text.trim();
        let width = trimmed.chars().count().max(1);
        let num = self.line.to_string();
        let pad = " ".repeat(num.len());
        let mut out = String::new();
        out.push_str(&format!(
            "{red}{bold}error[{c}]{off}: {bold}{m}{off}\n",
            c = self.code,
            m = self.msg,
        ));
        out.push_str(&format!("  {dim}-->{off} {f}:{n}\n", f = filename, n = num));
        out.push_str(&format!("  {dim}{pad}|{off}\n"));
        out.push_str(&format!("{dim} {nn} |{off} {t}\n", nn = num, t = trimmed));
        out.push_str(&format!("  {dim}{pad}|{off} {red}{}{off}\n", "^".repeat(width)));
        if let Some(h) = &self.hint {
            out.push_str(&format!("  {dim}{pad}= {bold}hint:{off} {h}\n"));
        }
        out
    }
}

// ---------------- types ----------------

#[derive(Clone, PartialEq, Debug)]
enum V {
    Int,
    Flt,
    Str,
    Bool,
    List(Box<V>),
    Map(Box<V>), // text keys -> one kind of value
    None, // a call to a function that returns nothing
}

impl V {
    fn name(&self) -> String {
        match self {
            V::Int => "number".into(),
            V::Flt => "float".into(),
            V::Str => "text".into(),
            V::Bool => "flag".into(),
            V::List(t) => format!("list of {}", t.name()),
            V::Map(t) => format!("map of text to {}", t.name()),
            V::None => "nothing".into(),
        }
    }
    fn rust(&self) -> String {
        match self {
            V::Int => "i64".into(),
            V::Flt => "f64".into(),
            V::Str => "String".into(),
            V::Bool => "bool".into(),
            V::List(t) => format!("Vec<{}>", t.rust()),
            V::Map(t) => format!("std::collections::BTreeMap<String, {}>", t.rust()),
            V::None => "()".into(),
        }
    }
    fn numeric(&self) -> bool {
        matches!(self, V::Int | V::Flt)
    }
    fn flat(&self) -> bool {
        !matches!(self, V::List(_) | V::Map(_))
    }
    fn word(w: &str) -> Option<V> {
        // used for def parameter and return types;
        // "plural" words give lists, "...map" words give maps
        let inner = match w {
            "number" | "num" | "int" => return Some(V::Int),
            "float" => return Some(V::Flt),
            "text" | "string" => return Some(V::Str),
            "flag" | "bool" => return Some(V::Bool),
            "numbers" => V::Int,
            "floats" => V::Flt,
            "texts" => V::Str,
            "flags" => V::Bool,
            "nummap" | "numbermap" => return Some(V::Map(Box::new(V::Int))),
            "floatmap" => return Some(V::Map(Box::new(V::Flt))),
            "textmap" => return Some(V::Map(Box::new(V::Str))),
            "flagmap" => return Some(V::Map(Box::new(V::Bool))),
            _ => return None,
        };
        Some(V::List(Box::new(inner)))
    }
}

#[derive(Clone)]
struct Fun {
    params: Vec<(String, V)>,
    ret: Option<V>,
}

struct Env {
    vars: HashMap<String, V>,
    funs: HashMap<String, Fun>,
}

// ---------------- character helpers ----------------

fn is_w(c: char) -> bool {
    c.is_ascii_alphanumeric() || c == '_'
}

fn is_q(c: char) -> bool {
    c == '"' || c == '\''
}

/// Is the char at index i inside a quoted string of this (single) line?
fn in_str_at(chars: &[char], i: usize) -> bool {
    let mut q: Option<char> = None;
    let mut j = 0;
    while j < i && j < chars.len() {
        let c = chars[j];
        match q {
            None => {
                if is_q(c) {
                    q = Some(c);
                }
            }
            Some(o) => {
                if c == '\\' {
                    j += 1;
                } else if c == o {
                    q = None;
                }
            }
        }
        j += 1;
    }
    q.is_some()
}

/// Find a whole-word keyword outside strings (case-insensitive).
fn find_word(s: &str, kw: &str) -> Option<usize> {
    let chars: Vec<char> = s.chars().collect();
    let low: Vec<char> = chars.iter().map(|c| c.to_ascii_lowercase()).collect();
    let k: Vec<char> = kw.chars().collect();
    let mut i = 0;
    while i + k.len() <= low.len() {
        let prev_ok = i == 0 || !is_w(chars[i - 1]);
        let next_ok = low.get(i + k.len()).is_none_or(|c| !is_w(*c));
        if !in_str_at(&chars, i) && prev_ok && next_ok && low[i..i + k.len()] == k[..] {
            return Some(i);
        }
        i += 1;
    }
    None
}

/// Split off `kw` if the line *starts* with it (as a whole word).
fn cut_word(s: &str, kw: &str) -> Option<String> {
    let i = find_word(s, kw)?;
    if i != 0 {
        return None;
    }
    Some(s.chars().skip(kw.chars().count()).collect::<String>().trim_start().to_string())
}

/// Split on a separator that is outside strings.
fn split_out(s: &str, sep: &str) -> Vec<String> {
    let chars: Vec<char> = s.chars().collect();
    let sl = sep.chars().count();
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut i = 0;
    while i < chars.len() {
        let hit = !in_str_at(&chars, i)
            && i + sl <= chars.len()
            && chars[i..i + sl].iter().collect::<String>() == sep;
        if hit {
            out.push(std::mem::take(&mut cur));
            i += sl;
        } else {
            cur.push(chars[i]);
            i += 1;
        }
    }
    out.push(cur);
    out
}

/// qw comments: # and -- (NOT //, which is whole-number division).
fn strip_comment(line: &str) -> String {
    let chars: Vec<char> = line.chars().collect();
    let mut out = String::new();
    let mut i = 0;
    while i < chars.len() {
        if in_str_at(&chars, i) {
            out.push(chars[i]);
            i += 1;
            continue;
        }
        let two: String = chars[i..].iter().take(2).collect();
        if chars[i] == '#' || two == "--" {
            break;
        }
        out.push(chars[i]);
        i += 1;
    }
    out
}

// ---------------- line lexing (indentation blocks, ;; statement splits) ----------------

#[derive(Clone)]
struct L {
    depth: usize,
    text: String,
    num: usize,
}

fn lex(source: &str) -> Result<Vec<L>, Diag> {
    let mut raw: Vec<(usize, String, usize)> = Vec::new();
    for (idx, line) in source.lines().enumerate() {
        let num = idx + 1;
        let expanded = line.replace('\t', "    ");
        let code = strip_comment(&expanded).trim_end().to_string();
        if code.trim().is_empty() {
            continue;
        }
        let col = code.chars().take_while(|c| *c == ' ').count();
        for part in split_out(&code.chars().skip(col).collect::<String>(), ";;") {
            let t = part.trim().to_string();
            if !t.is_empty() {
                raw.push((col, t, num));
            }
        }
    }
    // block width = the smallest positive indent actually used
    let unit = raw.iter().map(|r| r.0).filter(|c| *c > 0).min().unwrap_or(1);
    let mut out = Vec::new();
    for (col, t, num) in raw {
        if col % unit != 0 {
            return Err(Diag::new(
                num,
                "E007",
                format!("indent is not a multiple of {} — blocks must line up", unit),
            )
            .hint(format!("every deeper line needs whole steps of {} spaces", unit)));
        }
        out.push(L { depth: col / unit, text: t, num });
    }
    Ok(out)
}

// ---------------- expression translator ----------------

type R = (String, V); // generated code + type

struct Ex<'a> {
    s: Vec<char>,
    low: Vec<char>,
    i: usize,
    interp: bool, // inside a {..} text hole: only names, numbers, calls
    ln: usize,
    env: &'a Env,
}

fn cast(code: &str, from: &V, to: &V) -> String {
    match (from, to) {
        (V::Int, V::Flt) => format!("({} as f64)", code),
        _ => code.to_string(),
    }
}

// text/list/map values are cloned at hand-off points (calls, assignments)
// so the source variable keeps its own copy — Rust would otherwise "move" it
fn keep(code: &str, t: &V) -> String {
    match t {
        V::Str | V::List(_) | V::Map(_) => format!("({}).clone()", code),
        _ => code.to_string(),
    }
}

impl<'a> Ex<'a> {
    fn new(line: &str, ln: usize, interp: bool, env: &'a Env) -> Ex<'a> {
        let s: Vec<char> = line.chars().collect();
        let low: Vec<char> = s.iter().map(|c| c.to_ascii_lowercase()).collect();
        Ex { s, low, i: 0, interp, ln, env }
    }

    fn err(&self, code: &'static str, msg: impl Into<String>) -> Diag {
        Diag::new(self.ln, code, msg)
    }
    fn errh(&self, code: &'static str, msg: impl Into<String>, hint: impl Into<String>) -> Diag {
        Diag::new(self.ln, code, msg).hint(hint)
    }

    fn ch(&self) -> Option<char> {
        self.s.get(self.i).copied()
    }
    fn at(&self, p: usize) -> Option<char> {
        self.s.get(p).copied()
    }
    fn ws(&mut self) {
        while self.ch() == Some(' ') {
            self.i += 1;
        }
    }
    fn starts(&self, t: &str) -> bool {
        let k: Vec<char> = t.chars().collect();
        if self.i + k.len() > self.low.len() {
            return false;
        }
        self.low[self.i..self.i + k.len()] == k[..]
    }
    fn eat(&mut self, c: char) -> bool {
        self.ws();
        if self.ch() == Some(c) {
            self.i += 1;
            true
        } else {
            false
        }
    }
    /// Eat a keyword at the cursor if it has word boundaries on both sides.
    fn kw(&mut self, k: &str) -> bool {
        self.ws();
        if !self.starts(k) {
            return false;
        }
        let after = self.at(self.i + k.chars().count());
        let prev_ok = self.i == 0 || !is_w(self.s[self.i - 1]);
        if prev_ok && after.is_none_or(|c| !is_w(c)) {
            self.i += k.chars().count();
            true
        } else {
            false
        }
    }
    fn ident(&mut self) -> String {
        self.ws();
        let mut w = String::new();
        while let Some(c) = self.ch() {
            if is_w(c) {
                w.push(c);
                self.i += 1;
            } else {
                break;
            }
        }
        w
    }
    fn rest(&self) -> String {
        self.s[self.i..].iter().collect::<String>().trim().to_string()
    }

    fn all(&mut self) -> Result<R, Diag> {
        let r = self.or()?;
        let left = self.rest();
        if !left.is_empty() {
            let first: String = left.chars().take(12).collect();
            return Err(self.errh(
                "E003",
                format!("unexpected '{}' after the expression", first),
                "check for a missing operator or an extra word",
            ));
        }
        Ok(r)
    }

    fn or(&mut self) -> Result<R, Diag> {
        let mut e = self.and()?;
        loop {
            self.ws();
            if self.kw("or") {
            } else if self.starts("||") {
                self.i += 2;
            } else if self.starts("|") {
                self.i += 1;
            } else {
                break;
            }
            let (b, _) = self.and()?;
            e = (format!("({} || {})", e.0, b), V::Bool);
        }
        Ok(e)
    }
    fn and(&mut self) -> Result<R, Diag> {
        let mut e = self.cmp()?;
        loop {
            self.ws();
            if self.kw("and") {
            } else if self.starts("&&") {
                self.i += 2;
            } else if self.starts("&") {
                self.i += 1;
            } else {
                break;
            }
            let (b, _) = self.cmp()?;
            e = (format!("({} && {})", e.0, b), V::Bool);
        }
        Ok(e)
    }
    fn cmp(&mut self) -> Result<R, Diag> {
        let (a, va) = self.sum()?;
        self.ws();
        let (op, adv): (&str, usize) =
            if self.starts("is not") && self.at(self.i + 6).is_none_or(|c| !is_w(c)) {
                ("!=", 6)
            } else if self.starts("is") && self.at(self.i + 2).is_none_or(|c| !is_w(c)) {
                ("==", 2)
            } else if self.starts("==") {
                ("==", 2)
            } else if self.starts("!=") {
                ("!=", 2)
            } else if self.starts("<=") {
                ("<=", 2)
            } else if self.starts(">=") {
                (">=", 2)
            } else if self.ch() == Some('<') {
                ("<", 1)
            } else if self.ch() == Some('>') {
                (">", 1)
            } else {
                return Ok((a, va));
            };
        self.i += adv;
        let (b, vb) = self.sum()?;
        if op == "==" || op == "!=" {
            let (ca, cb, kind) = match (&va, &vb) {
                (x, y) if x == y => (a, b, x.clone()),
                (x, y) if x.numeric() && y.numeric() => {
                    let t = if *x == V::Flt || *y == V::Flt { V::Flt } else { V::Int };
                    (cast(&a, x, &t), cast(&b, y, &t), t)
                }
                _ => {
                    return Err(self.errh(
                        "E005",
                        format!(
                            "'is'/'is not' compares two things of the same kind, but this is {} vs {}",
                            va.name(),
                            vb.name()
                        ),
                        "convert one side first, e.g. with number(x) or text(x)",
                    ))
                }
            };
            let code = if kind == V::Str {
                // both sides are owned String values (variables via qw_at,
                // literals via format!), so plain == / != compiles
                format!("({} {} {})", ca, op, cb)
            } else {
                format!("({} {} {})", ca, op, cb)
            };
            return Ok((code, V::Bool));
        }
        if !va.numeric() || !vb.numeric() {
            return Err(self.errh(
                "E005",
                format!(
                    "'{}' works on numbers, not on {}",
                    op,
                    if va.numeric() { vb.name() } else { va.name() }
                ),
                "to compare text use 'is' / 'is not'",
            ));
        }
        let t = if va == V::Flt || vb == V::Flt { V::Flt } else { V::Int };
        let ca = cast(&a, &va, &t);
        let cb = cast(&b, &vb, &t);
        Ok((format!("({} {} {})", ca, op, cb), V::Bool))
    }

    fn sum(&mut self) -> Result<R, Diag> {
        let mut e = self.prod()?;
        loop {
            self.ws();
            let (plus, minus) = (self.starts("+"), self.starts("-"));
            if !plus && !minus {
                break;
            }
            self.i += 1;
            let (b, vb) = self.prod()?;
            let (a, va) = e;
            if va == V::Str || vb == V::Str {
                if minus {
                    return Err(self.errh(
                        "E005",
                        "cannot subtract from text",
                        "text goes together with '+', not apart with '-'",
                    ));
                }
                let ca = if va == V::Str { a } else { format!("({}).to_string()", a) };
                let cb = if vb == V::Str { b } else { format!("({}).to_string()", b) };
                // format! with two holes instead of '+': string + never hits
                // rustc Add overloading (and its inference traps with generics)
                e = (format!("format!(\"{{}}{{}}\", {}, {})", ca, cb), V::Str);
            } else if va.numeric() && vb.numeric() {
                let t = if va == V::Flt || vb == V::Flt { V::Flt } else { V::Int };
                let ca = cast(&a, &va, &t);
                let cb = cast(&b, &vb, &t);
                e = (format!("({} {} {})", ca, if plus { "+" } else { "-" }, cb), t);
            } else {
                return Err(self.errh(
                    "E005",
                    format!("'+' needs two numbers or two texts, got {} and {}", va.name(), vb.name()),
                    "put a number into text with {curly} interpolation instead",
                ));
            }
        }
        Ok(e)
    }

    fn prod(&mut self) -> Result<R, Diag> {
        let mut e = self.unary()?;
        loop {
            self.ws();
            let (op, adv): (&str, usize) = if self.starts("**") {
                ("**", 2)
            } else if self.starts("*") {
                ("*", 1)
            } else if self.starts("//") {
                ("//", 2)
            } else if self.starts("/") {
                ("/", 1)
            } else if self.starts("%") {
                ("%", 1)
            } else if self.kw("times") {
                ("*", 0)
            } else {
                break;
            };
            self.i += adv;
            let (b, vb) = self.unary()?;
            let (a, va) = e;
            if !va.numeric() || !vb.numeric() {
                return Err(self.errh(
                    "E005",
                    format!("'{}' needs numbers, got {} and {}", op, va.name(), vb.name()),
                    "text can only be glued together with '+'",
                ));
            }
            match op {
                "**" => {
                    let ca = cast(&a, &va, &V::Flt);
                    let cb = cast(&b, &vb, &V::Flt);
                    if va == V::Flt || vb == V::Flt {
                        e = (format!("({}.powf({}))", ca, cb), V::Flt);
                    } else {
                        e = (format!("(({}).powf({}) as i64)", ca, cb), V::Int);
                    }
                }
                "//" => {
                    if va != V::Int || vb != V::Int {
                        return Err(self.errh(
                            "E005",
                            "'//' divides whole numbers by whole numbers",
                            "use '/' to divide and keep the decimals",
                        ));
                    }
                    e = (format!("({}.div_euclid({}))", a, b), V::Int);
                }
                "*" => {
                    if va == V::Int && vb == V::Int {
                        e = (format!("({} * {})", a, b), V::Int);
                    } else {
                        let ca = cast(&a, &va, &V::Flt);
                        let cb = cast(&b, &vb, &V::Flt);
                        e = (format!("({} * {})", ca, cb), V::Flt);
                    }
                }
                "/" => {
                    let ca = cast(&a, &va, &V::Flt);
                    let cb = cast(&b, &vb, &V::Flt);
                    e = (format!("({} / {})", ca, cb), V::Flt);
                }
                "%" => {
                    if va != V::Int || vb != V::Int {
                        return Err(self.errh(
                            "E005",
                            "'%' (remainder) is for whole numbers",
                            "use '/' for division that keeps decimals",
                        ));
                    }
                    e = (format!("({} % {})", a, b), V::Int);
                }
                _ => unreachable!(),
            }
        }
        Ok(e)
    }

    fn unary(&mut self) -> Result<R, Diag> {
        self.ws();
        if self.eat('-') {
            let (c, v) = self.unary()?;
            if !v.numeric() {
                return Err(self.err("E005", format!("cannot put '-' in front of {}", v.name())));
            }
            return Ok((format!("(-{})", c), v));
        }
        if self.kw("not") {
            let (c, v) = self.unary()?;
            if v != V::Bool {
                return Err(self.errh(
                    "E005",
                    format!("'not' flips flags, but this is {}", v.name()),
                    "flags come from questions like x > 3",
                ));
            }
            return Ok((format!("(!{})", c), V::Bool));
        }
        self.postfix()
    }

    fn postfix(&mut self) -> Result<R, Diag> {
        let mut e = self.prim()?;
        loop {
            self.ws();
            if self.ch() == Some('[') {
                self.i += 1;
                let (ix, it) = self.or()?;
                if !self.eat(']') {
                    return Err(self.err("E003", "expected ']' after the position number"));
                }
                match e.1.clone() {
                    V::List(inner) => {
                        if it != V::Int {
                            return Err(self.err("E005", "the position inside [ ] must be a whole number"));
                        }
                        e = (format!("(qw_at(&{}, {}))", e.0, ix), *inner);
                    }
                    V::Map(vt) => {
                        if it != V::Str {
                            return Err(self.errh(
                                "E005",
                                "a map needs a text key inside [ ]",
                                "example: ages[\"sam\"]",
                            ));
                        }
                        e = (format!("qw_map_at(&{}, &{})", e.0, ix), *vt);
                    }
                    V::Str => {
                        if it != V::Int {
                            return Err(self.err("E005", "the position inside [ ] must be a whole number"));
                        }
                        e = (format!("(qw_at(&qw_chars(&{}), {}))", e.0, ix), V::Str);
                    }
                    other => {
                        return Err(self.errh(
                            "E005",
                            format!("cannot use [ ] on {}", other.name()),
                            "[ ] picks from lists, maps and text",
                        ))
                    }
                }
            } else if self.ch() == Some('.') {
                let save = self.i;
                self.i += 1;
                let m = self.ident();
                let (code, v) = e;
                if v != V::Str {
                    // '.' followed by a word only means a text method on text;
                    // on numbers it is probably a decimal point — leave it alone
                    self.i = save;
                    e = (code, v);
                    break;
                }
                e = match m.to_ascii_lowercase().as_str() {
                    "upper" => (format!("({}.to_uppercase())", code), V::Str),
                    "lower" => (format!("({}.to_lowercase())", code), V::Str),
                    "trim" => (format!("({}.trim().to_string())", code), V::Str),
                    "len" | "length" | "count" => {
                        (format!("({}.chars().count() as i64)", code), V::Int)
                    }
                    "chars" => (format!("qw_chars(&{})", code), V::List(Box::new(V::Str))),
                    _ => {
                        return Err(self.errh(
                            "E006",
                            format!("'{}' is not something text can do", m),
                            "text knows: .upper .lower .trim .len .chars",
                        ))
                    }
                };
            } else {
                break;
            }
        }
        Ok(e)
    }

    fn args(&mut self) -> Result<Vec<R>, Diag> {
        self.i += 1; // consume '('
        let mut out = Vec::new();
        self.ws();
        if self.eat(')') {
            return Ok(out);
        }
        loop {
            out.push(self.or()?);
            if self.eat(',') {
                continue;
            }
            if self.eat(')') {
                break;
            }
            return Err(self.err("E003", "expected ',' or ')' inside the call"));
        }
        Ok(out)
    }

    fn prim(&mut self) -> Result<R, Diag> {
        self.ws();
        match self.ch() {
            None => Err(self.err("E003", "something is missing here")),
            Some('(') => {
                self.i += 1;
                let r = self.or()?;
                if !self.eat(')') {
                    return Err(self.err("E003", "expected ')' to close this '('"));
                }
                Ok((format!("({})", r.0), r.1))
            }
            Some(q) if is_q(q) => self.text_lit(q),
            Some('[') => {
                self.i += 1;
                self.ws();
                if self.ch() == Some(']') {
                    return Err(self.errh(
                        "E005",
                        "an empty list [ ] is refused — qw cannot tell what would go inside it",
                        "write the first item, e.g. [1, 2, 3]",
                    ));
                }
                let mut items: Vec<R> = Vec::new();
                loop {
                    let it = self.or()?;
                    if let Some(first) = items.first() {
                        if first.1 != it.1 {
                            return Err(self.errh(
                                "E005",
                                format!(
                                    "list items must all be {}, but item {} is {}",
                                    first.1.name(),
                                    items.len() + 1,
                                    it.1.name()
                                ),
                                "a qw list holds ONE kind of thing",
                            ));
                        }
                    }
                    items.push(it);
                    if self.eat(',') {
                        self.ws();
                        if self.ch() == Some(']') {
                            self.i += 1;
                            break;
                        }
                        continue;
                    }
                    if self.eat(']') {
                        break;
                    }
                    return Err(self.err("E003", "expected ',' or ']' in the list"));
                }
                let body = items.iter().map(|x| keep(&x.0, &x.1)).collect::<Vec<_>>().join(", ");
                Ok((format!("vec![{}]", body), V::List(Box::new(items[0].1.clone()))))
            }
            Some('{') => {
                // map literal: {"sam": 12, "kim": 9} — text keys, one kind of value
                self.i += 1;
                self.ws();
                if self.ch() == Some('}') {
                    return Err(self.errh(
                        "E005",
                        "an empty map { } is refused — qw cannot tell what would go inside it",
                        "write the first pair, e.g. {\"sam\": 12}",
                    ));
                }
                let mut pairs: Vec<(String, String, V)> = Vec::new(); // (key code, value code, value type)
                loop {
                    let k = self.or()?;
                    if k.1 != V::Str {
                        return Err(self.errh(
                            "E005",
                            format!("map keys must be text, but this key is {}", k.1.name()),
                            "example: {\"sam\": 12}",
                        ));
                    }
                    self.ws();
                    if !self.eat(':') {
                        return Err(self.errh(
                            "E003",
                            "expected ':' between the key and the value",
                            "example: {\"sam\": 12}",
                        ));
                    }
                    let v = self.or()?;
                    if let Some((_, _, vt)) = pairs.first() {
                        if *vt != v.1 {
                            return Err(self.errh(
                                "E005",
                                format!(
                                    "map values must all be {}, but '{}' gives {}",
                                    vt.name(),
                                    k.0,
                                    v.1.name()
                                ),
                                "a qw map holds ONE kind of value",
                            ));
                        }
                    }
                    pairs.push((k.0, v.0, v.1));
                    if self.eat(',') {
                        self.ws();
                        if self.ch() == Some('}') {
                            self.i += 1;
                            break;
                        }
                        continue;
                    }
                    if self.eat('}') {
                        break;
                    }
                    return Err(self.err("E003", "expected ',' or '}' in the map"));
                }
                let vt = pairs[0].2.clone();
                let body = pairs
                    .iter()
                    .map(|(k, v, vt)| format!("({}.to_string(), {})", k, keep(v, vt)))
                    .collect::<Vec<_>>()
                    .join(", ");
                Ok((
                    format!("vec![{}].into_iter().collect::<std::collections::BTreeMap<String, {}>>()", body, vt.rust()),
                    V::Map(Box::new(vt)),
                ))
            }
            Some(c) if c.is_ascii_digit() => {
                let mut num = String::new();
                let mut dot = false;
                while let Some(d) = self.ch() {
                    if d.is_ascii_digit() {
                        num.push(d);
                        self.i += 1;
                    } else if d == '.' && !dot && self.at(self.i + 1).is_some_and(|x| x.is_ascii_digit())
                    {
                        dot = true;
                        num.push('.');
                        self.i += 1;
                    } else if d == '_' {
                        self.i += 1;
                    } else {
                        break;
                    }
                }
                if dot {
                    Ok((format!("{}f64", num), V::Flt))
                } else {
                    Ok((format!("{}i64", num), V::Int))
                }
            }
            Some(c) if is_w(c) => {
                let word = self.ident();
                let low = word.to_ascii_lowercase();
                match low.as_str() {
                    "true" | "yes" => return Ok(("true".into(), V::Bool)),
                    "false" | "no" => return Ok(("false".into(), V::Bool)),
                    "and" | "or" | "not" | "is" => {
                        return Err(self.err("E003", format!("'{}' is not a value", word)))
                    }
                    _ => {}
                }
                self.ws();
                if self.ch() == Some('(') {
                    let a = self.args()?;
                    return self.call(&word, a);
                }
                if let Some(t) = self.env.vars.get(&word) {
                    return Ok((word.clone(), t.clone()));
                }
                if self.interp {
                    return Err(self.errh(
                        "E004",
                        format!("inside {{...}} use a name that was set — '{}' was never set", word),
                        format!("for plain text write \"{}\" outside the braces", word),
                    ));
                }
                Err(self.errh(
                    "E001",
                    format!("'{}' was never set", word),
                    format!("make it first with '{} = ...', or check the spelling", word),
                ))
            }
            Some(c) => Err(self.err("E003", format!("unexpected character '{}'", c))),
        }
    }

    fn call(&mut self, name: &str, a: Vec<R>) -> Result<R, Diag> {
        let n = a.len();
        let c0 = a.first().map(|x| x.0.clone());
        let t0 = a.first().map(|x| x.1.clone());
        // user-defined functions first
        if let Some(f) = self.env.funs.get(name).cloned() {
            if f.params.len() != n {
                return Err(self.errh(
                    "E002",
                    format!(
                        "{}() was defined with {} input(s), you gave {}",
                        name,
                        f.params.len(),
                        n
                    ),
                    "count the inputs on the 'def' line",
                ));
            }
            let mut cs = Vec::new();
            for ((pn, pt), (ac, at)) in f.params.iter().zip(a.iter()) {
                if pt.numeric() && at.numeric() && pt != at {
                    cs.push(cast(ac, at, pt));
                } else if pt == at {
                    cs.push(keep(ac, at));
                } else {
                    return Err(self.errh(
                        "E005",
                        format!(
                            "{}() wants {} for '{}', but got {}",
                            name,
                            pt.name(),
                            pn,
                            at.name()
                        ),
                        "convert with number(x), float(x) or text(x)",
                    ));
                }
            }
            let rt = f.ret.clone().unwrap_or(V::None);
            return Ok((format!("{}({})", name, cs.join(", ")), rt));
        }
        match (name, n) {
            ("len", 1) => {
                let (c, t) = (c0.unwrap(), t0.unwrap());
                match t {
                    V::Str => Ok((format!("({}.chars().count() as i64)", c), V::Int)),
                    V::List(_) => Ok((format!("({}.len() as i64)", c), V::Int)),
                    V::Map(_) => Ok((format!("({}.len() as i64)", c), V::Int)),
                    other => Err(self.errh(
                        "E005",
                        format!("len() counts text and lists, not {}", other.name()),
                        "",
                    )),
                }
            }
            ("upper", 1) | ("up", 1) => self.str_fn("upper", c0.unwrap(), t0.unwrap()),
            ("lower", 1) | ("down", 1) => self.str_fn("lower", c0.unwrap(), t0.unwrap()),
            ("trim", 1) => self.str_fn("trim", c0.unwrap(), t0.unwrap()),
            ("text", 1) | ("str", 1) => {
                let (c, t) = (c0.unwrap(), t0.unwrap());
                Ok(match t {
                    V::Str => (c, V::Str),
                    V::List(inner) if inner.flat() => (format!("qw_str_list(&{})", c), V::Str),
                    V::Map(vt) if vt.flat() => (format!("qw_str_map(&{})", c), V::Str),
                    V::List(_) | V::Map(_) => (format!("format!(\"{{:?}}\", {})", c), V::Str),
                    _ => (format!("({}).to_string()", c), V::Str),
                })
            }
            ("number", 1) | ("num", 1) => {
                let (c, t) = (c0.unwrap(), t0.unwrap());
                Ok(match t {
                    V::Int => (c, V::Int),
                    V::Flt => (format!("({} as i64)", c), V::Int),
                    V::Str => (format!("({}.parse::<i64>().unwrap_or(0))", c), V::Int),
                    V::Bool => (format!("if {} {{ 1i64 }} else {{ 0i64 }}", c), V::Int),
                    V::List(_) | V::Map(_) => {
                        return Err(self.err("E005", "number() cannot turn a whole list or map into a number"))
                    }
                    V::None => return Err(self.err("E005", "number() needs a value, not nothing")),
                })
            }
            ("float", 1) => {
                let (c, t) = (c0.unwrap(), t0.unwrap());
                Ok(match t {
                    V::Flt => (c, V::Flt),
                    V::Int => (format!("({} as f64)", c), V::Flt),
                    V::Str => (format!("({}.parse::<f64>().unwrap_or(0.0))", c), V::Flt),
                    V::Bool => (format!("if {} {{ 1.0 }} else {{ 0.0 }}", c), V::Flt),
                    V::List(_) | V::Map(_) => {
                        return Err(self.err("E005", "float() cannot turn a whole list or map into a number"))
                    }
                    V::None => return Err(self.err("E005", "float() needs a value, not nothing")),
                })
            }
            ("rnd", 2) | ("rand", 2) | ("random", 2) => {
                if a[0].1 != V::Int || a[1].1 != V::Int {
                    return Err(self.errh(
                        "E005",
                        "rnd(low, high) needs two whole numbers",
                        "example: rnd(1, 6) gives one of 1..6",
                    ));
                }
                Ok((format!("(qw_rand({}, {}))", a[0].0, a[1].0), V::Int))
            }
            ("pick", 1) => match t0.unwrap() {
                V::List(inner) => Ok((format!("qw_pick(&{})", c0.unwrap()), *inner)),
                other => Err(self.errh("E005", format!("pick() needs a list, not {}", other.name()), "")),
            },
            ("sum", 1) => match t0.unwrap() {
                V::List(inner) => match *inner {
                    V::Int => Ok((format!("({}.iter().sum::<i64>())", c0.unwrap()), V::Int)),
                    V::Flt => Ok((format!("({}.iter().sum::<f64>())", c0.unwrap()), V::Flt)),
                    other => Err(self.errh(
                        "E005",
                        format!("sum() needs numbers, the list holds {}", other.name()),
                        "",
                    )),
                },
                other => Err(self.errh(
                    "E005",
                    format!("sum() needs a list of numbers, not {}", other.name()),
                    "",
                )),
            },
            ("round", 1) | ("floor", 1) | ("ceil", 1) => {
                let t = t0.unwrap();
                if t == V::Int {
                    return Ok((c0.unwrap(), V::Int));
                }
                if t != V::Flt {
                    return Err(self.errh(
                        "E005",
                        format!("{}() needs a number, not {}", name, t.name()),
                        "",
                    ));
                }
                Ok((format!("(({}).{}() as i64)", c0.unwrap(), name), V::Int))
            }
            ("chars", 1) => match t0.unwrap() {
                V::Str => Ok((format!("qw_chars(&{})", c0.unwrap()), V::List(Box::new(V::Str)))),
                other => Err(self.errh("E005", format!("chars() needs text, not {}", other.name()), "")),
            },
            ("split", 2) => {
                if a[0].1 != V::Str || a[1].1 != V::Str {
                    return Err(self.errh(
                        "E005",
                        "split() needs text and a separator, both text",
                        "example: split(\"a-b\", \"-\")",
                    ));
                }
                Ok((
                    format!(
                        "({}.split(&{}).map(|s| s.to_string()).collect::<Vec<String>>())",
                        a[0].0, a[1].0
                    ),
                    V::List(Box::new(V::Str)),
                ))
            }
            ("join", 2) => {
                if !matches!(a[0].1, V::List(_)) || a[1].1 != V::Str {
                    return Err(self.errh(
                        "E005",
                        "join() wants a list then a text separator",
                        "example: join(names, \", \")",
                    ));
                }
                Ok((
                    format!(
                        "({}.iter().map(|x| x.to_string()).collect::<Vec<String>>().join(&{}))",
                        a[0].0, a[1].0
                    ),
                    V::Str,
                ))
            }
            ("save", 2) | ("append", 2) => {
                if a[0].1 != V::Str || a[1].1 != V::Str {
                    return Err(self.errh(
                        "E005",
                        format!("{}() needs two pieces of text: the words, then the file name", name),
                        "example: save(\"hi there\", \"notes.txt\")",
                    ));
                }
                let (txt, pth) = (&a[0].0, &a[1].0);
                let code = if name == "save" {
                    // save overwrites the file with the text as one line
                    format!(
                        "(match std::fs::write({}, format!(\"{{}}\\n\", {})) {{ Ok(_) => ({}.chars().count() as i64), Err(_) => -1i64 }})",
                        pth, txt, txt
                    )
                } else {
                    // append adds the text as a new line at the end
                    format!(
                        "{{ use std::io::Write; let qw_f = std::fs::OpenOptions::new().create(true).append(true).open({}); match qw_f.and_then(|mut f| writeln!(f, \"{{}}\", {})) {{ Ok(_) => ({}.chars().count() as i64), Err(_) => -1i64 }} }}",
                        pth, txt, txt
                    )
                };
                Ok((code, V::Int))
            }
            ("read", 1) => {
                if a[0].1 != V::Str {
                    return Err(self.errh(
                        "E005",
                        "read() needs the file name as text",
                        "example: story = read(\"notes.txt\")",
                    ));
                }
                // a missing file reads as empty text — no crash
                Ok((format!("(std::fs::read_to_string({}).unwrap_or_default())", a[0].0), V::Str))
            }
            ("lines", 1) => {
                if a[0].1 != V::Str {
                    return Err(self.errh(
                        "E005",
                        "lines() needs the file name as text",
                        "example: for line in lines(\"notes.txt\")",
                    ));
                }
                Ok((
                    format!(
                        "(std::fs::read_to_string({}).unwrap_or_default().lines().map(|s| s.to_string()).collect::<Vec<String>>())",
                        a[0].0
                    ),
                    V::List(Box::new(V::Str)),
                ))
            }
            ("sort", 1) => match t0.unwrap() {
                V::List(inner) if inner.numeric() || matches!(*inner, V::Str) => {
                    Ok((format!("qw_sort(&{})", c0.unwrap()), V::List(inner)))
                }
                V::List(inner) => Err(self.errh(
                    "E005",
                    format!("sort() works on numbers and text, not {}", inner.name()),
                    "",
                )),
                other => Err(self.errh(
                    "E005",
                    format!("sort() needs a list, not {}", other.name()),
                    "example: sort([3, 1, 2])",
                )),
            },
            ("reverse", 1) => match t0.unwrap() {
                V::List(inner) => Ok((format!("qw_reverse(&{})", c0.unwrap()), V::List(inner))),
                V::Str => Ok((
                    format!("({}.chars().rev().collect::<String>())", c0.unwrap()),
                    V::Str,
                )),
                other => Err(self.errh(
                    "E005",
                    format!("reverse() needs a list or text, not {}", other.name()),
                    "examples: reverse(xs) ;; reverse(\"abc\")",
                )),
            },
            ("numbers", 0) | ("texts", 0) | ("floats", 0) | ("flags", 0) | ("list", 0) => {
                // a typed empty list: qw CAN tell what would go inside it
                let t = match name {
                    "numbers" => V::Int,
                    "floats" => V::Flt,
                    "texts" => V::Str,
                    "flags" => V::Bool,
                    _ => return Err(self.errh("E005", "list() needs a type name", "use numbers() or texts()")),
                };
                Ok((
                    format!("Vec::<{}>::new()", t.rust()),
                    V::List(Box::new(t)),
                ))
            }
            ("nargs", 0) => Ok(("(qw_args().len() as i64)".to_string(), V::Int)),
            ("arg", 1) => {
                if a[0].1 != V::Int {
                    return Err(self.errh(
                        "E005",
                        "arg(n) needs a whole number position, starting at 1",
                        "example: arg(1) — the first word after the file name",
                    ));
                }
                Ok((
                    format!(
                        "(qw_args().get(({}) as usize - 1).cloned().unwrap_or_default())",
                        a[0].0
                    ),
                    V::Str,
                ))
            }
            ("keys", 1) => match t0.unwrap() {
                V::Map(_) => Ok((
                    format!("({}.keys().cloned().collect::<Vec<String>>())", c0.unwrap()),
                    V::List(Box::new(V::Str)),
                )),
                other => Err(self.errh(
                    "E005",
                    format!("keys() needs a map, not {}", other.name()),
                    "a map is made with {{\"key\": value}}",
                )),
            },
            ("values", 1) => match t0.unwrap() {
                V::Map(vt) => Ok((
                    format!(
                        "({}.values().cloned().collect::<Vec<{}>>())",
                        c0.unwrap(),
                        vt.rust()
                    ),
                    V::List(vt),
                )),
                other => Err(self.errh(
                    "E005",
                    format!("values() needs a map, not {}", other.name()),
                    "a map is made with {{\"key\": value}}",
                )),
            },
            ("add", 2) | ("push", 2) => match t0.unwrap() {
                V::List(inner) => {
                    if *inner != a[1].1 {
                        return Err(self.errh(
                            "E005",
                            format!(
                                "the list holds {}, but add() got {}",
                                inner.name(),
                                a[1].1.name()
                            ),
                            "a qw list holds ONE kind of thing",
                        ));
                    }
                    Ok((
                        format!("qw_list_add(&{}, {})", c0.unwrap(), keep(&a[1].0, &a[1].1)),
                        V::List(inner),
                    ))
                }
                other => Err(self.errh(
                    "E005",
                    format!("add() needs a list, not {}", other.name()),
                    "example: xs = add(xs, 4)",
                )),
            },
            ("contains", 2) | ("has", 2) => {
                let (ch, th) = (a[0].1.clone(), a[1].1.clone());
                match (&ch, &th) {
                    (V::Str, V::Str) => Ok((
                        format!("({}.contains(&{}))", a[0].0, keep(&a[1].0, &th)),
                        V::Bool,
                    )),
                    (V::List(inner), vt) if **inner == *vt => Ok((
                        format!("qw_has(&{}, &{})", a[0].0, keep(&a[1].0, &th)),
                        V::Bool,
                    )),
                    _ => Err(self.errh(
                        "E005",
                        format!(
                            "contains() needs two texts, or a list and one of its items — got {} and {}",
                            ch.name(),
                            th.name()
                        ),
                        "examples: contains(\"hi there\", \"hi\") ;; contains(xs, 3)",
                    )),
                }
            }
            ("replace", 3) => {
                if a[0].1 != V::Str || a[1].1 != V::Str || a[2].1 != V::Str {
                    return Err(self.errh(
                        "E005",
                        "replace() needs three texts: the words, the old piece, the new piece",
                        "example: replace(\"hi sam\", \"sam\", \"kim\")",
                    ));
                }
                Ok((
                    format!(
                        "({}.replace({}.as_str(), {}.as_str()))",
                        a[0].0, a[1].0, a[2].0
                    ),
                    V::Str,
                ))
            }
            ("min", 1) | ("max", 1) => {
                let t = t0.unwrap();
                match &t {
                    V::List(inner) if inner.numeric() => {
                        let f = if name == "min" { "qw_min" } else { "qw_max" };
                        Ok((format!("{}(&{})", f, c0.unwrap()), *inner.clone()))
                    }
                    V::List(_) | V::Map(_) => Err(self.errh(
                        "E005",
                        format!("{}() needs a list of numbers, not {}", name, t.name()),
                        "",
                    )),
                    other => Err(self.errh(
                        "E005",
                        format!("{}() needs a list, not {}", name, other.name()),
                        "example: max([3, 9, 1])",
                    )),
                }
            }
            _ => Err(self.errh(
                "E002",
                format!("qw has no {}() with {} input(s)", name, n),
                "built-ins: len upper lower trim text number float rnd pick sum round floor ceil add contains replace min max sort reverse numbers texts floats flags nargs arg chars split join keys values save append read lines",
            )),
        }
    }

    fn str_fn(&self, m: &str, code: String, t: V) -> Result<R, Diag> {
        if t != V::Str {
            return Err(self.errh("E005", format!("{}() needs text, not {}", m, t.name()), ""));
        }
        Ok((format!("({}.{}())", code, m), V::Str))
    }

    fn text_lit(&mut self, q: char) -> Result<R, Diag> {
        self.i += 1;
        let mut fmt = String::new();
        let mut args: Vec<String> = Vec::new();
        let mut closed = false;
        let mut depth = 0usize;
        while self.i < self.s.len() {
            let c = self.s[self.i];
            if c == '\\' {
                match self.at(self.i + 1) {
                    Some('n') => fmt.push_str("\\n"),
                    Some('t') => fmt.push_str("\\t"),
                    Some('r') => fmt.push_str("\\r"),
                    Some('\\') => fmt.push_str("\\\\"),
                    Some(x) if x == q => fmt.push(x),
                    Some(x) => {
                        fmt.push('\\');
                        fmt.push(x);
                    }
                    None => return Err(self.err("E003", "a \\ at the end of the line escapes nothing")),
                }
                self.i += 2;
                continue;
            }
            if depth == 0 && c == '{' && self.at(self.i + 1) == Some('{') {
                fmt.push('{');
                self.i += 2;
                continue;
            }
            if depth == 0 && c == '}' && self.at(self.i + 1) == Some('}') {
                fmt.push('}');
                self.i += 2;
                continue;
            }
            if depth == 0 && c == q {
                self.i += 1;
                closed = true;
                break;
            }
            if depth == 0 && c == '{' {
                depth = 1;
                self.i += 1;
                let start = self.i;
                while self.i < self.s.len() {
                    let d = self.s[self.i];
                    if d == '"' || d == '\'' {
                        return Err(self.errh(
                            "E004",
                            "qw keeps text simple: no quotes inside a {curly} piece",
                            "put that part in its own variable first",
                        ));
                    }
                    if d == '{' {
                        depth += 1;
                    } else if d == '}' {
                        depth -= 1;
                        if depth == 0 {
                            break;
                        }
                    }
                    self.i += 1;
                }
                if depth != 0 {
                    return Err(self.err("E003", "this '{' never closes — qw uses text {like this}"));
                }
                let inner: String = self.s[start..self.i].iter().collect();
                let sub = Ex::new(&inner, self.ln, true, self.env).all()?;
                fmt.push_str(if matches!(sub.1, V::List(_) | V::Map(_)) { "{:?}" } else { "{}" });
                args.push(sub.0);
                self.i += 1;
                continue;
            }
            if depth == 0 {
                if c == '}' {
                    fmt.push_str("\\}"); // single } in text is escaped for format!
                } else {
                    fmt.push(c);
                }
                self.i += 1;
            } else {
                self.i += 1;
            }
        }
        if !closed {
            return Err(self.errh(
                "E003",
                format!("a {} opened here never closes", q),
                format!("every {} needs a matching {}", q, q),
            ));
        }
        let mut code = format!("format!(\"{}\"", fmt);
        for arg in &args {
            code.push_str(", ");
            code.push_str(arg);
        }
        code.push(')');
        Ok((code, V::Str))
    }
}

// ---------------- statements / blocks ----------------

// returns the index of the first line NOT consumed
fn annot(out: &mut String, line: usize, text: &str) {
    out.push_str(&format!("// qw {}: {}\n", line, text));
    // the generated program tracks the current qw line, so a runtime error
    // can point back here (see qw_panic_setup in the prelude)
    out.push_str(&format!("qw_at_line({});\n", line));
}

// comment-only version for places that are NOT inside a function body
// (like the `fn` header of a def), where a bare statement would be illegal
fn annot_comment(out: &mut String, line: usize, text: &str) {
    out.push_str(&format!("// qw {}: {}\n", line, text));
}

fn tr_block(
    lines: &[L],
    start: usize,
    depth: usize,
    env: &mut Env,
    out: &mut String,      // statements for main
    funs_out: &mut String, // generated functions
    fn_ret: &mut Option<V>,
    errs: &mut Vec<Diag>,
) -> usize {
    let mut i = start;
    // keep going after a mistake: record it and skip to the next line
    macro_rules! try_line {
        ($e:expr) => {
            match $e {
                Ok(v) => v,
                Err(d) => {
                    errs.push(d);
                    i += 1;
                    continue;
                }
            }
        };
    }
    macro_rules! bail {
        ($d:expr) => {{
            errs.push($d);
            i += 1;
            continue;
        }};
    }
    // like bail, but also skip the indented body of a broken if/while/for
    // so its lines do not produce extra follow-up mistakes
    macro_rules! bail_skip {
        ($d:expr) => {{
            errs.push($d);
            i += 1;
            while i < lines.len() && lines[i].depth > depth {
                i += 1;
            }
            continue;
        }};
    }
    while i < lines.len() && lines[i].depth >= depth {
        if errs.len() >= 8 {
            return i; // enough mistakes for one pass — fix these first
        }
        let l = lines[i].clone();
        if l.depth > depth {
            errs.push(Diag::new(
                l.num,
                "E007",
                "this line is indented for no reason",
            )
            .hint("remove the extra spaces, or add a line above that starts a block (if / while / def)"));
            i += 1;
            continue;
        }
        let after = |kw: &str| cut_word(&l.text, kw);
        let nline = l.num;

        // ---- say / echo / print / show ----
        if let Some(rest) = after("say").or_else(|| after("echo")).or_else(|| after("print")).or_else(|| after("show")) {
            annot(out, nline, &l.text);
            let r = try_line!(Ex::new(&rest, nline, false, env).all());
            if r.1 == V::None {
                bail!(self_none(nline, "say"));
            }
            let printed = match &r.1 {
                V::Str => r.0.clone(),
                V::List(inner) if inner.flat() => format!("qw_str_list(&{})", r.0),
                V::Map(vt) if vt.flat() => format!("qw_str_map(&{})", r.0),
                V::List(_) | V::Map(_) => format!("format!(\"{{:?}}\", {})", r.0),
                _ => format!("format!(\"{{}}\", {})", r.0),
            };
            out.push_str(&format!("println!(\"{{}}\", {});\n", printed));
            i += 1;
            continue;
        }

        // ---- ask ----
        if let Some(rest) = after("ask") {
            annot(out, nline, &l.text);
            let mut parts = split_out(&rest, " ");
            let name = parts.remove(0).trim().to_string();
            if name.is_empty() || !name.chars().all(is_w) {
                bail!(Diag::new(nline, "E003", "ask needs a variable name, like: ask age"));
            }
            let prompt = parts.join(" ");
            if let Some(t) = env.vars.get(&name) {
                if *t != V::Str {
                    bail!(Diag::new(
                        nline,
                        "E005",
                        format!("'{}' was a {}, ask always brings in text", name, t.name()),
                    )
                    .hint(format!("store the text under a new name, or convert: number({name})")));
                }
            }
            let pcode = if prompt.is_empty() {
                String::new()
            } else {
                let r = try_line!(Ex::new(&prompt, nline, false, env).all());
                format!("print!(\"{{}}\", {});\n", r.0)
            };
            env.vars.insert(name.clone(), V::Str);
            out.push_str(&format!(
                "{p}let mut qw_line = String::new();\nstd::io::stdin().read_line(&mut qw_line).unwrap();\nlet mut {n} = qw_line.trim().to_string();\n",
                p = pcode,
                n = name
            ));
            i += 1;
            continue;
        }

        // ---- def ----
        if let Some(rest) = after("def") {
            annot_comment(funs_out, nline, &l.text);
            if l.depth > 0 {
                bail!(Diag::new(nline, "E007", "functions are defined at the top level, not inside if/while/def").hint("move this def to the start of a line"));
            }
            let head = split_out(&rest, ":").remove(0);
            let name: String = head.chars().take_while(|c| is_w(*c)).collect();
            if name.is_empty() {
                bail!(Diag::new(nline, "E003", "a function needs a name after 'def'"));
            }
            if env.funs.contains_key(&name) {
                bail!(Diag::new(
                    nline,
                    "E002",
                    format!("'{}' is already a function — pick a different name", name),
                )
                .hint("qw refuses duplicates on purpose"));
            }
            if name == "main" {
                bail!(Diag::new(
                    nline,
                    "E002",
                    format!("cannot name a function '{}' — that name is reserved", name),
                )
                .hint("pick another name, like start or go"));
            }
            // return type: after '->'
            let (head2, ret) = match rest.rsplit_once("->") {
                Some((h, r)) => {
                    let rt = r.trim().trim_end_matches(':').trim().to_ascii_lowercase();
                    let tv = try_line!(V::word(&rt).ok_or_else(|| {
                        Diag::new(nline, "E005", format!("unknown return type '{}'", r.trim()))
                            .hint("types: number float text flag — also: numbers texts floats flags (lists) and nummap textmap floatmap flagmap")
                    }));
                    (h.trim().to_string(), Some(tv))
                }
                None => (rest.trim_end_matches(':').trim().to_string(), None),
            };
            // params
            let inner: String = match head2.find('(') {
                Some(o) if head2.ends_with(')') => head2[o + 1..head2.len() - 1].to_string(),
                Some(_) => {
                    bail!(Diag::new(nline, "E003", "write the inputs like: def add(number a, number b)"))
                }
                None => String::new(),
            };
            let mut params = Vec::new();
            for p in split_out(&inner, ",") {
                let p = p.trim();
                if p.is_empty() {
                    continue;
                }
                let mut it = p.split_whitespace();
                let tyw = it.next().unwrap_or("");
                let nm = it.next().unwrap_or("");
                let tv = try_line!(V::word(&tyw.to_ascii_lowercase()).ok_or_else(|| {
                    Diag::new(nline, "E005", format!("unknown parameter type '{}'", tyw))
                        .hint("types: number float text flag — also: numbers texts floats flags (lists) and nummap textmap floatmap flagmap")
                }));
                if nm.is_empty() || !nm.chars().all(is_w) {
                    bail!(Diag::new(nline, "E003", format!("bad parameter '{}'", p))
                        .hint("write: type name, e.g. number age"));
                }
                params.push((nm.to_string(), tv));
            }
            // register BEFORE translating the body so recursion works
            env.funs.insert(name.clone(), Fun { params: params.clone(), ret: ret.clone() });
            let body_start = i + 1;
            let empty = !lines.get(body_start).is_some_and(|nx| nx.depth > l.depth);
            let mut fenv = Env { vars: HashMap::new(), funs: env.funs.clone() };
            for (pn, pt) in &params {
                fenv.vars.insert(pn.clone(), pt.clone());
            }
            let mut body = String::new();
            let mut fret: Option<V> = None;
            let next = if empty {
                body_start
            } else {
                let bd = lines[body_start].depth;
                tr_block(lines, body_start, bd, &mut fenv, &mut body, funs_out, &mut fret, errs)
            };
            if next < lines.len() && lines[next].depth > l.depth {
                bail!(Diag::new(lines[next].num, "E007", "this line is not indented under the def"));
            }
            if let Some(rt) = &ret {
                if fret.as_ref() != Some(rt) {
                    let got = fret.map(|v| v.name()).unwrap_or_else(|| "nothing".into());
                    bail!(Diag::new(
                        nline,
                        "E008",
                        format!("'{}' promises to return {}, but returns {}", name, rt.name(), got),
                    )
                    .hint("add or fix the 'return' line inside the function"));
                }
            } else if fret.is_some() {
                bail!(Diag::new(
                    nline,
                    "E008",
                    format!("'{}' returns a value but promises nothing", name),
                )
                .hint("add '-> type' to the def line, e.g. -> number"));
            }
            let ps = params
                .iter()
                .map(|(nm, t)| format!("mut {}: {}", nm, t.rust()))
                .collect::<Vec<_>>()
                .join(", ");
            let rs = ret.as_ref().map(|t| format!(" -> {}", t.rust())).unwrap_or_default();
            funs_out.push_str(&format!("fn {}({}){} {{\n{}}}\n", name, ps, rs, body));
            i = next;
            continue;
        }

        // ---- if / else if / else ----
        if let Some(rest) = after("if") {
            annot(out, nline, &l.text);
            let cond = try_line!(Ex::new(rest.trim_end_matches(':'), nline, false, env).all());
            if cond.1 != V::Bool {
                bail_skip!(Diag::new(
                    nline,
                    "E005",
                    format!("an 'if' needs a yes/no question, but this is {}", cond.1.name()),
                )
                .hint("questions like x > 3 give a flag"));
            }
            out.push_str(&format!("if {} {{\n", cond.0));
            let body_start = i + 1;
            let empty = !lines.get(body_start).is_some_and(|nx| nx.depth > l.depth);
            let mut i2 = body_start;
            if !empty {
                i2 = tr_block(lines, body_start, lines[body_start].depth, env, out, funs_out, fn_ret, errs);
            }
            // else / else if at the same depth
            loop {
                if i2 >= lines.len() || lines[i2].depth != depth {
                    break;
                }
                let t = lines[i2].text.clone();
                let tnum = lines[i2].num;
                if let Some(erest) = cut_word(&t, "else if") {
                    let c2 = try_line!(Ex::new(erest.trim_end_matches(':'), tnum, false, env).all());
                    if c2.1 != V::Bool {
                        bail_skip!(Diag::new(
                            tnum,
                            "E005",
                            format!("an 'else if' needs a yes/no question, but this is {}", c2.1.name()),
                        ));
                    }
                    out.push_str(&format!("}} else if {} {{\n", c2.0));
                    let bs = i2 + 1;
                    if lines.get(bs).is_some_and(|nx| nx.depth > depth) {
                        i2 = tr_block(lines, bs, lines[bs].depth, env, out, funs_out, fn_ret, errs);
                    }
                } else if cut_word(&t, "else").is_some() {
                    out.push_str("} else {\n");
                    let bs = i2 + 1;
                    if lines.get(bs).is_some_and(|nx| nx.depth > depth) {
                        i2 = tr_block(lines, bs, lines[bs].depth, env, out, funs_out, fn_ret, errs);
                    } else {
                        i2 = bs;
                    }
                } else {
                    break;
                }
            }
            out.push_str("}\n");
            i = i2;
            continue;
        }

        // ---- while ----
        if let Some(rest) = after("while") {
            annot(out, nline, &l.text);
            let cond = try_line!(Ex::new(rest.trim_end_matches(':'), nline, false, env).all());
            if cond.1 != V::Bool {
                bail_skip!(Diag::new(
                    nline,
                    "E005",
                    format!("a 'while' needs a yes/no question, but this is {}", cond.1.name()),
                ));
            }
            // `while yes` is the beginner way to say "forever" — emit Rust's
            // loop form so no compiler warning appears
            let opener = if cond.0 == "true" { "loop".to_string() } else { format!("while {}", cond.0) };
            out.push_str(&format!("{} {{\n", opener));
            let body_start = i + 1;
            let empty = !lines.get(body_start).is_some_and(|nx| nx.depth > l.depth);
            let next = if empty {
                body_start
            } else {
                tr_block(lines, body_start, lines[body_start].depth, env, out, funs_out, fn_ret, errs)
            };
            out.push_str("}\n");
            i = next;
            continue;
        }

        // ---- again (Rust loop) / stop (break) / skip (continue) ----
        let lowtext = l.text.to_ascii_lowercase();
        if lowtext == "stop" {
            if depth == 0 {
                bail!(Diag::new(nline, "E003", "stop only means something inside a loop")
                    .hint("stop ends a while/for/again loop — there is no loop here"));
            }
            annot(out, nline, &l.text);
            out.push_str("break;\n");
            i += 1;
            continue;
        }
        if lowtext == "skip" || lowtext == "next" {
            if depth == 0 {
                bail!(Diag::new(nline, "E003", "skip only means something inside a loop")
                    .hint("skip jumps to the next turn of a while/for/again loop — there is no loop here"));
            }
            annot(out, nline, &l.text);
            out.push_str("continue;\n");
            i += 1;
            continue;
        }
        if lowtext == "again" || lowtext == "again:" {
            annot(out, nline, &l.text);
            out.push_str("loop {\n");
            let body_start = i + 1;
            let empty = !lines.get(body_start).is_some_and(|nx| nx.depth > l.depth);
            let next = if empty {
                body_start
            } else {
                tr_block(lines, body_start, lines[body_start].depth, env, out, funs_out, fn_ret, errs)
            };
            out.push_str("}\n");
            i = next;
            continue;
        }

        // ---- for ----
        if let Some(rest) = after("for") {
            annot(out, nline, &l.text);
            let rest = rest.trim_end_matches(':').trim().to_string();
            let inpos = try_line!(find_word(&rest, "in").ok_or_else(|| {
                Diag::new(nline, "E003", "a 'for' loop needs 'in': for x in ...")
                    .hint("examples: for x in xs ;; for i in 1..5")
            }));
            let name: String = rest.chars().take(inpos).collect::<String>().trim().to_string();
            let expr: String = rest.chars().skip(inpos + 2).collect::<String>().trim().to_string();
            if name.is_empty() || !name.chars().all(is_w) {
                bail!(Diag::new(nline, "E003", format!("'{}' is not a name qw can use", name)));
            }
            let range: Vec<String> = split_out(&expr, "..");
            let (loop_open, var_type) = if range.len() == 2 {
                let lo = try_line!(Ex::new(range[0].trim(), nline, false, env).all());
                let hi = try_line!(Ex::new(range[1].trim(), nline, false, env).all());
                if lo.1 != V::Int || hi.1 != V::Int {
                    bail!(Diag::new(nline, "E005", "a range like 1..5 needs two whole numbers"));
                }
                (format!("for {} in ({}..{}) {{", name, lo.0, hi.0), V::Int)
            } else {
                let e = try_line!(Ex::new(&expr, nline, false, env).all());
                match e.1 {
                    V::List(inner) => {
                        let t = *inner;
                        (format!("for {} in ({}).iter().cloned() {{", name, e.0), t)
                    }
                    V::Str => (format!("for {} in qw_chars(&{}) {{", name, e.0), V::Str),
                    V::Map(_) => {
                        // walking a map gives its keys, one at a time (like Python)
                        (format!("for {} in ({}).keys().cloned() {{", name, e.0), V::Str)
                    }
                    other => {
                        bail!(Diag::new(
                            nline,
                            "E005",
                            format!("'for' needs a list, a range or a map, not {}", other.name()),
                        )
                        .hint("for i in 1..5 loops over numbers ;; for ch in text gives one letter at a time ;; for k in map gives each key"))
                    }
                }
            };
            let old = env.vars.get(&name).cloned();
            env.vars.insert(name.clone(), var_type);
            out.push_str(&format!("{}\n", loop_open));
            let body_start = i + 1;
            let empty = !lines.get(body_start).is_some_and(|nx| nx.depth > l.depth);
            let next = if empty {
                body_start
            } else {
                tr_block(lines, body_start, lines[body_start].depth, env, out, funs_out, fn_ret, errs)
            };
            out.push_str("}\n");
            match old {
                Some(t) => {
                    env.vars.insert(name.clone(), t);
                }
                None => {
                    env.vars.remove(&name);
                }
            }
            i = next;
            continue;
        }

        // ---- return ----
        if let Some(rest) = after("return") {
            annot(out, nline, &l.text);
            if rest.is_empty() {
                if fn_ret.is_some() {
                    bail!(Diag::new(nline, "E008", "this function promises a value, so 'return' needs one"));
                }
                out.push_str("return;\n");
            } else {
                let r = try_line!(Ex::new(&rest, nline, false, env).all());
                if r.1 == V::None {
                    bail!(self_none(nline, "return"));
                }
                let vt = r.1.clone();
                match fn_ret {
                    None => *fn_ret = Some(vt),
                    Some(t) => {
                        if *t != vt && !(t.numeric() && vt.numeric()) {
                            bail!(Diag::new(
                                nline,
                                "E008",
                                format!(
                                    "two returns in this function give different kinds: {} then {}",
                                    t.name(),
                                    vt.name()
                                ),
                            ));
                        }
                    }
                }
                let casted = match (&r.1, fn_ret.as_ref().unwrap()) {
                    (V::Int, V::Flt) => format!("({} as f64)", r.0),
                    _ => r.0.clone(),
                };
                out.push_str(&format!("return {};\n", casted));
            }
            i += 1;
            continue;
        }

        // ---- assignment (name = expression) ----
        let eq = split_out(&l.text, "=");
        let is_assign = eq.len() >= 2
            && !(eq.len() >= 3 && eq[1].trim().is_empty()) // that's a bare 'a == b'
            && !eq[0].trim().ends_with(['!', '<', '>', '='])
            && !eq[0].trim().is_empty();
        if is_assign {
            annot(out, nline, &l.text);
            let target = eq[0].trim().to_string();
            let value = eq[1..].join("=").trim().to_string();
            if target.contains('[') {
                // element assignment: xs[0] = 9 or ages["sam"] = 13
                let open = match target.find('[') {
                    Some(o) => o,
                    None => unreachable!(),
                };
                if !target.trim_end().ends_with(']') {
                    bail!(Diag::new(nline, "E003", format!("'{}' is not a name qw can use", target))
                        .hint("names use letters, numbers and _"));
                }
                let base = target[..open].trim().to_string();
                if base.is_empty() || !base.chars().all(is_w) {
                    bail!(Diag::new(nline, "E003", format!("'{}' is not a name qw can use", base))
                        .hint("names use letters, numbers and _"));
                }
                let bt = match env.vars.get(&base).cloned() {
                    Some(t) => t,
                    None => {
                        bail!(Diag::new(nline, "E001", format!("'{}' was never set", base))
                            .hint(format!("make it first with '{} = ...'", base)));
                    }
                };
                let idxs = target[open + 1..target.trim_end().len() - 1].trim().to_string();
                let idx = try_line!(Ex::new(&idxs, nline, false, env).all());
                let val = try_line!(Ex::new(&value, nline, false, env).all());
                if val.1 == V::None {
                    bail!(self_none(nline, &base));
                }
                match bt {
                    V::List(inner) => {
                        if idx.1 != V::Int {
                            bail!(Diag::new(nline, "E005", "the position inside [ ] must be a whole number"));
                        }
                        if *inner != val.1 {
                            bail!(Diag::new(
                                nline,
                                "E005",
                                format!("the list holds {}, but this gives {}", inner.name(), val.1.name()),
                            )
                            .hint("a qw list holds ONE kind of thing"));
                        }
                        out.push_str(&format!("qw_set(&mut {}, {}, {});\n", base, idx.0, val.0));
                    }
                    V::Map(vt) => {
                        if idx.1 != V::Str {
                            bail!(Diag::new(nline, "E005", "a map needs a text key inside [ ]")
                                .hint("example: ages[\"sam\"] = 13"));
                        }
                        if *vt != val.1 {
                            bail!(Diag::new(
                                nline,
                                "E005",
                                format!("the map holds {}, but this gives {}", vt.name(), val.1.name()),
                            )
                            .hint("a qw map holds ONE kind of value"));
                        }
                        out.push_str(&format!("{}.insert(({}).to_string(), {});\n", base, idx.0, val.0));
                    }
                    other => {
                        bail!(Diag::new(nline, "E005", format!("[ ] = works on lists and maps, not {}", other.name())));
                    }
                }
                i += 1;
                continue;
            }
            let name = target;
            if !name.chars().all(is_w) {
                bail!(Diag::new(nline, "E003", format!("'{}' is not a name qw can use", name))
                    .hint("names use letters, numbers and _"));
            }
            let val = try_line!(Ex::new(&value, nline, false, env).all());
            if val.1 == V::None {
                bail!(self_none(nline, &name));
            }
            if let Some(old) = env.vars.get(&name).cloned() {
                if old != val.1 {
                    let hint = if old == V::Int && val.1 == V::Flt {
                        "use '//' to divide whole numbers, or start the variable as a float"
                    } else {
                        "qw variables keep their kind — use a new name for the other kind"
                    };
                    bail!(Diag::new(
                        nline,
                        "E005",
                        format!("'{}' was a {}, but this gives {}", name, old.name(), val.1.name()),
                    )
                    .hint(hint));
                }
            }
            if !env.vars.contains_key(&name) {
                env.vars.insert(name.clone(), val.1.clone());
                out.push_str(&format!("let mut {} = {};\n", name, keep(&val.0, &val.1)));
            } else {
                out.push_str(&format!("{} = {};\n", name, keep(&val.0, &val.1)));
            }
            i += 1;
            continue;
        }

        // ---- bare expression (usually a function call for its effect) ----
        annot(out, nline, &l.text);
        let r = try_line!(Ex::new(&l.text, nline, false, env).all());
        out.push_str(&format!("{};\n", r.0));
        i += 1;
    }
    i
}

fn self_none(line: usize, what: &str) -> Diag {
    Diag::new(
        line,
        "E005",
        format!("{}() gives nothing back, so it cannot be used as a value", what),
    )
    .hint("functions that return something need '-> type' and a 'return' in the def")
}

// ---------------- top level ----------------

pub(crate) fn translate(src: &str) -> Result<String, Vec<Diag>> {
    let lines = match lex(src) {
        Ok(l) => l,
        Err(d) => return Err(vec![d]), // syntax errors: first one is the useful one
    };
    let mut env = Env { vars: HashMap::new(), funs: HashMap::new() };
    let mut main_body = String::new();
    let mut funs_body = String::new();
    let mut ret = None;
    let mut errs: Vec<Diag> = Vec::new();
    let next = tr_block(&lines, 0, 0, &mut env, &mut main_body, &mut funs_body, &mut ret, &mut errs);
    if next < lines.len() {
        errs.push(Diag::new(lines[next].num, "E007", "unexpected indentation here"));
    }
    if errs.len() >= 8 {
        errs.push(Diag::new(0, "E999", "...stopped after 8 mistakes — fix these and check again"));
    }
    if !errs.is_empty() {
        return Err(errs);
    }
    let body = format!("{}\nfn main() {{\n{}}}\n", funs_body, main_body);
    let mut code = format!("{}\n{}", prelude_for(&body), body);

    // ---- runtime-error setup -------------------------------------------
    // The generated program tracks the current qw line (each statement sets
    // it via qw_at_line, emitted next to the // qw N: annotation) and embeds
    // the original qw source (QW_SRC). A panic hook installed at startup
    // turns a crash into a friendly qw error with the real qw line shown.
    if let Some(pos) = code.rfind("fn main() {\n") {
        let cut = pos + "fn main() {\n".len();
        code.insert_str(cut, "qw_panic_setup();");
    }
    let src_consts: Vec<String> = src.lines().map(|l| format!("{:?}", l)).collect();
    code.push_str(&format!(
        "\nconst QW_SRC: &[&str] = &[{}];\n",
        src_consts.join(",")
    ));
    Ok(code)
}

pub(crate) fn render_all(diags: &[Diag], filename: &str, src: &str) -> String {    diags
        .iter()
        .map(|d| d.render(filename, src))
        .collect::<Vec<String>>()
        .join("\n")
}

fn main() {
    let argv: Vec<String> = std::env::args().collect();
    if argv.len() >= 2 && argv[1] == "play" {
        play::play();
    }
    if argv.len() >= 2 && argv[1] == "learn" {
        learn();
        return;
    }
    if argv.len() < 3 {
        println!("{}", VERSION);
    println!("qw — quick workflow. write it, run it, it becomes Rust.");
    println!(
        "usage:\n  qw run   file.qw    translate, compile and run\n  qw show  file.qw    print the generated Rust\n  qw check file.qw    check only (fast)\n  qw build file.qw    translate and compile, keep the .exe\n  qw play           type code in a window, press Run, see output\n  qw learn [file]  see how qw becomes Rust"
    );
        std::process::exit(2);
    }
    let cmd = argv[1].as_str();
    let path = PathBuf::from(&argv[2]);
    if !path.exists() {
        eprintln!("error: cannot find {}", path.display());
        std::process::exit(1);
    }
    let src = std::fs::read_to_string(&path).unwrap_or_else(|e| {
        eprintln!("error: cannot read {}: {}", path.display(), e);
        std::process::exit(1);
    });
    let fname = path
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("script.qw")
        .to_string();
    let die = |ds: Vec<Diag>| -> ! {
        eprint!("{}", render_all(&ds, &fname, &src));
        std::process::exit(1);
    };

    match cmd {
        "learn" => {
            learn();
        }
        "check" => match translate(&src) {
            Ok(_) => println!("{}: all good", fname),
            Err(d) => die(d),
        },
        "show" => match translate(&src) {
            Ok(code) => println!("{}", code),
            Err(d) => die(d),
        },
        "run" | "build" => {
            // cache key: qw version + file content. Same key = same generated Rust.
            // (command-line args are passed to the program at runtime, not baked in)
            let mut key = VERSION.to_string();
            key.push_str(&src);
            let mut hash: u64 = 1469598103934665603;
            for b in key.as_bytes() {
                hash ^= *b as u64;
                hash = hash.wrapping_mul(1099511628211);
            }
            let cache = std::env::temp_dir().join("qw-cache");
            let _ = std::fs::create_dir_all(&cache);
            let cached = cache.join(format!("{:016x}.exe", hash));

            if cmd == "run" && cached.exists() {
                // nothing changed: skip translate AND compile entirely
                let s = Command::new(&cached)
                    .args(&argv[3..])
                    .status()
                    .unwrap_or_else(|e| {
                        eprintln!("error: cannot start the cached program: {}", e);
                        std::process::exit(1);
                    });
                std::process::exit(s.code().unwrap_or(1));
            }

            let code = match translate(&src) {
                Ok(c) => c,
                Err(d) => die(d),
            };
            let tmp = std::env::temp_dir().join(format!("qw-{}", std::process::id()));
            let _ = std::fs::create_dir_all(&tmp);
            let rs = tmp.join("script.rs");
            if let Err(e) = std::fs::write(&rs, &code) {
                eprintln!("error: cannot write {}: {}", rs.display(), e);
                std::process::exit(1);
            }
            let out = if cmd == "run" {
                cached
            } else {
                path.parent()
                    .unwrap_or(std::path::Path::new("."))
                    .join(path.file_stem().and_then(|s| s.to_str()).unwrap_or("out"))
                    .with_extension("exe")
            };
            // 'run' optimizes nothing (fast compile): the program is tiny anyway.
            // 'build' keeps -O: that exe is meant to stay.
            let status = if cmd == "run" {
                Command::new("rustc").arg("-C").arg("debuginfo=0").arg("-C").arg("overflow-checks=on").arg(&rs).arg("-o").arg(&out).status()
            } else {
                Command::new("rustc").arg("-O").arg("-C").arg("overflow-checks=on").arg(&rs).arg("-o").arg(&out).status()
            };
            match status {
                Err(e) => {
                    eprintln!("error: could not start rustc ({}). Is Rust installed?", e);
                    std::process::exit(1);
                }
                Ok(s) if !s.success() => {
                    eprintln!("the qw program is fine, but the generated Rust did not compile — please report this as a qw bug");
                    eprintln!("generated code is at: {}", rs.display());
                    std::process::exit(1);
                }
                _ => {}
            }
            if cmd == "run" {
                let s = Command::new(&out)
                    .args(&argv[3..])
                    .status()
                    .unwrap_or_else(|e| {
                        eprintln!("error: cannot start the program: {}", e);
                        std::process::exit(1);
                    });
                std::process::exit(s.code().unwrap_or(1));
            } else {
                println!("built {}", out.display());
            }
        }
        other => {
            eprintln!("unknown command '{}'. use: run | show | check | build | learn", other);
            std::process::exit(2);
        }
    }
}

// ---------------- qw ide: local browser editor ----------------

fn learn() {
    println!("qw -> Rust: every qw line becomes real Rust\n");
    println!("  you write (qw)            Rust does");
    println!("  ----------------------------------------");
    println!("  say \"hi\"                 println!(\"{{}}\", \"hi\");");
    println!("  n = 14                     let mut n = 14i64;");
    println!("  n = n + 1                  n = n + 1;");
    println!("  if age > 10 ...            if age > 10 {{ ... }}");
    println!("  while n < 20 ...           while n < 20 {{ ... }}");
    println!("  again ...                  loop {{ ... }}        (forever, until stop)");
    println!("  stop                       break;");
    println!("  skip                       continue;");
    println!("  for i in 1..5 ...          for i in 1i64..5i64 {{ ... }}");
    println!("  def square(number x) ...   fn square(x: i64) -> i64 {{ ... }}");
    println!("  return x ** 2              return (x as f64).powf(2.0) as i64;");
    println!("  xs = [1, 2, 3]             let mut xs = vec![1i64, 2i64, 3i64];");
    println!("  say xs[0]                  println!(\"{{}}\", qw_at(&xs, 0));");
    println!("  \"hi {{name}}!\"             format!(\"hi {{}}!\", name)");
    println!("  save(\"hi\", \"notes.txt\")  writes 'hi' into notes.txt (overwrites)");
    println!("  append(\"hi\", \"f.txt\")    adds 'hi' as a new line at the end");
    println!("  story = read(\"f.txt\")     reads the whole file as text");
    println!("  for line in lines(\"f\")    each line of a file, one by one");
    println!("  ages = {{\"sam\": 12}}      a map: text keys, one kind of value");
    println!("  ages[\"sam\"] = 13         change or add a map entry");
    println!("  say keys(ages)            all keys ;; values(ages) all values");
    println!("  xs[0] = 9                 change a list item");
    println!("  xs = add(xs, 4)           add one item to a list");
    println!("  say contains(\"hi\",\"i\")  true/false: is it in there? (lists too)");
    println!("  say replace(t, \"a\",\"b\") swap pieces of text");
    println!("  say max([3,9,1])          biggest ;; min() smallest");
    println!("  xs = numbers()            begin an empty list of numbers");
    println!("  say sort(xs)              smallest to biggest ;; reverse() flips");
    println!("  say arg(1)                word you typed after the file name");
    println!();
    println!("check reports every mistake it can find at once (up to 8), not just the first.");
    println!();
    println!("same thing, other spellings: say/echo/print/show ;; yes/true ;; no/false");
    println!("is/== ;; is not/!= ;; and/&& ;; or/|| ;; * / times ;; # / -- comments");
    println!();
    println!("your whole program IS Rust: same speed, same safety, friendlier words.");
    println!("use 'qw show file.qw' to see the Rust your program becomes.");
}
