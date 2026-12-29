//! Diagnostics: short, exact, and machine-applicable where possible.

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default, PartialOrd, Ord, Hash)]
pub struct Pos {
    pub line: u32,
    pub col: u32,
}

/// The upper bits of a line number hold the number of the file.
pub const FILE_BITS: u32 = 20;
impl Pos {
    pub fn file(self) -> usize {
        (self.line >> FILE_BITS) as usize
    }
    pub fn row(self) -> u32 {
        self.line & ((1 << FILE_BITS) - 1)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Edit {
    pub start: Pos,
    pub end: Pos,
    pub text: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Diag {
    pub code: &'static str,
    pub pos: Pos,
    pub msg: String,
    pub cause: Option<String>,
    pub hint: Option<String>,
    pub fix: Option<(String, Vec<Edit>)>,
    /// The error only says that a name does not exist yet. While a file is still
    /// being written this is expected, so Live holds it back until the end.
    pub pending: bool,
}

impl Diag {
    pub fn new(code: &'static str, pos: Pos, msg: impl Into<String>) -> Diag {
        Diag { code, pos, msg: msg.into(), cause: None, hint: None, fix: None, pending: false }
    }
    pub fn hint(mut self, h: impl Into<String>) -> Diag {
        self.hint = Some(h.into());
        self
    }
    pub fn cause(mut self, h: impl Into<String>) -> Diag {
        self.cause = Some(h.into());
        self
    }
    pub fn fix(mut self, label: impl Into<String>, edits: Vec<Edit>) -> Diag {
        self.fix = Some((label.into(), edits));
        self
    }
    pub fn replace(self, start: Pos, end: Pos, text: impl Into<String>) -> Diag {
        let text = text.into();
        let label = if text.is_empty() { "remove it".to_string() } else { text.trim_end().to_string() };
        self.fix(label, vec![Edit { start, end, text }])
    }
    pub fn render(&self, files: &[&str], fix_id: Option<usize>) -> String {
        let file = files.get(self.pos.file()).unwrap_or(&"");
        let mut s = format!("{} {}:{}:{} {}", self.code, file, self.pos.row(), self.pos.col, self.msg);
        if let Some(c) = &self.cause {
            s += &format!("\n  cause: {c}");
        }
        match (&self.fix, fix_id) {
            (Some((label, _)), Some(id)) => s += &format!("\n  fix F{id}: {label}"),
            _ => {
                if let Some(h) = &self.hint {
                    s += &format!("\n  hint: {h}");
                }
            }
        }
        s
    }
}

/// Applies edits to a source text. Edits must not overlap; overlapping ones are skipped.
pub fn apply_edits(src: &str, edits: &[Edit]) -> String {
    let mut lines: Vec<usize> = vec![0];
    for (i, b) in src.bytes().enumerate() {
        if b == b'\n' {
            lines.push(i + 1);
        }
    }
    let offset = |p: Pos| -> usize {
        let Some(&start) = lines.get(p.row() as usize - 1) else { return src.len() };
        src[start..].char_indices().nth(p.col as usize - 1).map_or(src.len(), |(i, _)| start + i)
    };
    let mut spans: Vec<(usize, usize, &str)> =
        edits.iter().map(|e| (offset(e.start), offset(e.end), e.text.as_str())).collect();
    spans.sort_by_key(|s| (s.0, s.1));
    let (mut out, mut at) = (String::new(), 0);
    for (a, b, t) in spans {
        if a < at || b < a {
            continue;
        }
        out += &src[at..a];
        out += t;
        at = b;
    }
    out + &src[at..]
}
