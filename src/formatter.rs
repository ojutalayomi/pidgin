//! `pidgin fmt`: a comment-preserving, token-based formatter.
//!
//! The lexer discards comments, so this uses its own small scanner that keeps them. It
//! normalises spacing around operators, commas, colons and brackets, puts each statement on
//! its own line, breaks after `{` and before `}` of blocks, indents by nesting (4 spaces),
//! joins `} else {`, and collapses runs of blank lines. Line breaks you wrote are kept, long
//! lines are never wrapped, and the inside of strings and comments is untouched.
//!
//! Before a result is used, `format_checked` verifies it lexes to the same tokens as the
//! original, so formatting can never change what a program means.

use std::collections::HashSet;
use std::path::{Path, PathBuf};

const INDENT: &str = "    ";

#[derive(Clone, Copy, PartialEq, Debug)]
enum Kind {
    Word,
    Num,
    /// A string literal, kept verbatim.
    Value,
    Op,
    Punct,
    LineComment,
    BlockComment,
}

#[derive(Clone, Debug)]
struct Tok {
    kind: Kind,
    text: String,
    /// Line breaks in the whitespace before this token.
    nl_before: usize,
    /// Spaces or tabs directly before this token on the same line.
    space_before: bool,
}

const OPERATORS: [&str; 23] = [
    "<=>", ":=", "::", "->", "<-", "=>", "==", "!=", "<=", ">=", "&&", "||", "??", "**", "++",
    "--", "%%", "^^", "+=", "-=", "*=", "/=", "%=",
];

fn scan(source: &str) -> Vec<Tok> {
    let chars: Vec<char> = source.chars().collect();
    let mut toks = Vec::new();
    let mut i = 0;
    while i < chars.len() {
        let (mut nl, mut sp) = (0, false);
        while i < chars.len() && chars[i].is_whitespace() {
            if chars[i] == '\n' {
                nl += 1;
                sp = false;
            } else {
                sp = true;
            }
            i += 1;
        }
        if i >= chars.len() {
            break;
        }
        let start = i;
        let c = chars[i];
        let kind;
        if c == '#' || (c == '/' && chars.get(i + 1) == Some(&'/')) {
            while i < chars.len() && chars[i] != '\n' {
                i += 1;
            }
            kind = Kind::LineComment;
        } else if c == '/' && chars.get(i + 1) == Some(&'*') {
            i += 2;
            while i < chars.len() && !(chars[i] == '*' && chars.get(i + 1) == Some(&'/')) {
                i += 1;
            }
            i = (i + 2).min(chars.len());
            kind = Kind::BlockComment;
        } else if c == '"' || c == '`' {
            i += 1;
            while i < chars.len() && chars[i] != c {
                if chars[i] == '\\' {
                    i += 1;
                }
                i += 1;
            }
            i = (i + 1).min(chars.len());
            kind = Kind::Value;
        } else if c.is_ascii_digit() {
            while i < chars.len() && (chars[i].is_ascii_digit() || chars[i] == '.') {
                i += 1;
            }
            kind = Kind::Num;
        } else if c.is_ascii_alphabetic() || c == '_' {
            while i < chars.len() && (chars[i].is_ascii_alphanumeric() || chars[i] == '_') {
                i += 1;
            }
            kind = Kind::Word;
        } else if let Some(op) = OPERATORS.iter().find(|op| {
            op.chars()
                .enumerate()
                .all(|(k, ch)| chars.get(i + k) == Some(&ch))
        }) {
            i += op.len();
            kind = Kind::Op;
        } else {
            i += 1;
            kind = if "(){}[],;.:?!+-*/%=<>|&^~@$".contains(c) {
                Kind::Punct
            } else {
                Kind::Op
            };
        }
        toks.push(Tok {
            kind,
            text: chars[start..i].iter().collect(),
            nl_before: nl,
            space_before: sp,
        });
    }
    toks
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Role {
    Normal,
    Unary,
    BlockOpen,
    BlockClose,
    LitOpen,
    LitClose,
    ImportOpen,
    ImportClose,
    TypeColon,
    GenericOpen,
    GenericClose,
    Preserve,
}

#[derive(Clone, Copy, PartialEq)]
enum FrameKind {
    Paren,
    Bracket,
    Block,
    Lit,
    Import,
}

struct Frame {
    kind: FrameKind,
    /// Output line the opener was written on (frames opened on one line indent once).
    line: usize,
    ternary: usize,
}

const CONTROL: [&str; 11] = [
    "if", "while", "for", "catch", "return", "throw", "print", "println", "printerr", "in", "else",
];
const WANTS_OPERAND: [&str; 8] = [
    "return", "throw", "print", "println", "printerr", "in", "else", "new",
];

fn lower(t: &Tok) -> String {
    t.text.to_ascii_lowercase()
}

fn is_word(t: &Tok, w: &str) -> bool {
    t.kind == Kind::Word && lower(t) == w
}

struct Emitter<'a> {
    toks: &'a [Tok],
    lines: Vec<String>,
    cur: String,
    stack: Vec<Frame>,
    expect_block: Option<usize>,
    in_import: bool,
    generic: HashSet<usize>,
    /// Pending `?` count outside any brackets.
    root_ternary: usize,
    roles: Vec<Role>,
}

