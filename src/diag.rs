//! Diagnostic engine with Bangladeshi personality (and --serious English mode).

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Span {
    pub start: usize,
    pub end: usize,
}

impl Span {
    pub fn new(start: usize, end: usize) -> Self {
        Self { start, end }
    }

    pub fn merge(self, other: Span) -> Span {
        Span {
            start: self.start.min(other.start),
            end: self.end.max(other.end),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DiagMode {
    Banglish,
    Serious,
}

#[derive(Debug, Clone)]
pub struct Diagnostic {
    pub code: &'static str,
    pub span: Option<Span>,
    pub banglish: String,
    pub serious: String,
    pub hint: Option<String>,
}

impl Diagnostic {
    pub fn error(
        code: &'static str,
        span: Option<Span>,
        banglish: impl Into<String>,
        serious: impl Into<String>,
    ) -> Self {
        Self {
            code,
            span,
            banglish: banglish.into(),
            serious: serious.into(),
            hint: None,
        }
    }

    pub fn with_hint(mut self, hint: impl Into<String>) -> Self {
        self.hint = Some(hint.into());
        self
    }

    pub fn message(&self, mode: DiagMode) -> &str {
        match mode {
            DiagMode::Banglish => &self.banglish,
            DiagMode::Serious => &self.serious,
        }
    }

    pub fn render(&self, filename: &str, source: &str, mode: DiagMode) -> String {
        let mut out = String::new();
        let msg = self.message(mode);
        out.push_str(&format!("error[{}]: {}\n", self.code, msg));

        if let Some(span) = self.span {
            let (line_num, col_num, line_text) = line_col_and_text(source, span.start);
            let line_str = line_num.to_string();
            let pad = " ".repeat(line_str.len());

            out.push_str(&format!("{}--> {}:{}:{}\n", pad, filename, line_num, col_num));
            out.push_str(&format!("{} |\n", pad));
            out.push_str(&format!("{} | {}\n", line_str, line_text));

            let caret_offset = col_num.saturating_sub(1);
            let span_len = span.end.saturating_sub(span.start).max(1);
            let max_len = line_text.len().saturating_sub(caret_offset).max(1);
            let carets = "^".repeat(span_len.min(max_len));

            out.push_str(&format!(
                "{} | {}{}\n",
                pad,
                " ".repeat(caret_offset),
                carets
            ));
        }

        if let Some(hint) = &self.hint {
            let label = match mode {
                DiagMode::Banglish => "tip",
                DiagMode::Serious => "help",
            };
            out.push_str(&format!("  = {}: {}\n", label, hint));
        }

        out
    }
}

fn line_col_and_text(source: &str, byte_offset: usize) -> (usize, usize, &str) {
    let clamped = byte_offset.min(source.len());
    let mut line_num = 1usize;
    let mut line_start = 0usize;

    for (idx, ch) in source.char_indices() {
        if idx >= clamped {
            break;
        }
        if ch == '\n' {
            line_num += 1;
            line_start = idx + 1;
        }
    }

    let line_end = source[line_start..]
        .find('\n')
        .map(|rel| line_start + rel)
        .unwrap_or(source.len());
    let line_text = source[line_start..line_end].trim_end_matches('\r');
    let col_num = source[line_start..clamped].chars().count() + 1;

    (line_num, col_num, line_text)
}
