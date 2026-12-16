// SPDX-License-Identifier: GPL-3.0-only
//! Markdown as the models write it: headings, paragraphs, bullet, numbered and task lists (nested),
//! quotes, fenced code, tables, rules and TeX maths. [parse] gives the blocks; [inline] turns a
//! block's text into Pango markup (bold, italic, strike, code, links, inline maths).
//! Partial input (while an answer streams in) always parses: an open code fence runs to the end.

use crate::latex;

#[derive(Clone, Debug, PartialEq)]
pub enum Align {
    Left,
    Center,
    Right,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Item {
    /// A task list item: Some(done).
    pub task: Option<bool>,
    pub blocks: Vec<Block>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Block {
    Heading(u8, String),
    Para(String),
    Code { lang: String, text: String, closed: bool },
    List { ordered: bool, start: u64, items: Vec<Item> },
    Quote(Vec<Block>),
    Table { head: Vec<String>, align: Vec<Align>, rows: Vec<Vec<String>> },
    Rule,
    /// Display maths: the TeX source.
    Math(String),
}

fn indent_of(l: &str) -> usize {
    let mut n = 0;
    for c in l.chars() {
        match c {
            ' ' => n += 1,
            '\t' => n += 4,
            _ => break,
        }
    }
    n
}

fn fence(l: &str) -> Option<(char, usize, String)> {
    let t = l.trim_start();
    if indent_of(l) > 3 {
        return None;
    }
    let c = t.chars().next()?;
    if c != '`' && c != '~' {
        return None;
    }
    let n = t.chars().take_while(|x| *x == c).count();
    if n < 3 {
        return None;
    }
    let info = t[n..].trim().to_string();
    if c == '`' && info.contains('`') {
        return None;
    }
    Some((c, n, info.split_whitespace().next().unwrap_or("").to_string()))
}

fn heading(l: &str) -> Option<(u8, String)> {
    if indent_of(l) > 3 {
        return None;
    }
    let t = l.trim_start();
    let n = t.chars().take_while(|c| *c == '#').count();
    if !(1..=6).contains(&n) {
        return None;
    }
    let rest = &t[n..];
    if !rest.is_empty() && !rest.starts_with(' ') && !rest.starts_with('\t') {
        return None;
    }
    let text = rest.trim().trim_end_matches('#').trim_end().to_string();
    Some((n as u8, text))
}

fn is_rule(l: &str) -> bool {
    let t: String = l.chars().filter(|c| !c.is_whitespace()).collect();
    indent_of(l) <= 3 && t.len() >= 3 && (t.chars().all(|c| c == '-') || t.chars().all(|c| c == '*') || t.chars().all(|c| c == '_'))
}

/// A list marker: (ordered, number, indent of the content).
fn list_marker(l: &str) -> Option<(bool, u64, usize)> {
    let ind = indent_of(l);
    let t = l.trim_start();
    let mut chars = t.char_indices();
    let (_, c) = chars.next()?;
    if matches!(c, '-' | '*' | '+') {
        let rest = &t[1..];
        if rest.is_empty() {
            return Some((false, 0, ind + 2));
        }
        if rest.starts_with(' ') || rest.starts_with('\t') {
            let sp = rest.chars().take_while(|c| *c == ' ').count().clamp(1, 4);
            return Some((false, 0, ind + 1 + sp));
        }
        return None;
    }
    let digits = t.chars().take_while(|c| c.is_ascii_digit()).count();
    if (1..=9).contains(&digits) {
        let after = &t[digits..];
        if after.starts_with('.') || after.starts_with(')') {
            let rest = &after[1..];
            if rest.is_empty() || rest.starts_with(' ') {
                let sp = rest.chars().take_while(|c| *c == ' ').count().clamp(1, 4);
                return Some((true, t[..digits].parse().unwrap_or(1), ind + digits + 1 + sp));
            }
        }
    }
    None
}

fn table_cells(l: &str) -> Vec<String> {
    let t = l.trim();
    let t = t.strip_prefix('|').unwrap_or(t);
    let t = t.strip_suffix('|').unwrap_or(t);
    let mut cells = vec![];
    let mut cur = String::new();
    let mut code = false;
    let mut chars = t.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '\\' if chars.peek() == Some(&'|') => {
                cur.push('|');
                chars.next();
            }
            '`' => {
                code = !code;
                cur.push(c);
            }
            '|' if !code => cells.push(std::mem::take(&mut cur).trim().to_string()),
            _ => cur.push(c),
        }
    }
    cells.push(cur.trim().to_string());
    cells
}

