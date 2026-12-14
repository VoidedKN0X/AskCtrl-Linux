// SPDX-License-Identifier: GPL-3.0-only
//! Syntax colours for code blocks: a small tokenizer per language family (keywords, strings,
//! comments, numbers, types, function names), written out as Pango markup. Good enough to read
//! code on a phone, without a grammar engine.

use crate::md::escape;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tok {
    Plain,
    Keyword,
    Str,
    Comment,
    Number,
    Type,
    Func,
    Tag,
}

struct Lang {
    line_comments: &'static [&'static str],
    block_comment: Option<(&'static str, &'static str)>,
    keywords: &'static [&'static str],
    /// Strings in ' too (not Rust lifetimes or C chars, which are short anyway).
    single_quotes: bool,
    backticks: bool,
    triple_quotes: bool,
    case_insensitive: bool,
}

const C_LIKE: &[&str] = &[
    "if", "else", "for", "while", "do", "return", "break", "continue", "switch", "case", "default", "struct", "enum", "union", "typedef",
    "const", "static", "void", "int", "char", "float", "double", "long", "short", "unsigned", "signed", "bool", "true", "false", "null",
    "nullptr", "class", "public", "private", "protected", "new", "delete", "this", "virtual", "override", "template", "typename",
    "namespace", "using", "include", "define", "auto", "extern", "inline", "sizeof", "goto", "try", "catch", "throw", "import", "package",
    "interface", "extends", "implements", "final", "abstract", "synchronized", "volatile", "instanceof", "super", "var", "let", "function",
    "async", "await", "yield", "of", "in", "typeof", "export", "from", "as", "undefined", "type", "readonly", "declare", "keyof",
    "func", "go", "chan", "defer", "select", "map", "range", "fallthrough", "val", "fun", "when", "object", "is", "companion", "data",
    "sealed", "open", "lateinit", "guard", "struct", "protocol", "extension", "self", "Self", "init", "deinit", "where", "throws",
    "fn", "mut", "pub", "crate", "mod", "use", "impl", "trait", "match", "loop", "move", "ref", "unsafe", "dyn", "None", "Some", "Ok", "Err",
    "string", "object", "foreach", "lock", "base", "out", "params", "get", "set", "echo", "require", "endif", "elif",
];

const PYTHON: &[&str] = &[
    "def", "class", "if", "elif", "else", "for", "while", "return", "import", "from", "as", "with", "try", "except", "finally", "raise",
    "pass", "break", "continue", "lambda", "yield", "global", "nonlocal", "in", "is", "not", "and", "or", "None", "True", "False", "async",
    "await", "assert", "del", "match", "case", "self", "print",
];

const RUBY: &[&str] = &["def", "end", "class", "module", "if", "elsif", "else", "unless", "while", "until", "for", "in", "do", "return", "yield", "begin", "rescue", "ensure", "raise", "nil", "true", "false", "self", "require", "attr_accessor", "puts", "then", "case", "when", "and", "or", "not"];

const SHELL: &[&str] = &[
    "if", "then", "else", "elif", "fi", "for", "while", "until", "do", "done", "case", "esac", "in", "function", "return", "exit", "export",
    "local", "readonly", "echo", "printf", "cd", "set", "unset", "source", "alias", "sudo", "apk", "apt", "git", "cargo", "grep", "sed",
    "awk", "cat", "ls", "rm", "mkdir", "cp", "mv", "chmod", "true", "false", "shift", "test",
];

const SQL: &[&str] = &[
    "select", "from", "where", "and", "or", "not", "insert", "into", "values", "update", "set", "delete", "create", "table", "drop", "alter",
    "index", "join", "left", "right", "inner", "outer", "on", "group", "by", "order", "having", "limit", "offset", "as", "distinct", "union",
    "all", "null", "is", "in", "like", "between", "primary", "key", "foreign", "references", "default", "unique", "count", "sum", "avg",
    "case", "when", "then", "else", "end", "with", "returning", "integer", "text", "varchar", "boolean", "begin", "commit", "exists",
];

const DATA: &[&str] = &["true", "false", "null", "yes", "no", "on", "off"];
const CSS: &[&str] = &["important", "inherit", "initial", "none", "auto", "solid", "flex", "grid", "block", "inline", "absolute", "relative", "px", "em", "rem"];