/// Mark the `<` / `>` pairs that are generic type arguments (`list<T>`, `Array<Integer>`).
fn find_generics(toks: &[Tok]) -> HashSet<usize> {
    let mut found = HashSet::new();
    let mut i = 1;
    while i < toks.len() {
        let is_lt = toks[i].text == "<" && toks[i].kind == Kind::Punct;
        let prev = &toks[i - 1];
        let eligible = prev.kind == Kind::Word
            && (prev
                .text
                .chars()
                .next()
                .is_some_and(|c| c.is_ascii_uppercase())
                || matches!(prev.text.as_str(), "list" | "array")
                || (i >= 2 && is_word(&toks[i - 2], "function")));
        if is_lt && eligible {
            let (mut depth, mut j, mut close) = (0i32, i, None);
            while j < toks.len() {
                let t = &toks[j];
                match (t.kind, t.text.as_str()) {
                    (Kind::Punct, "<") => depth += 1,
                    (Kind::Punct, ">") => {
                        depth -= 1;
                        if depth == 0 {
                            close = Some(j);
                            break;
                        }
                    }
                    (Kind::Word, _) | (Kind::Punct, ",") | (Kind::Punct, "|") => {}
                    (Kind::Punct, "[") | (Kind::Punct, "]") => {}
                    _ => break,
                }
                j += 1;
            }
            if let Some(close) = close {
                let after_ok = toks.get(close + 1).is_none_or(|n| {
                    n.nl_before > 0
                        || matches!(
                            n.text.as_str(),
                            "(" | "{" | "=" | ")" | "," | ";" | ">" | "|" | "]" | ":"
                        )
                });
                if after_ok {
                    for (k, t) in toks.iter().enumerate().take(close + 1).skip(i) {
                        if t.kind == Kind::Punct && (t.text == "<" || t.text == ">") {
                            found.insert(k);
                        }
                    }
                    i = close;
                }
            }
        }
        i += 1;
    }
    found
}

impl<'a> Emitter<'a> {
    fn new(toks: &'a [Tok]) -> Self {
        Emitter {
            toks,
            lines: Vec::new(),
            cur: String::new(),
            stack: Vec::new(),
            expect_block: None,
            in_import: false,
            generic: find_generics(toks),
            root_ternary: 0,
            roles: vec![Role::Normal; toks.len()],
        }
    }

    fn ternary(&self) -> usize {
        self.stack.last().map_or(self.root_ternary, |f| f.ternary)
    }

    fn top_is_block_or_root(&self) -> bool {
        self.stack.last().is_none_or(|f| f.kind == FrameKind::Block)
    }

    fn flush(&mut self) {
        let line = std::mem::take(&mut self.cur);
        self.lines.push(line.trim_end().to_string());
    }

    /// Indent level for a line starting at token `i`: opener lines still open after the
    /// closers this line starts with.
    fn level_at(&self, i: usize) -> usize {
        let mut closers = 0;
        while let Some(t) = self.toks.get(i + closers) {
            let is_closer = t.kind == Kind::Punct && matches!(t.text.as_str(), ")" | "]" | "}");
            if !is_closer || (closers > 0 && t.nl_before > 0) {
                break;
            }
            // A block's `}` always starts its own line, so it ends this run of closers.
            let frame = self
                .stack
                .len()
                .checked_sub(closers + 1)
                .map(|k| self.stack[k].kind);
            if closers > 0 && t.text == "}" && frame == Some(FrameKind::Block) {
                break;
            }
            closers += 1;
        }
        let keep = self.stack.len().saturating_sub(closers);
        let mut seen: Vec<usize> = Vec::new();
        for f in &self.stack[..keep] {
            if !seen.contains(&f.line) {
                seen.push(f.line);
            }
        }
        seen.len()
    }

