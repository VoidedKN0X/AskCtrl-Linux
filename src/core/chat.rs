// SPDX-License-Identifier: GPL-3.0-only
//! A conversation as a tree, like the official apps: editing an earlier message or regenerating
//! an answer adds a sibling (a new branch) instead of throwing the old one away; the chat shows
//! one path from the first message to the selected leaf, and you can flip between branches.

use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Role {
    User,
    Assistant,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum AttachKind {
    Image,
    Pdf,
    #[default]
    Text,
}

/// A file sent with a message. The bytes are kept apart (sealed blobs), by `blob`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct Attachment {
    pub blob: String,
    pub name: String,
    pub mime: String,
    pub size: u64,
    pub kind: AttachKind,
    /// The chat has said that this file can't be opened any more (it says so once).
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub loss_said: bool,
}

/// A source a web search found (shown under the answer).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct Source {
    pub title: String,
    pub url: String,
}

/// What one answer cost, from the API's usage fields.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct Usage {
    /// Uncached input tokens.
    pub input: u64,
    pub output: u64,
    pub cache_read: u64,
    pub cache_write: u64,
    /// Of the output, thinking/reasoning (when the API says).
    pub reasoning: u64,
    pub searches: u64,
    /// Estimated cost in US dollars (list prices).
    pub cost: f64,
}

