// SPDX-License-Identifier: GPL-3.0-only
//! Server-Sent Events: the stream format both the Claude and the OpenAI APIs answer in.
//! Bytes go in as they arrive (split anywhere, even inside a UTF-8 character); whole events
//! come out: the `event:` name (empty when the server sends none) and the joined `data:` lines.

#[derive(Debug, Clone, PartialEq)]
pub struct Event {
    pub event: String,
    pub data: String,
}

#[derive(Default)]
pub struct Parser {
    buf: Vec<u8>,
    event: String,
    data: Vec<String>,
}

impl Parser {
    pub fn new() -> Self {
        Self::default()
    }

    /// Feeds bytes; returns the events completed by them.
    pub fn feed(&mut self, bytes: &[u8]) -> Vec<Event> {
        self.buf.extend_from_slice(bytes);
        let mut out = Vec::new();
        loop {
            let Some(pos) = self.buf.iter().position(|b| *b == b'\n' || *b == b'\r') else { break };
            // "\r\n" is one line end; a lone "\r" at the end of the buffer may be the start of one.
            let crlf = self.buf[pos] == b'\r';
            if crlf && pos + 1 >= self.buf.len() {
                break;
            }
            let skip = if crlf && self.buf[pos + 1] == b'\n' { 2 } else { 1 };
            let line: Vec<u8> = self.buf.drain(..pos + skip).take(pos).collect();
            let line = String::from_utf8_lossy(&line).into_owned();
            if let Some(e) = self.line(&line) {
                out.push(e);
            }
        }
        out
    }

    /// The stream ended: a last event without its blank line still counts.
    pub fn finish(&mut self) -> Vec<Event> {
        let mut out = Vec::new();
        if !self.buf.is_empty() {
            let rest = std::mem::take(&mut self.buf);
            let line = String::from_utf8_lossy(&rest).trim_end_matches(['\r', '\n']).to_string();
            if let Some(e) = self.line(&line) {
                out.push(e);
            }
        }
        if let Some(e) = self.line("") {
            out.push(e);
        }
        out
    }

    fn line(&mut self, line: &str) -> Option<Event> {
        if line.is_empty() {
            if self.data.is_empty() && self.event.is_empty() {
                return None;
            }
            let e = Event { event: std::mem::take(&mut self.event), data: std::mem::take(&mut self.data).join("\n") };
            if e.data.is_empty() {
                return None;
            }
            return Some(e);
        }
        if line.starts_with(':') {
            return None; // a comment (keep-alive)
        }
        let (field, value) = match line.find(':') {
            Some(i) => {
                let v = &line[i + 1..];
                (&line[..i], v.strip_prefix(' ').unwrap_or(v))
            }
            None => (line, ""),
        };
        match field {
            "event" => self.event = value.to_string(),
            "data" => self.data.push(value.to_string()),
            _ => {}
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn split_anywhere() {
        let text = "event: a\r\ndata: {\"x\":\"é\"}\r\n\r\n: ping\n\ndata: one\ndata: two\n\nevent: b\ndata: last";
        let bytes = text.as_bytes();
        for cut in 1..bytes.len() {
            let mut p = Parser::new();
            let mut ev = p.feed(&bytes[..cut]);
            ev.extend(p.feed(&bytes[cut..]));
            ev.extend(p.finish());
            assert_eq!(ev.len(), 3, "cut at {cut}");
            assert_eq!(ev[0], Event { event: "a".into(), data: "{\"x\":\"é\"}".into() });
            assert_eq!(ev[1].data, "one\ntwo");
            assert_eq!(ev[2], Event { event: "b".into(), data: "last".into() });
        }
    }
}