    fn role_of(&self, i: usize) -> Role {
        let t = &self.toks[i];
        // Comments are transparent: look at the last code token instead.
        let prev = (0..i)
            .rev()
            .find(|&k| !matches!(self.toks[k].kind, Kind::LineComment | Kind::BlockComment))
            .map(|k| (k, self.roles[k]));
        if t.kind == Kind::Op {
            return if matches!(t.text.as_str(), "++" | "--" | "%%" | "^^" | "<=>" | "::") {
                Role::Preserve
            } else {
                Role::Normal
            };
        }
        if t.kind != Kind::Punct {
            return Role::Normal;
        }
        let prev_tok = prev.map(|(p, _)| &self.toks[p]);
        let value_before = prev.is_some_and(|(p, r)| {
            let pt = &self.toks[p];
            let ends_value = match pt.kind {
                Kind::Word => !WANTS_OPERAND.contains(&lower(pt).as_str()),
                Kind::Num | Kind::Value => true,
                Kind::Punct => matches!(pt.text.as_str(), ")" | "]"),
                _ => false,
            };
            ends_value || matches!(r, Role::LitClose | Role::GenericClose)
        });
        match t.text.as_str() {
            "{" => {
                if self.in_import {
                    Role::ImportOpen
                } else if self.expect_block == Some(self.stack.len())
                    || prev_tok.is_some_and(|p| {
                        (p.kind == Kind::Punct && p.text == ")")
                            || (p.kind == Kind::Word
                                && matches!(lower(p).as_str(), "else" | "try" | "finally" | "do"))
                    })
                {
                    Role::BlockOpen
                } else {
                    Role::LitOpen
                }
            }
            "}" => match self.stack.last().map(|f| f.kind) {
                Some(FrameKind::Lit) => Role::LitClose,
                Some(FrameKind::Import) => Role::ImportClose,
                _ => Role::BlockClose,
            },
            ":" => {
                if self.ternary() > 0 {
                    Role::Normal
                } else {
                    Role::TypeColon
                }
            }
            "<" if self.generic.contains(&i) => Role::GenericOpen,
            ">" if self.generic.contains(&i) => Role::GenericClose,
            "!" => Role::Unary,
            "-" | "+" if !value_before => Role::Unary,
            _ => Role::Normal,
        }
    }

    fn needs_space(&self, i: usize, role: Role, prev: (usize, Role)) -> bool {
        let c = &self.toks[i];
        let (pi, prole) = prev;
        let p = &self.toks[pi];
        let punct = |t: &Tok, s: &str| t.kind == Kind::Punct && t.text == s;

        if c.kind == Kind::Punct && matches!(c.text.as_str(), "," | ";" | ")" | "]" | ".") {
            return false;
        }
        if punct(p, ".") || punct(p, "(") || punct(p, "[") {
            return false;
        }
        match prole {
            Role::LitOpen => return c.space_before,
            Role::ImportOpen => return true,
            Role::Unary => return false,
            Role::GenericOpen => return false,
            Role::TypeColon => return true,
            Role::Preserve => return c.space_before,
            _ => {}
        }
        match role {
            Role::LitClose => return c.space_before,
            Role::ImportClose => return true,
            Role::TypeColon | Role::GenericOpen | Role::GenericClose => return false,
            Role::Preserve => return c.space_before,
            _ => {}
        }
        if prole == Role::GenericClose {
            return !punct(c, "(");
        }
        if punct(c, "(") {
            let control = p.kind == Kind::Word && CONTROL.contains(&lower(p).as_str());
            if control {
                return true;
            }
            return !(p.kind == Kind::Word || punct(p, ")") || punct(p, "]"));
        }
        if punct(c, "[") {
            let operand_word = p.kind == Kind::Word && !WANTS_OPERAND.contains(&lower(p).as_str());
            return !(operand_word || punct(p, ")") || punct(p, "]") || p.kind == Kind::Value);
        }
        true
    }