impl Usage {
    pub fn add(&mut self, o: &Usage) {
        self.input += o.input;
        self.output += o.output;
        self.cache_read += o.cache_read;
        self.cache_write += o.cache_write;
        self.reasoning += o.reasoning;
        self.searches += o.searches;
        self.cost += o.cost;
    }
    pub fn total_in(&self) -> u64 {
        self.input + self.cache_read + self.cache_write
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Node {
    pub id: String,
    pub parent: Option<String>,
    pub role: Role,
    pub text: String,
    pub attachments: Vec<Attachment>,
    /// The model's (summarised) thinking, shown folded.
    pub thinking: String,
    /// The provider's own content blocks for this answer, sent back unchanged in later turns
    /// (Claude's thinking signatures, web search results and citations).
    pub raw: Option<serde_json::Value>,
    pub provider: String,
    pub model: String,
    pub usage: Option<Usage>,
    pub sources: Vec<Source>,
    /// "end_turn", "max_tokens", "refusal", "stopped" (you stopped it), "error".
    pub stop: String,
    pub error: String,
    /// A note from the API, e.g. that another model answered.
    pub notice: String,
    pub created: i64,
}

impl Default for Node {
    fn default() -> Self {
        Self {
            id: String::new(),
            parent: None,
            role: Role::User,
            text: String::new(),
            attachments: vec![],
            thinking: String::new(),
            raw: None,
            provider: String::new(),
            model: String::new(),
            usage: None,
            sources: vec![],
            stop: String::new(),
            error: String::new(),
            notice: String::new(),
            created: 0,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Conversation {
    pub id: String,
    pub title: String,
    /// The title was set by you (not guessed from the first message).
    pub titled: bool,
    pub project: String,
    pub pinned: bool,
    pub created: i64,
    pub updated: i64,
    /// The provider and model of this chat ("anthropic", "claude-opus-5-5").
    pub provider: String,
    pub model: String,
    pub web_search: bool,
    pub nodes: Vec<Node>,
    pub leaf: Option<String>,
}

impl Default for Conversation {
    fn default() -> Self {
        Self { id: String::new(), title: String::new(), titled: false, project: String::new(), pinned: false, created: 0, updated: 0, provider: String::new(), model: String::new(), web_search: false, nodes: vec![], leaf: None }
    }
}

/// A short random id.
pub fn new_id() -> String {
    use rand::Rng;
    let mut r = rand::thread_rng();
    (0..12).map(|_| char::from(b"abcdefghijklmnopqrstuvwxyz0123456789"[r.gen_range(0..36)])).collect()
}

impl Conversation {
    pub fn node(&self, id: &str) -> Option<&Node> {
        self.nodes.iter().find(|n| n.id == id)
    }
    pub fn node_mut(&mut self, id: &str) -> Option<&mut Node> {
        self.nodes.iter_mut().find(|n| n.id == id)
    }

    /// The messages on screen: from the first to the selected leaf.
    pub fn path(&self) -> Vec<&Node> {
        let mut out = vec![];
        let mut cur = self.leaf.clone();
        let mut guard = 0;
        while let Some(id) = cur {
            let Some(n) = self.node(&id) else { break };
            out.push(n);
            cur = n.parent.clone();
            guard += 1;
            if guard > self.nodes.len() {
                break;
            }
        }
        out.reverse();
        out
    }

    pub fn children(&self, parent: Option<&str>) -> Vec<&Node> {
        self.nodes.iter().filter(|n| n.parent.as_deref() == parent).collect()
    }

    /// (position from 1, how many) among the messages with the same parent.
    pub fn sibling_pos(&self, id: &str) -> (usize, usize) {
        let Some(n) = self.node(id) else { return (1, 1) };
        let sibs = self.children(n.parent.as_deref());
        let i = sibs.iter().position(|s| s.id == id).unwrap_or(0);
        (i + 1, sibs.len())
    }

    /// Adds a message under `parent` and makes it the leaf.
    pub fn push(&mut self, mut n: Node, parent: Option<String>) -> String {
        if n.id.is_empty() {
            n.id = new_id();
        }
        n.parent = parent;
        let id = n.id.clone();
        self.nodes.push(n);
        self.leaf = Some(id.clone());
        id
    }

    /// The deepest message under `id`, following the newest child each time.
    pub fn deepest(&self, id: &str) -> String {
        let mut cur = id.to_string();
        loop {
            let kids = self.children(Some(&cur));
            match kids.last() {
                Some(k) => cur = k.id.clone(),
                None => return cur,
            }
        }
    }

    /// Shows the sibling `delta` steps from `id` (the branch arrows).
    pub fn switch_sibling(&mut self, id: &str, delta: i32) -> bool {
        let Some(n) = self.node(id) else { return false };
        let sibs: Vec<String> = self.children(n.parent.as_deref()).iter().map(|s| s.id.clone()).collect();
        let i = sibs.iter().position(|s| s == id).unwrap_or(0) as i32 + delta;
        if i < 0 || i as usize >= sibs.len() {
            return false;
        }
        let target = sibs[i as usize].clone();
        self.leaf = Some(self.deepest(&target));
        true
    }

    /// The first user message's text, for a title until you give one.
    pub fn guess_title(&self) -> String {
        let first = self.path().into_iter().find(|n| n.role == Role::User).map(|n| if n.text.trim().is_empty() { n.attachments.first().map(|a| a.name.clone()).unwrap_or_default() } else { n.text.clone() }).unwrap_or_default();
        let one_line: String = crate::md::maths_plain(&first).split_whitespace().collect::<Vec<_>>().join(" ");
        if one_line.chars().count() > 60 { format!("{}…", one_line.chars().take(58).collect::<String>().trim_end()) } else { one_line }
    }

    /// All of the chat as Markdown (the path on screen).
    pub fn to_markdown(&self, you: &str, assistant: &str) -> String {
        let mut s = format!("# {}\n\n", if self.title.is_empty() { self.guess_title() } else { self.title.clone() });
        for n in self.path() {
            match n.role {
                Role::User => s.push_str(&format!("## {you}\n\n")),
                Role::Assistant => s.push_str(&format!("## {assistant} ({})\n\n", n.model)),
            }
            for a in &n.attachments {
                s.push_str(&format!("> 📎 {}\n\n", a.name));
            }
            s.push_str(n.text.trim_end());
            s.push_str("\n\n");
            if !n.sources.is_empty() {
                for src in &n.sources {
                    s.push_str(&format!("- [{}]({})\n", if src.title.is_empty() { &src.url } else { &src.title }, src.url));
                }
                s.push('\n');
            }
        }
        s
    }

    /// Words to search in: title and every message.
    pub fn matches(&self, q: &str) -> bool {
        let q = q.to_lowercase();
        self.title.to_lowercase().contains(&q) || self.nodes.iter().any(|n| n.text.to_lowercase().contains(&q))
    }

    /// The last message's text in one line, without Markdown and with maths written out as the
    /// chat shows it (the list's second line). Only the start of a long message is read.
    pub fn snippet(&self) -> String {
        let t = self.path().last().map(|n| n.text.clone()).unwrap_or_default();
        let start: String = t.lines().take(40).collect::<Vec<_>>().join("\n");
        crate::md::one_line(&start, 140)
    }

    /// The title a list shows: yours, or the first question; maths in it written out ($x^2$ → x²).
    pub fn shown_title(&self) -> String {
        crate::md::maths_plain(&if self.title.is_empty() { self.guess_title() } else { self.title.clone() })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn msg(role: Role, t: &str) -> Node {
        Node { role, text: t.into(), ..Default::default() }
    }

    #[test]
    fn branches() {
        let mut c = Conversation::default();
        let u1 = c.push(msg(Role::User, "hi"), None);
        let a1 = c.push(msg(Role::Assistant, "hello"), Some(u1.clone()));
        let u2 = c.push(msg(Role::User, "tell a joke"), Some(a1.clone()));
        c.push(msg(Role::Assistant, "joke 1"), Some(u2.clone()));
        // Edit the second question: a new branch.
        let u2b = c.push(msg(Role::User, "tell a story"), Some(a1.clone()));
        c.push(msg(Role::Assistant, "story"), Some(u2b.clone()));
        assert_eq!(c.path().iter().map(|n| n.text.as_str()).collect::<Vec<_>>(), ["hi", "hello", "tell a story", "story"]);
        assert_eq!(c.sibling_pos(&u2b), (2, 2));
        assert!(c.switch_sibling(&u2b, -1));
        assert_eq!(c.path().last().unwrap().text, "joke 1");
        assert!(!c.switch_sibling(&u2, -1));
        assert_eq!(c.guess_title(), "hi");
        let md = c.to_markdown("You", "AI");
        assert!(md.contains("## You\n\ntell a joke"));
    }

    /// The chat list shows maths the way the chat does: no raw `$…$` or LaTeX in the title or
    /// in the last message's line.
    #[test]
    fn list_lines_render_maths() {
        let ask = |q: &str, a: &str| {
            let mut c = Conversation::default();
            let u = c.push(msg(Role::User, q), None);
            c.push(msg(Role::Assistant, a), Some(u));
            c
        };
        let c = ask("Solve $x^2 = 4$ for me", "Sure: $x = \\pm 2$, since $x^2 = 4$.");
        assert_eq!(c.guess_title(), "Solve x² = 4 for me");
        assert_eq!(c.snippet(), "Sure: x = ± 2, since x² = 4.");
        // Display maths: on one line, over several lines, and with \[ \].
        let c = ask("Area?", "The area is\n\n$$A = \\pi r^2$$\n\nwhere $r$ is the radius.");
        assert_eq!(c.snippet(), "The area is A = π r² where r is the radius.");
        let c = ask("Roots?", "Use\n\n$$\nx = \\frac{-b \\pm \\sqrt{b^2 - 4ac}}{2a}\n$$\n\nDone.");
        assert!(!c.snippet().contains('$') && !c.snippet().contains('\\'), "{}", c.snippet());
        assert!(c.snippet().starts_with("Use x = ") && c.snippet().ends_with("Done."), "{}", c.snippet());
        let c = ask("What is \\(e^{i\\pi}\\)?", "It is\n\\[\ne^{i\\pi} = -1\n\\]\nexactly.");
        assert!(!c.guess_title().contains('\\') && c.guess_title().starts_with("What is e"), "{}", c.guess_title());
        assert_eq!(c.snippet(), "It is e^(iπ) = −1 exactly.");
        // Maths over two lines of one paragraph.
        let c = ask("Sum?", "We get $a +\nb$ here.");
        assert_eq!(c.snippet(), "We get a + b here.");
        // Money is no maths, code stays as written.
        let c = ask("It costs $5 and $6", "Run:\n```sh\necho $HOME $PATH\n```\nand `$x$` stays.");
        assert_eq!(c.guess_title(), "It costs $5 and $6");
        assert_eq!(c.snippet(), "Run: echo $HOME $PATH and $x$ stays.");
    }
}