fn lang(name: &str) -> (Lang, bool) {
    let n = name.to_ascii_lowercase();
    let c_like = |kw| Lang { line_comments: &["//"], block_comment: Some(("/*", "*/")), keywords: kw, single_quotes: true, backticks: false, triple_quotes: false, case_insensitive: false };
    match n.as_str() {
        "py" | "python" | "python3" => (Lang { line_comments: &["#"], block_comment: None, keywords: PYTHON, single_quotes: true, backticks: false, triple_quotes: true, case_insensitive: false }, false),
        "rb" | "ruby" => (Lang { line_comments: &["#"], block_comment: None, keywords: RUBY, single_quotes: true, backticks: false, triple_quotes: false, case_insensitive: false }, false),
        "sh" | "bash" | "shell" | "zsh" | "console" | "fish" | "ash" | "dockerfile" | "makefile" | "make" => (Lang { line_comments: &["#"], block_comment: None, keywords: SHELL, single_quotes: true, backticks: false, triple_quotes: false, case_insensitive: false }, false),
        "sql" | "sqlite" | "postgres" | "postgresql" | "mysql" => (Lang { line_comments: &["--"], block_comment: Some(("/*", "*/")), keywords: SQL, single_quotes: true, backticks: false, triple_quotes: false, case_insensitive: true }, false),
        "json" | "jsonc" | "json5" => (Lang { line_comments: &["//"], block_comment: None, keywords: DATA, single_quotes: false, backticks: false, triple_quotes: false, case_insensitive: false }, false),
        "yaml" | "yml" | "toml" | "ini" | "conf" | "properties" | "env" => (Lang { line_comments: &["#", ";"], block_comment: None, keywords: DATA, single_quotes: true, backticks: false, triple_quotes: false, case_insensitive: false }, false),
        "css" | "scss" | "less" => (Lang { line_comments: &["//"], block_comment: Some(("/*", "*/")), keywords: CSS, single_quotes: true, backticks: false, triple_quotes: false, case_insensitive: false }, false),
        "html" | "xml" | "svg" | "vue" | "xhtml" | "plist" => (Lang { line_comments: &[], block_comment: Some(("<!--", "-->")), keywords: &[], single_quotes: true, backticks: false, triple_quotes: false, case_insensitive: false }, true),
        "lua" => (Lang { line_comments: &["--"], block_comment: None, keywords: &["local", "function", "end", "if", "then", "else", "elseif", "for", "while", "do", "return", "nil", "true", "false", "and", "or", "not", "in", "repeat", "until"], single_quotes: true, backticks: false, triple_quotes: false, case_insensitive: false }, false),
        "js" | "javascript" | "ts" | "typescript" | "jsx" | "tsx" | "mjs" => (Lang { backticks: true, ..c_like(C_LIKE) }, false),
        "rust" | "rs" => (Lang { single_quotes: false, ..c_like(C_LIKE) }, false),
        "" | "text" | "txt" | "plain" | "plaintext" | "markdown" | "md" | "output" | "log" => (Lang { line_comments: &[], block_comment: None, keywords: &[], single_quotes: false, backticks: false, triple_quotes: false, case_insensitive: false }, false),
        _ => (c_like(C_LIKE), false),
    }
}

fn starts(c: &[char], i: usize, s: &str) -> bool {
    let mut k = i;
    for ch in s.chars() {
        if c.get(k) != Some(&ch) {
            return false;
        }
        k += 1;
    }
    true
}

/// The code as (kind, text) pieces.
pub fn tokens(code: &str, language: &str) -> Vec<(Tok, String)> {
    let (l, markup) = lang(language);
    let c: Vec<char> = code.chars().collect();
    let mut out: Vec<(Tok, String)> = vec![];
    let mut push = |t: Tok, s: String| {
        if let Some(last) = out.last_mut() {
            if last.0 == t {
                last.1.push_str(&s);
                return;
            }
        }
        out.push((t, s));
    };
    let mut i = 0;
    while i < c.len() {
        let ch = c[i];
        // Comments.
        if let Some((open, close)) = l.block_comment {
            if starts(&c, i, open) {
                let end = (i + open.len()..c.len()).find(|&k| starts(&c, k, close)).map(|k| k + close.chars().count()).unwrap_or(c.len());
                push(Tok::Comment, c[i..end].iter().collect());
                i = end;
                continue;
            }
        }
        if let Some(lc) = l.line_comments.iter().find(|lc| starts(&c, i, lc)) {
            // "#" in shell only at a word start ("a#b" isn't a comment); "//" after ":" is a URL.
            let ok = !(lc == &"#" && i > 0 && !c[i - 1].is_whitespace()) && !(lc == &"//" && i > 0 && c[i - 1] == ':');
            if ok {
                let end = c[i..].iter().position(|x| *x == '\n').map(|p| p + i).unwrap_or(c.len());
                push(Tok::Comment, c[i..end].iter().collect());
                i = end;
                continue;
            }
        }
        // Markup tags.
        if markup && ch == '<' {
            let end = c[i..].iter().position(|x| *x == '>').map(|p| p + i + 1).unwrap_or(c.len());
            push(Tok::Tag, c[i..end].iter().collect());
            i = end;
            continue;
        }
        // Strings.
        if l.triple_quotes && (starts(&c, i, "\"\"\"") || starts(&c, i, "'''")) {
            let q: String = c[i..i + 3].iter().collect();
            let end = (i + 3..c.len()).find(|&k| starts(&c, k, &q)).map(|k| k + 3).unwrap_or(c.len());
            push(Tok::Str, c[i..end].iter().collect());
            i = end;
            continue;
        }
        if ch == '"' || (ch == '\'' && l.single_quotes) || (ch == '`' && l.backticks) {
            let mut k = i + 1;
            while k < c.len() && c[k] != ch {
                if c[k] == '\\' {
                    k += 1;
                }
                if c[k.min(c.len() - 1)] == '\n' && ch != '`' {
                    break;
                }
                k += 1;
            }
            let end = (k + 1).min(c.len());
            push(Tok::Str, c[i..end].iter().collect());
            i = end;
            continue;
        }
        // Numbers.
        if ch.is_ascii_digit() && (i == 0 || !(c[i - 1].is_alphanumeric() || c[i - 1] == '_')) {
            let mut k = i;
            while k < c.len() && (c[k].is_ascii_alphanumeric() || c[k] == '.' || c[k] == '_') {
                k += 1;
            }
            push(Tok::Number, c[i..k].iter().collect());
            i = k;
            continue;
        }
        // Words.
        if ch.is_alphabetic() || ch == '_' || ch == '$' || ch == '@' {
            let mut k = i + 1;
            while k < c.len() && (c[k].is_alphanumeric() || c[k] == '_' || (c[k] == '-' && markup)) {
                k += 1;
            }
            let w: String = c[i..k].iter().collect();
            let is_kw = if l.case_insensitive { l.keywords.contains(&w.to_ascii_lowercase().as_str()) } else { l.keywords.contains(&w.as_str()) };
            let next = c[k..].iter().find(|x| **x != ' ').copied();
            let t = if is_kw {
                Tok::Keyword
            } else if next == Some('(') || (next == Some('!') && language.starts_with("r")) {
                Tok::Func
            } else if w.chars().next().is_some_and(|x| x.is_uppercase()) && w.chars().any(|x| x.is_lowercase()) {
                Tok::Type
            } else {
                Tok::Plain
            };
            push(t, w);
            i = k;
            continue;
        }
        push(Tok::Plain, ch.to_string());
        i += 1;
    }
    out
}