    fn run(mut self) -> String {
        let toks = self.toks;
        let mut prev: Option<(usize, Role)> = None;
        for i in 0..toks.len() {
            let t = &toks[i];
            let role = self.role_of(i);
            let is_comment = matches!(t.kind, Kind::LineComment | Kind::BlockComment);
            let trailing_comment = is_comment && t.nl_before == 0 && prev.is_some();
            let closer = t.kind == Kind::Punct && matches!(t.text.as_str(), ")" | "]" | "}");

            let mut brk = false;
            if let Some((pi, prole)) = prev {
                let p = &toks[pi];
                let after_close_ok = matches!(t.text.as_str(), ")" | "," | ";" | "." | "]" | "}")
                    || matches!(lower(t).as_str(), "else" | "catch" | "finally");
                if p.kind == Kind::LineComment {
                    brk = true;
                } else if !trailing_comment {
                    if prole == Role::BlockOpen && role != Role::BlockClose {
                        brk = true;
                    }
                    if role == Role::BlockClose && prole != Role::BlockOpen {
                        brk = true;
                    }
                    if p.text == ";" && p.kind == Kind::Punct && self.top_is_block_or_root() {
                        brk = true;
                    }
                    if prole == Role::BlockClose && !after_close_ok {
                        brk = true;
                    }
                    if t.nl_before > 0 {
                        let join = prole == Role::BlockClose
                            && matches!(lower(t).as_str(), "else" | "catch" | "finally");
                        if !join {
                            brk = true;
                        }
                    }
                } else if t.nl_before > 0 {
                    brk = true;
                }
            }

            let level;
            if brk {
                if !self.cur.trim().is_empty() {
                    self.flush();
                } else {
                    self.cur.clear();
                }
                let opener = prev.is_some_and(|(pi, _)| {
                    toks[pi].kind == Kind::Punct
                        && matches!(toks[pi].text.as_str(), "(" | "[" | "{")
                });
                let want_blank = t.nl_before >= 2 && !closer && !opener && !self.lines.is_empty();
                if want_blank && self.lines.last().is_some_and(|l| !l.is_empty()) {
                    self.lines.push(String::new());
                }
                level = self.level_at(i);
                self.cur = INDENT.repeat(level);
            } else {
                level = self.level_at(i);
                if let Some(pr) = prev {
                    if trailing_comment || self.needs_space(i, role, pr) {
                        self.cur.push(' ');
                    }
                }
            }

            // Emit the token text.
            if t.kind == Kind::BlockComment && t.text.contains('\n') {
                let mut parts = t.text.split('\n');
                self.cur.push_str(parts.next().unwrap_or("").trim_end());
                for part in parts {
                    let trimmed = part.trim_start();
                    self.cur.push('\n');
                    if trimmed.starts_with('*') {
                        self.cur.push_str(&INDENT.repeat(level));
                        self.cur.push(' ');
                        self.cur.push_str(trimmed.trim_end());
                    } else {
                        self.cur.push_str(part.trim_end());
                    }
                }
            } else if matches!(t.kind, Kind::LineComment) {
                self.cur.push_str(t.text.trim_end());
            } else {
                self.cur.push_str(&t.text);
            }

            self.roles[i] = role;
            self.update_state(i, role);
            prev = Some((i, role));
        }
        if !self.cur.trim().is_empty() {
            self.flush();
        }
        while self.lines.last().is_some_and(|l| l.is_empty()) {
            self.lines.pop();
        }
        let mut out = self.lines.join("\n");
        out.push('\n');
        out
    }