fn table_sep(l: &str) -> Option<Vec<Align>> {
    if !l.contains('-') {
        return None;
    }
    let cells = table_cells(l);
    let mut out = vec![];
    for c in cells {
        let c = c.trim();
        if c.is_empty() || !c.chars().all(|x| matches!(x, '-' | ':' | ' ')) || !c.contains('-') {
            return None;
        }
        out.push(match (c.starts_with(':'), c.ends_with(':')) {
            (true, true) => Align::Center,
            (false, true) => Align::Right,
            _ => Align::Left,
        });
    }
    Some(out)
}

fn math_open(l: &str) -> Option<&'static str> {
    let t = l.trim();
    if t.starts_with("$$") {
        Some("$$")
    } else if t.starts_with("\\[") {
        Some("\\]")
    } else {
        None
    }
}

/// Starts a new block (ends a paragraph).
fn interrupts(l: &str) -> bool {
    heading(l).is_some() || fence(l).is_some() || is_rule(l) || l.trim_start().starts_with('>') || math_open(l).is_some() || list_marker(l).is_some_and(|(_, _, _)| !l.trim().chars().all(|c| matches!(c, '-' | '*' | '+')))
}

pub fn parse(src: &str) -> Vec<Block> {
    let lines: Vec<&str> = src.lines().collect();
    parse_lines(&lines)
}