/// The palette for code (dark or light).
pub fn colour(t: Tok, dark: bool) -> Option<&'static str> {
    Some(match (t, dark) {
        (Tok::Plain, _) => return None,
        (Tok::Keyword, true) => "#C4A7E7",
        (Tok::Keyword, false) => "#7C3AED",
        (Tok::Str, true) => "#A6D189",
        (Tok::Str, false) => "#2F7D32",
        (Tok::Comment, true) => "#8C8A86",
        (Tok::Comment, false) => "#7A7671",
        (Tok::Number, true) => "#F5A97F",
        (Tok::Number, false) => "#B4530B",
        (Tok::Type, true) => "#8BD5CA",
        (Tok::Type, false) => "#0E7490",
        (Tok::Func, true) => "#8AADF4",
        (Tok::Func, false) => "#1D4ED8",
        (Tok::Tag, true) => "#EE99A0",
        (Tok::Tag, false) => "#B91C1C",
    })
}

/// Pango markup for the code, coloured.
pub fn markup(code: &str, language: &str, dark: bool) -> String {
    let mut s = String::with_capacity(code.len() * 2);
    for (t, text) in tokens(code, language) {
        match colour(t, dark) {
            Some(col) if t == Tok::Comment => s.push_str(&format!("<span foreground=\"{col}\"><i>{}</i></span>", escape(&text))),
            Some(col) => s.push_str(&format!("<span foreground=\"{col}\">{}</span>", escape(&text))),
            None => s.push_str(&escape(&text)),
        }
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rust_tokens() {
        let t = tokens("fn main() { let x = \"hi\"; // note\n println!(\"{}\", 42); }", "rust");
        assert!(t.contains(&(Tok::Keyword, "fn".into())));
        assert!(t.contains(&(Tok::Func, "main".into())));
        assert!(t.contains(&(Tok::Str, "\"hi\"".into())));
        assert!(t.contains(&(Tok::Comment, "// note".into())));
        assert!(t.contains(&(Tok::Number, "42".into())));
        // Every character is kept.
        let joined: String = t.iter().map(|(_, s)| s.as_str()).collect();
        assert_eq!(joined, "fn main() { let x = \"hi\"; // note\n println!(\"{}\", 42); }");
    }

    #[test]
    fn python_and_markup() {
        let t = tokens("def f(a):\n    return 'x'  # done\n", "python");
        assert!(t.contains(&(Tok::Keyword, "def".into())));
        assert!(t.contains(&(Tok::Comment, "# done".into())));
        let m = markup("<a href=\"x\">&</a>", "html", true);
        assert!(m.contains("&lt;a href=&quot;x&quot;&gt;"));
        assert!(m.contains("&amp;"));
        let t = tokens("SELECT id FROM t -- all", "sql");
        assert!(t.contains(&(Tok::Keyword, "SELECT".into())));
        assert!(t.contains(&(Tok::Comment, "-- all".into())));
    }
}