    fn update_state(&mut self, i: usize, role: Role) {
        let t = &self.toks[i];
        let line = self.lines.len();
        if t.kind == Kind::Word {
            let w = lower(t);
            if w == "function" || w == "class" {
                self.expect_block = Some(self.stack.len());
            }
            let stmt_start = i == 0
                || matches!(self.toks[i - 1].text.as_str(), ";" | "{" | "}")
                    && self.toks[i - 1].kind == Kind::Punct;
            if w == "get" && stmt_start {
                self.in_import = true;
            }
            return;
        }
        if t.kind != Kind::Punct {
            return;
        }
        match t.text.as_str() {
            "(" => self.stack.push(Frame {
                kind: FrameKind::Paren,
                line,
                ternary: 0,
            }),
            "[" => self.stack.push(Frame {
                kind: FrameKind::Bracket,
                line,
                ternary: 0,
            }),
            "{" => {
                let kind = match role {
                    Role::ImportOpen => FrameKind::Import,
                    Role::BlockOpen => FrameKind::Block,
                    _ => FrameKind::Lit,
                };
                if role == Role::BlockOpen {
                    self.expect_block = None;
                }
                self.stack.push(Frame {
                    kind,
                    line,
                    ternary: 0,
                });
            }
            ")" | "]" | "}" => {
                self.stack.pop();
                if self.expect_block.is_some_and(|n| self.stack.len() < n) {
                    self.expect_block = None;
                }
                if t.text == "}" {
                    self.in_import = false;
                }
            }
            "?" => match self.stack.last_mut() {
                Some(f) => f.ternary += 1,
                None => self.root_ternary += 1,
            },
            ":" if role == Role::Normal => match self.stack.last_mut() {
                Some(f) => f.ternary = f.ternary.saturating_sub(1),
                None => self.root_ternary = self.root_ternary.saturating_sub(1),
            },
            ";" => {
                self.in_import = false;
                if self.stack.len() == self.expect_block.unwrap_or(usize::MAX) {
                    self.expect_block = None;
                }
            }
            _ => {}
        }
    }
}

/// Format Pidgin source text (without the token check; see `format_checked`).
pub fn format_source(source: &str) -> String {
    let toks = scan(source);
    Emitter::new(&toks).run()
}

/// Format and verify the result lexes to the same tokens as `source`.
pub fn format_checked(source: &str) -> Result<String, String> {
    let before = token_kinds(source)?;
    let formatted = format_source(source);
    let after = token_kinds(&formatted)
        .map_err(|e| format!("formatting produced invalid code ({e}); file left unchanged"))?;
    if before != after {
        let at = before
            .iter()
            .zip(&after)
            .position(|(a, b)| a != b)
            .unwrap_or(0);
        return Err(format!(
            "formatting would change the program's tokens (near {} vs {}); file left unchanged",
            before.get(at).map_or("end", |s| s.as_str()),
            after.get(at).map_or("end", |s| s.as_str())
        ));
    }
    Ok(formatted)
}

fn token_kinds(source: &str) -> Result<Vec<String>, String> {
    let tokens = crate::lexer::Lexer::new(source).tokenize()?;
    Ok(tokens
        .iter()
        // Line breaks are layout, not meaning (the parser skips them).
        .filter(|t| t.token != crate::token::Token::Newline)
        .map(|t| format!("{:?}", t.token))
        .collect())
}

/// `.pg` files under `paths` (files, or directories searched recursively, skipping
/// `target`, `node_modules` and hidden directories).
pub fn collect_pg_files(paths: &[String]) -> Result<Vec<PathBuf>, String> {
    let mut files = Vec::new();
    let roots: Vec<PathBuf> = if paths.is_empty() {
        vec![PathBuf::from(".")]
    } else {
        paths.iter().map(PathBuf::from).collect()
    };
    for root in roots {
        if root.is_file() {
            files.push(root);
        } else if root.is_dir() {
            walk(&root, &mut files);
        } else {
            return Err(format!("{}: no such file or directory", root.display()));
        }
    }
    files.sort();
    Ok(files)
}

fn walk(dir: &Path, files: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let name = entry.file_name().to_string_lossy().to_string();
        if path.is_dir() {
            if !name.starts_with('.') && name != "target" && name != "node_modules" {
                walk(&path, files);
            }
        } else if path.extension().is_some_and(|e| e == "pg") {
            files.push(path);
        }
    }
}