fn parse_lines(lines: &[&str]) -> Vec<Block> {
    let mut out = vec![];
    let mut i = 0;
    while i < lines.len() {
        let l = lines[i];
        if l.trim().is_empty() {
            i += 1;
            continue;
        }
        // Fenced code.
        if let Some((c, n, lang)) = fence(l) {
            let ind = indent_of(l);
            let mut text = vec![];
            let mut closed = false;
            i += 1;
            while i < lines.len() {
                if let Some((c2, n2, info)) = fence(lines[i]) {
                    if c2 == c && n2 >= n && info.is_empty() {
                        closed = true;
                        i += 1;
                        break;
                    }
                }
                let raw = lines[i];
                let strip = indent_of(raw).min(ind);
                text.push(raw.chars().skip(strip).collect::<String>());
                i += 1;
            }
            out.push(Block::Code { lang, text: text.join("\n"), closed });
            continue;
        }
        // Display maths.
        if let Some(close) = math_open(l) {
            let t = l.trim();
            let open_len = 2;
            let first = &t[open_len..];
            if let Some(end) = first.find(close) {
                out.push(Block::Math(first[..end].trim().to_string()));
                i += 1;
                continue;
            }
            let mut body = vec![first.to_string()];
            i += 1;
            while i < lines.len() {
                if let Some(end) = lines[i].find(close) {
                    body.push(lines[i][..end].to_string());
                    i += 1;
                    break;
                }
                body.push(lines[i].to_string());
                i += 1;
            }
            out.push(Block::Math(body.join("\n").trim().to_string()));
            continue;
        }
        if let Some((n, text)) = heading(l) {
            out.push(Block::Heading(n, text));
            i += 1;
            continue;
        }
        if is_rule(l) {
            out.push(Block::Rule);
            i += 1;
            continue;
        }
        if l.trim_start().starts_with('>') {
            let mut inner = vec![];
            while i < lines.len() && !lines[i].trim().is_empty() {
                let t = lines[i].trim_start();
                if let Some(rest) = t.strip_prefix('>') {
                    inner.push(rest.strip_prefix(' ').unwrap_or(rest).to_string());
                } else if interrupts(lines[i]) {
                    break;
                } else {
                    inner.push(t.to_string());
                }
                i += 1;
            }
            let refs: Vec<&str> = inner.iter().map(|s| s.as_str()).collect();
            out.push(Block::Quote(parse_lines(&refs)));
            continue;
        }
        // Tables: a header row, then the separator.
        if l.contains('|') && i + 1 < lines.len() {
            if let Some(align) = table_sep(lines[i + 1]) {
                let head = table_cells(l);
                if head.len() == align.len() || (head.len() > 1 && align.len() > 1) {
                    let mut rows = vec![];
                    i += 2;
                    while i < lines.len() && lines[i].contains('|') && !lines[i].trim().is_empty() {
                        let mut r = table_cells(lines[i]);
                        r.resize(head.len(), String::new());
                        rows.push(r);
                        i += 1;
                    }
                    let mut align = align;
                    align.resize(head.len(), Align::Left);
                    out.push(Block::Table { head, align, rows });
                    continue;
                }
            }
        }
        if let Some((ordered, start, _)) = list_marker(l) {
            let base = indent_of(l);
            let mut items = vec![];
            while i < lines.len() {
                let Some((o2, _, content)) = list_marker(lines[i]) else { break };
                if o2 != ordered || indent_of(lines[i]) != base {
                    break;
                }
                // The item's first line, then its continuation lines.
                let first: String = lines[i].chars().skip(content.min(lines[i].len())).collect();
                let mut body: Vec<String> = vec![first];
                i += 1;
                while i < lines.len() {
                    let x = lines[i];
                    if x.trim().is_empty() {
                        // A blank line continues the item only when indented content follows.
                        let next = lines[i + 1..].iter().find(|y| !y.trim().is_empty());
                        match next {
                            Some(y) if indent_of(y) >= content => {
                                body.push(String::new());
                                i += 1;
                                continue;
                            }
                            _ => break,
                        }
                    }
                    let ind = indent_of(x);
                    if ind >= content {
                        body.push(x.chars().skip(content).collect());
                    } else if list_marker(x).is_some() || interrupts(x) {
                        break;
                    } else if ind > base || !body.last().is_some_and(|b| b.is_empty()) {
                        // A lazy continuation of the paragraph.
                        body.push(x.trim_start().to_string());
                    } else {
                        break;
                    }
                    i += 1;
                }
                let mut task = None;
                if let Some(first) = body.first_mut() {
                    for (mark, done) in [("[ ] ", false), ("[x] ", true), ("[X] ", true)] {
                        if let Some(rest) = first.strip_prefix(mark) {
                            task = Some(done);
                            *first = rest.to_string();
                        }
                    }
                }
                let refs: Vec<&str> = body.iter().map(|s| s.as_str()).collect();
                items.push(Item { task, blocks: parse_lines(&refs) });
                // Blank lines between items of the same list.
                let mut j = i;
                while j < lines.len() && lines[j].trim().is_empty() {
                    j += 1;
                }
                if j < lines.len() && j > i && list_marker(lines[j]).is_some_and(|(o, _, _)| o == ordered) && indent_of(lines[j]) == base {
                    i = j;
                }
            }
            out.push(Block::List { ordered, start, items });
            continue;
        }
        // A paragraph.
        let mut text = vec![l.trim_start()];
        i += 1;
        while i < lines.len() && !lines[i].trim().is_empty() && !interrupts(lines[i]) {
            if lines[i].contains('|') && i + 1 < lines.len() && table_sep(lines[i + 1]).is_some() {
                break;
            }
            text.push(lines[i].trim_start());
            i += 1;
        }
        // "Title\n===" (setext headings).
        if text.len() >= 2 {
            let last = text[text.len() - 1].trim();
            if !last.is_empty() && (last.chars().all(|c| c == '=')) {
                let t = text[..text.len() - 1].join(" ");
                out.push(Block::Heading(1, t));
                continue;
            }
        }
        out.push(Block::Para(text.join("\n")));
    }
    out
}

// ---------------------------------------------------------------- inline

/// Colours for the inline pieces (from the theme).
#[derive(Clone, Debug)]
pub struct Style {
    pub code_bg: String,
    pub code_fg: String,
    pub link: String,
}

