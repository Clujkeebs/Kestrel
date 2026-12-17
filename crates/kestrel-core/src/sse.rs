//! Incremental line framing for Server-Sent Events and NDJSON.
//! Works on raw bytes so multi-byte UTF-8 split across chunks is safe.

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SseEvent {
    pub event: Option<String>,
    pub data: String,
}

/// Splits a byte stream into complete lines.
#[derive(Default)]
pub struct LineBuffer {
    buf: Vec<u8>,
}

impl LineBuffer {
    /// Max bytes held while waiting for a newline (guards against a hostile endless line).
    const MAX: usize = 8 * 1024 * 1024;

    pub fn push(&mut self, chunk: &[u8]) -> Result<Vec<String>, String> {
        self.buf.extend_from_slice(chunk);
        let mut lines = Vec::new();
        while let Some(pos) = self.buf.iter().position(|&b| b == b'\n') {
            let mut line: Vec<u8> = self.buf.drain(..=pos).collect();
            line.pop();
            if line.last() == Some(&b'\r') {
                line.pop();
            }
            lines.push(String::from_utf8_lossy(&line).into_owned());
        }
        if self.buf.len() > Self::MAX {
            return Err("stream line exceeded 8 MiB".into());
        }
        Ok(lines)
    }

    /// Whatever is left when the stream ends without a trailing newline.
    pub fn finish(&mut self) -> Option<String> {
        if self.buf.is_empty() {
            None
        } else {
            let s = String::from_utf8_lossy(&self.buf).into_owned();
            self.buf.clear();
            Some(s)
        }
    }
}

/// Assembles SSE events from lines per the WHATWG spec subset providers use.
#[derive(Default)]
pub struct SseParser {
    lines: LineBuffer,
    event: Option<String>,
    data: Vec<String>,
}

impl SseParser {
    pub fn push(&mut self, chunk: &[u8]) -> Result<Vec<SseEvent>, String> {
        let mut out = Vec::new();
        for line in self.lines.push(chunk)? {
            self.feed(&line, &mut out);
        }
        Ok(out)
    }

    pub fn finish(&mut self) -> Vec<SseEvent> {
        let mut out = Vec::new();
        if let Some(line) = self.lines.finish() {
            self.feed(&line, &mut out);
        }
        self.feed("", &mut out);
        out
    }

    fn feed(&mut self, line: &str, out: &mut Vec<SseEvent>) {
        if line.is_empty() {
            if !self.data.is_empty() {
                out.push(SseEvent {
                    event: self.event.take(),
                    data: self.data.join("\n"),
                });
                self.data.clear();
            }
            self.event = None;
            return;
        }
        if line.starts_with(':') {
            return; // comment / keep-alive
        }
        let (field, value) = match line.split_once(':') {
            Some((f, v)) => (f, v.strip_prefix(' ').unwrap_or(v)),
            None => (line, ""),
        };
        match field {
            "event" => self.event = Some(value.to_string()),
            "data" => self.data.push(value.to_string()),
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_events_across_arbitrary_chunk_boundaries() {
        let raw =
            "event: a\ndata: {\"x\":1}\n\n: ping\n\nevent: b\r\ndata: line1\r\ndata: line2\r\n\r\n";
        for split in 1..raw.len() {
            let mut p = SseParser::default();
            let mut got = p.push(&raw.as_bytes()[..split]).unwrap();
            got.extend(p.push(&raw.as_bytes()[split..]).unwrap());
            got.extend(p.finish());
            assert_eq!(got.len(), 2, "split at {split}");
            assert_eq!(got[0].event.as_deref(), Some("a"));
            assert_eq!(got[1].data, "line1\nline2");
        }
    }

    #[test]
    fn utf8_split_across_chunks_is_preserved() {
        let raw = "data: héllo 🦅\n\n".as_bytes();
        let mut p = SseParser::default();
        let mut got = Vec::new();
        for b in raw {
            got.extend(p.push(std::slice::from_ref(b)).unwrap());
        }
        assert_eq!(got[0].data, "héllo 🦅");
    }

    #[test]
    fn flushes_final_event_without_trailing_blank_line() {
        let mut p = SseParser::default();
        assert!(p.push(b"data: tail").unwrap().is_empty());
        assert_eq!(p.finish()[0].data, "tail");
    }
}