/// `pidgin fmt [--check] [paths...]`. Returns the process exit code.
pub fn run(args: &[String]) -> i32 {
    let check = args.iter().any(|a| a == "--check");
    let paths: Vec<String> = args.iter().filter(|a| *a != "--check").cloned().collect();
    let files = match collect_pg_files(&paths) {
        Ok(files) => files,
        Err(e) => {
            eprintln!("Error: {e}");
            return 2;
        }
    };

    let (mut changed, mut failed) = (0, 0);
    for file in &files {
        let source = match std::fs::read_to_string(file) {
            Ok(source) => source,
            Err(e) => {
                eprintln!("{}: {e}", file.display());
                failed += 1;
                continue;
            }
        };
        match format_checked(&source) {
            Ok(formatted) if formatted == source => {}
            Ok(formatted) => {
                changed += 1;
                if check {
                    println!("Would reformat {}", file.display());
                } else if let Err(e) = std::fs::write(file, formatted) {
                    eprintln!("{}: {e}", file.display());
                    failed += 1;
                } else {
                    println!("Formatted {}", file.display());
                }
            }
            Err(e) => {
                eprintln!("{}: {e}", file.display());
                failed += 1;
            }
        }
    }

    let verb = if check {
        "would be reformatted"
    } else {
        "reformatted"
    };
    println!(
        "{} file(s) checked, {changed} {verb}{}",
        files.len(),
        if failed > 0 {
            format!(", {failed} skipped (errors above)")
        } else {
            String::new()
        }
    );
    if failed > 0 || (check && changed > 0) {
        1
    } else {
        0
    }
}

#[cfg(test)]
mod tests {
    use super::{format_checked, format_source};

    fn fmt(src: &str) -> String {
        format_checked(src).unwrap()
    }

    #[test]
    fn normalises_spacing_and_splits_statements() {
        let src = "let   x=1+2;\nfunction  add(a:Integer,b:Integer):Integer{\nreturn a+b;}\nif(x>1){printLn \"big\";}else{\nprintLn \"small\";\n}\nfor(i in xs){printLn i;}\n";
        let expected = "let x = 1 + 2;\nfunction add(a: Integer, b: Integer): Integer {\n    return a + b;\n}\nif (x > 1) {\n    printLn \"big\";\n} else {\n    printLn \"small\";\n}\nfor (i in xs) {\n    printLn i;\n}\n";
        assert_eq!(fmt(src), expected);
    }

    #[test]
    fn literals_unary_ternary_and_generics() {
        let src = "let o = {name:\"Bo\",age:3};\nlet n = -x + !y;\nlet t = a>1?b:c;\nfunction f(xs:list<Integer>):Integer{return 1;}\nlet l = {1,2,3};\n";
        let expected = "let o = {name: \"Bo\", age: 3};\nlet n = -x + !y;\nlet t = a > 1 ? b : c;\nfunction f(xs: list<Integer>): Integer {\n    return 1;\n}\nlet l = {1, 2, 3};\n";
        assert_eq!(fmt(src), expected);
    }

    #[test]
    fn lambdas_imports_and_calls() {
        let src = "get {sqrt,PI} from math;\nlet d = nums.map(function(n:Integer){return n*2;});\nprintLn \"x\",foo( 1 , 2 );\n";
        let expected = "get { sqrt, PI } from math;\nlet d = nums.map(function(n: Integer) {\n    return n * 2;\n});\nprintLn \"x\", foo(1, 2);\n";
        assert_eq!(fmt(src), expected);
    }

    #[test]
    fn keeps_comments_and_string_contents() {
        let src = "let s = `line one\n   keep   this\nend`;\n/* block\n    comment { */\n// { not a brace\nlet t = \"{ ( [\";   # trailing\nlet u = 1; // note\n";
        let out = fmt(src);
        assert!(out.contains("   keep   this"));
        assert!(out.contains("// { not a brace"));
        assert!(out.contains("let t = \"{ ( [\"; # trailing"));
        assert!(out.contains("let u = 1; // note"));
        assert!(!out.contains("    let t")); // brackets in strings don't indent
    }

    #[test]
    fn collapses_blank_lines_and_is_stable() {
        let src = "\n\nlet a = 1;   \n\n\n\nclass A {\nfunction m() {\nreturn {1,\n2};\n}\n}\n\n\n";
        let once = fmt(src);
        assert_eq!(
            once,
            "let a = 1;\n\nclass A {\n    function m() {\n        return {1,\n            2};\n    }\n}\n"
        );
        assert_eq!(format_source(&once), once);
    }

    #[test]
    fn for_loop_semicolons_stay_on_one_line() {
        assert_eq!(
            fmt("for(let i=0;i<3;i+=1){printLn i;}\n"),
            "for (let i = 0; i < 3; i += 1) {\n    printLn i;\n}\n"
        );
    }
}