impl Default for Style {
    fn default() -> Self {
        Self { code_bg: "#26262B".into(), code_fg: "#E7E5E4".into(), link: "#D6D3D1".into() }
    }
}

pub fn escape(s: &str) -> String {
    let mut o = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '&' => o.push_str("&amp;"),
            '<' => o.push_str("&lt;"),
            '>' => o.push_str("&gt;"),
            '"' => o.push_str("&quot;"),
            '\'' => o.push_str("&#39;"),
            _ => o.push(c),
        }
    }
    o
}

fn find_seq(c: &[char], from: usize, pat: &[char]) -> Option<usize> {
    if pat.is_empty() || c.len() < pat.len() {
        return None;
    }
    (from..=c.len() - pat.len()).find(|&i| c[i..i + pat.len()] == *pat)
}

/// The closing delimiter of an emphasis run, skipping code spans.
fn find_close(c: &[char], from: usize, pat: &[char]) -> Option<usize> {
    let mut i = from;
    while i + pat.len() <= c.len() {
        if c[i] == '\\' {
            i += 2;
            continue;
        }
        if c[i] == '`' {
            let n = c[i..].iter().take_while(|x| **x == '`').count();
            let tick: Vec<char> = vec!['`'; n];
            match find_seq(c, i + n, &tick) {
                Some(e) => {
                    i = e + n;
                    continue;
                }
                None => return None,
            }
        }
        if c[i..i + pat.len()] == *pat && i > from && !c[i - 1].is_whitespace() {
            // "**" must not be part of a longer run for single "*".
            if pat.len() == 1 && (c.get(i + 1) == Some(&pat[0])) {
                i += 2;
                continue;
            }
            return Some(i);
        }
        i += 1;
    }
    None
}

fn is_url_char(c: char) -> bool {
    !c.is_whitespace() && !matches!(c, '<' | '>' | '"' | '`')
}

/// Pango markup for one block's text.
pub fn inline(s: &str, st: &Style) -> String {
    let c: Vec<char> = s.chars().collect();
    let mut out = String::new();
    inl(&c, st, &mut out);
    out
}

fn inl(c: &[char], st: &Style, out: &mut String) {
    let mut i = 0;
    let mut text = String::new();
    let flush = |text: &mut String, out: &mut String| {
        if !text.is_empty() {
            out.push_str(&escape(text));
            text.clear();
        }
    };
    while i < c.len() {
        let ch = c[i];
        // Escapes.
        if ch == '\\' && i + 1 < c.len() && c[i + 1].is_ascii_punctuation() {
            // \( … \) inline maths.
            if c[i + 1] == '(' {
                if let Some(e) = find_seq(c, i + 2, &['\\', ')']) {
                    flush(&mut text, out);
                    let src: String = c[i + 2..e].iter().collect();
                    out.push_str(&format!("<i>{}</i>", escape(&latex::render(&src))));
                    i = e + 2;
                    continue;
                }
            }
            text.push(c[i + 1]);
            i += 2;
            continue;
        }
        // Code spans.
        if ch == '`' {
            let n = c[i..].iter().take_while(|x| **x == '`').count();
            let tick: Vec<char> = vec!['`'; n];
            if let Some(e) = find_seq(c, i + n, &tick) {
                flush(&mut text, out);
                let code: String = c[i + n..e].iter().collect();
                let code = if code.starts_with(' ') && code.ends_with(' ') && code.trim() != "" { code[1..code.len() - 1].to_string() } else { code };
                out.push_str(&format!("<span font_family=\"monospace\" background=\"{}\" foreground=\"{}\">\u{2009}{}\u{2009}</span>", st.code_bg, st.code_fg, escape(&code)));
                i = e + n;
                continue;
            }
            text.push_str(&"`".repeat(n));
            i += n;
            continue;
        }
        // Inline maths: $x$.
        if ch == '$' {
            if let Some((src, next)) = dollar_math(c, i) {
                flush(&mut text, out);
                out.push_str(&format!("<i>{}</i>", escape(&latex::render(&src))));
                i = next;
                continue;
            }
        }
        // Links and images: [text](url), ![alt](url).
        if ch == '[' || (ch == '!' && c.get(i + 1) == Some(&'[')) {
            let start = if ch == '!' { i + 1 } else { i };
            let mut depth = 0;
            let mut close = None;
            for (k, x) in c.iter().enumerate().skip(start) {
                match x {
                    '[' => depth += 1,
                    ']' => {
                        depth -= 1;
                        if depth == 0 {
                            close = Some(k);
                            break;
                        }
                    }
                    _ => {}
                }
            }
            if let Some(cl) = close {
                if c.get(cl + 1) == Some(&'(') {
                    if let Some(pe) = c[cl + 2..].iter().position(|x| *x == ')').map(|p| p + cl + 2) {
                        let url: String = c[cl + 2..pe].iter().collect();
                        let url = url.split_whitespace().next().unwrap_or("").trim_matches(['<', '>']).to_string();
                        flush(&mut text, out);
                        let mut inner = String::new();
                        inl(&c[start + 1..cl], st, &mut inner);
                        if url.starts_with("http://") || url.starts_with("https://") || url.starts_with("mailto:") {
                            out.push_str(&format!("<a href=\"{}\">{}</a>", escape(&url), if inner.is_empty() { escape(&url) } else { inner }));
                        } else {
                            out.push_str(&inner);
                        }
                        i = pe + 1;
                        continue;
                    }
                }
            }
        }
        // Autolinks <https://…> and bare URLs.
        if ch == '<' {
            if let Some(e) = c[i..].iter().position(|x| *x == '>').map(|p| p + i) {
                let inner: String = c[i + 1..e].iter().collect();
                if inner.starts_with("http://") || inner.starts_with("https://") {
                    flush(&mut text, out);
                    out.push_str(&format!("<a href=\"{0}\">{0}</a>", escape(&inner)));
                    i = e + 1;
                    continue;
                }
                if matches!(inner.as_str(), "br" | "br/" | "br /") {
                    text.push('\n');
                    i = e + 1;
                    continue;
                }
            }
        }
        if ch == 'h' && (i == 0 || !c[i - 1].is_alphanumeric()) {
            let rest: String = c[i..c.len().min(i + 8)].iter().collect();
            if rest.starts_with("https://") || rest.starts_with("http://") {
                let mut e = i;
                while e < c.len() && is_url_char(c[e]) {
                    e += 1;
                }
                while e > i && matches!(c[e - 1], '.' | ',' | ')' | ';' | ':' | '!' | '?' | '\'') {
                    e -= 1;
                }
                let url: String = c[i..e].iter().collect();
                flush(&mut text, out);
                out.push_str(&format!("<a href=\"{0}\">{0}</a>", escape(&url)));
                i = e;
                continue;
            }
        }
        // Emphasis: **bold**, __bold__, *italic*, _italic_, ~~strike~~.
        if matches!(ch, '*' | '_' | '~') {
            let run = c[i..].iter().take_while(|x| **x == ch).count();
            let next = c.get(i + run).copied();
            let prev = if i > 0 { Some(c[i - 1]) } else { None };
            let opens = next.is_some_and(|n| !n.is_whitespace()) && !(ch == '_' && prev.is_some_and(|p| p.is_alphanumeric()));
            if opens {
                let tries: &[(usize, &str, &str)] = match (ch, run) {
                    ('~', n) if n >= 2 => &[(2, "<s>", "</s>")],
                    ('~', _) => &[],
                    (_, n) if n >= 3 => &[(3, "<b><i>", "</i></b>"), (2, "<b>", "</b>"), (1, "<i>", "</i>")],
                    (_, 2) => &[(2, "<b>", "</b>"), (1, "<i>", "</i>")],
                    _ => &[(1, "<i>", "</i>")],
                };
                let mut done = false;
                for (n, open, close) in tries {
                    let pat: Vec<char> = vec![ch; *n];
                    if let Some(e) = find_close(c, i + n, &pat) {
                        if ch == '_' && c.get(e + n).is_some_and(|x| x.is_alphanumeric()) {
                            continue;
                        }
                        flush(&mut text, out);
                        out.push_str(open);
                        inl(&c[i + n..e], st, out);
                        out.push_str(close);
                        i = e + n;
                        done = true;
                        break;
                    }
                }
                if done {
                    continue;
                }
            }
            for _ in 0..run {
                text.push(ch);
            }
            i += run;
            continue;
        }
        text.push(ch);
        i += 1;
    }
    flush(&mut text, out);
}

/// Inline maths starting at the `$` at [i]: its TeX source and where the text goes on. Not
/// "$5 and $6": no space inside the ends, no digit right after, and not only a number.
fn dollar_math(c: &[char], i: usize) -> Option<(String, usize)> {
    if !c.get(i + 1).is_some_and(|n| *n != '$' && !n.is_whitespace()) {
        return None;
    }
    let mut j = i + 1;
    while j < c.len() {
        if c[j] == '\\' {
            j += 2;
            continue;
        }
        if c[j] == '$' {
            if c[j - 1].is_whitespace() || c.get(j + 1).is_some_and(|x| x.is_ascii_digit()) {
                return None;
            }
            let src: String = c[i + 1..j].iter().collect();
            return (!src.chars().all(|x| x.is_ascii_digit() || x == '.' || x == ',')).then_some((src, j + 1));
        }
        j += 1;
    }
    None
}

/// [s] with its maths written out the way the chat shows it ($x^2$ → x²) and everything else left
/// as it is: for one-line titles, which are no Markdown. Code spans stay as written.
pub fn maths_plain(s: &str) -> String {
    let c: Vec<char> = s.chars().collect();
    let mut out = String::new();
    let mut i = 0;
    while i < c.len() {
        let ch = c[i];
        if ch == '`' {
            let n = c[i..].iter().take_while(|x| **x == '`').count();
            let end = find_seq(&c, i + n, &vec!['`'; n]).map(|e| e + n).unwrap_or(i + n);
            out.extend(&c[i..end]);
            i = end;
            continue;
        }
        let delimited = if ch == '$' && c.get(i + 1) == Some(&'$') {
            find_seq(&c, i + 2, &['$', '$']).map(|e| (i + 2, e, e + 2))
        } else if ch == '\\' && matches!(c.get(i + 1), Some('(') | Some('[')) {
            let close = if c[i + 1] == '(' { ')' } else { ']' };
            find_seq(&c, i + 2, &['\\', close]).map(|e| (i + 2, e, e + 2))
        } else {
            None
        };
        if let Some((from, to, next)) = delimited {
            let src: String = c[from..to].iter().collect();
            out.push_str(latex::render(src.trim()).trim());
            i = next;
            continue;
        }
        if ch == '$' {
            if let Some((src, next)) = dollar_math(&c, i) {
                out.push_str(&latex::render(&src));
                i = next;
                continue;
            }
        }
        out.push(ch);
        i += 1;
    }
    out
}

/// What [blocks] say, as plain text pieces in reading order: no Markdown marks, maths written out
/// as in the chat, code as written.
fn plain_blocks(blocks: &[Block], out: &mut Vec<String>) {
    for b in blocks {
        match b {
            Block::Heading(_, t) | Block::Para(t) => out.push(plain(&t.replace('\n', " "))),
            Block::Code { text, .. } => out.push(text.clone()),
            Block::List { items, .. } => items.iter().for_each(|i| plain_blocks(&i.blocks, out)),
            Block::Quote(inner) => plain_blocks(inner, out),
            Block::Table { head, rows, .. } => out.extend(head.iter().chain(rows.iter().flatten()).map(|c| plain(c))),
            Block::Rule => {}
            Block::Math(src) => out.push(latex::render(src.trim()).trim().to_string()),
        }
    }
}

/// A message in one line of plain text, read with the same rules as the chat shows it (the chat
/// list's second line): at most [max] characters.
pub fn one_line(src: &str, max: usize) -> String {
    let mut parts = vec![];
    plain_blocks(&parse(src), &mut parts);
    let one: String = parts.join(" ").split_whitespace().collect::<Vec<_>>().join(" ");
    one.chars().take(max).collect()
}

/// The text without markup (for copying a table cell or a heading).
pub fn plain(s: &str) -> String {
    let m = inline(s, &Style::default());
    let mut out = String::new();
    let mut tag = false;
    for ch in m.chars() {
        match ch {
            '<' => tag = true,
            '>' => tag = false,
            _ if !tag => out.push(ch),
            _ => {}
        }
    }
    out.replace("&lt;", "<").replace("&gt;", ">").replace("&quot;", "\"").replace("&#39;", "'").replace("&amp;", "&").replace('\u{2009}', "")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn blocks() {
        let src = "# Title\n\nSome *text*\nnext line\n\n- one\n- two\n  - nested\n- [x] done\n\n1. a\n2. b\n\n```rust\nfn main() {}\n```\n\n> quoted\n> more\n\n| A | B |\n|:--|--:|\n| 1 | 2 |\n\n---\n\n$$\nx^2\n$$\n";
        let b = parse(src);
        assert_eq!(b[0], Block::Heading(1, "Title".into()));
        assert_eq!(b[1], Block::Para("Some *text*\nnext line".into()));
        match &b[2] {
            Block::List { ordered: false, items, .. } => {
                assert_eq!(items.len(), 3);
                assert_eq!(items[1].blocks[0], Block::Para("two".into()));
                assert!(matches!(&items[1].blocks[1], Block::List { items, .. } if items.len() == 1));
                assert_eq!(items[2].task, Some(true));
            }
            x => panic!("{x:?}"),
        }
        assert!(matches!(&b[3], Block::List { ordered: true, start: 1, items } if items.len() == 2));
        assert_eq!(b[4], Block::Code { lang: "rust".into(), text: "fn main() {}".into(), closed: true });
        assert_eq!(b[5], Block::Quote(vec![Block::Para("quoted\nmore".into())]));
        assert_eq!(b[6], Block::Table { head: vec!["A".into(), "B".into()], align: vec![Align::Left, Align::Right], rows: vec![vec!["1".into(), "2".into()]] });
        assert_eq!(b[7], Block::Rule);
        assert_eq!(b[8], Block::Math("x^2".into()));
    }

    #[test]
    fn streaming_fence() {
        let b = parse("Code:\n\n```py\nprint(1)\n");
        assert_eq!(b[1], Block::Code { lang: "py".into(), text: "print(1)".into(), closed: false });
    }

    #[test]
    fn loose_list() {
        let b = parse("1. first\n\n2. second\n\n   more text\n\nAfter");
        match &b[0] {
            Block::List { items, .. } => {
                assert_eq!(items.len(), 2);
                assert_eq!(items[1].blocks.len(), 2);
            }
            x => panic!("{x:?}"),
        }
        assert_eq!(b[1], Block::Para("After".into()));
    }

    #[test]
    fn inlines() {
        let st = Style::default();
        assert_eq!(inline("a **b** *c* ~~d~~ <e>", &st), "a <b>b</b> <i>c</i> <s>d</s> &lt;e&gt;");
        assert!(inline("`x<y`", &st).contains("x&lt;y"));
        assert_eq!(inline("[site](https://a.b/c?d=1&e=2)", &st), "<a href=\"https://a.b/c?d=1&amp;e=2\">site</a>");
        assert_eq!(inline("see https://x.org/a.", &st), "see <a href=\"https://x.org/a\">https://x.org/a</a>.");
        assert_eq!(inline("snake_case_name", &st), "snake_case_name");
        assert_eq!(inline("costs $5 and $6", &st), "costs $5 and $6");
        assert_eq!(inline("$\\alpha^2$", &st), "<i>α²</i>");
        assert_eq!(inline("2 * 3 * 4", &st), "2 * 3 * 4");
        assert_eq!(inline("***both***", &st), "<b><i>both</i></b>");
        assert_eq!(inline("**`code` bold**", &st).starts_with("<b><span"), true);
        assert_eq!(plain("**a** & `b`"), "a & b");
    }
}
