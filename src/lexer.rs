//! Lexer for cho-lang with Go-style optional newline statement termination.

use crate::diag::{Diagnostic, Span};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TokenKind {
    // Keywords (Banglish)
    Dhoro,       // mut var
    Sthir,       // const/immut var
    Kaj,         // fn
    Ferot,       // return
    Jodi,        // if
    Nahole,      // else
    Jotokkhon,   // while
    Ghuro,       // loop
    Thamo,       // break
    CholteThak,  // continue
    Gothon,      // struct
    Dhoron,      // enum
    Sheshe,      // defer
    Baire,       // extern
    Joro,        // link C library
    Ano,         // import
    Shotti,      // true
    Mithha,      // false
    Khali,       // void / null
    As,          // cast

    // Identifiers & Literals
    Ident(String),
    IntLit(i64),
    StringLit(String),

    // Operators
    Plus,        // +
    PlusEq,      // +=
    Minus,       // -
    MinusEq,     // -=
    Star,        // *
    StarEq,      // *=
    Slash,       // /
    SlashEq,     // /=
    Percent,     // %
    Eq,          // =
    EqEq,        // ==
    Bang,        // !
    BangEq,      // !=
    Lt,          // <
    LtEq,        // <=
    Gt,          // >
    GtEq,        // >=
    Amp,         // &
    AmpAmp,      // &&
    Pipe,        // |
    PipePipe,    // ||
    Caret,       // ^
    Tilde,       // ~
    Shl,         // <<
    Shr,         // >>
    Arrow,       // ->

    // Delimiters
    LParen,      // (
    RParen,      // )
    LBrace,      // {
    RBrace,      // }
    LBracket,    // [
    RBracket,    // ]
    Comma,       // ,
    Colon,       // :
    Dot,         // .
    DotDotDot,   // ...
    Semi,        // ; or virtual newline terminator

    Eof,
}

impl TokenKind {
    /// Whether a newline immediately following this token terminates a statement.
    fn ends_statement(&self) -> bool {
        matches!(
            self,
            TokenKind::Ident(_)
                | TokenKind::IntLit(_)
                | TokenKind::StringLit(_)
                | TokenKind::Shotti
                | TokenKind::Mithha
                | TokenKind::Khali
                | TokenKind::Ferot
                | TokenKind::Thamo
                | TokenKind::CholteThak
                | TokenKind::RParen
                | TokenKind::RBracket
                | TokenKind::RBrace
        )
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Token {
    pub kind: TokenKind,
    pub span: Span,
}

pub fn tokenize(source: &str) -> Result<Vec<Token>, Vec<Diagnostic>> {
    let mut lexer = Lexer::new(source);
    lexer.run()
}

struct Lexer<'a> {
    src: &'a str,
    bytes: &'a [u8],
    pos: usize,
    tokens: Vec<Token>,
    errors: Vec<Diagnostic>,
}

impl<'a> Lexer<'a> {
    fn new(src: &'a str) -> Self {
        Self {
            src,
            bytes: src.as_bytes(),
            pos: 0,
            tokens: Vec::new(),
            errors: Vec::new(),
        }
    }

    fn peek(&self) -> Option<u8> {
        self.bytes.get(self.pos).copied()
    }

    fn peek_next(&self) -> Option<u8> {
        self.bytes.get(self.pos + 1).copied()
    }

    fn advance(&mut self) -> Option<u8> {
        let b = self.peek()?;
        self.pos += 1;
        Some(b)
    }

    fn push_token(&mut self, kind: TokenKind, start: usize, end: usize) {
        if kind == TokenKind::Semi {
            if let Some(last) = self.tokens.last() {
                if last.kind == TokenKind::Semi {
                    return;
                }
            } else {
                return;
            }
        }
        self.tokens.push(Token {
            kind,
            span: Span::new(start, end),
        });
    }

    fn last_ends_stmt(&self) -> bool {
        self.tokens
            .last()
            .map(|t| t.kind.ends_statement())
            .unwrap_or(false)
    }

    fn run(&mut self) -> Result<Vec<Token>, Vec<Diagnostic>> {
        while let Some(b) = self.peek() {
            match b {
                b' ' | b'\t' | b'\r' => {
                    self.advance();
                }
                b'\n' => {
                    let start = self.pos;
                    self.advance();
                    if self.last_ends_stmt() {
                        self.push_token(TokenKind::Semi, start, self.pos);
                    }
                }
                b'/' if self.peek_next() == Some(b'/') => {
                    while let Some(c) = self.peek() {
                        if c == b'\n' {
                            break;
                        }
                        self.advance();
                    }
                }
                b'/' if self.peek_next() == Some(b'*') => {
                    self.skip_block_comment();
                }
                b'0'..=b'9' => {
                    self.lex_number();
                }
                b'"' => {
                    self.lex_string();
                }
                c if is_ident_start(c) => {
                    self.lex_ident_or_keyword();
                }
                c if !c.is_ascii() => {
                    let ch = self.src[self.pos..].chars().next().unwrap();
                    if is_bangla_digit(ch) {
                        self.lex_number();
                    } else if ch.is_alphabetic() {
                        self.lex_ident_or_keyword();
                    } else {
                        self.lex_punct();
                    }
                }
                _ => {
                    self.lex_punct();
                }
            }
        }

        let eof_pos = self.pos;
        self.tokens.push(Token {
            kind: TokenKind::Eof,
            span: Span::new(eof_pos, eof_pos),
        });

        if self.errors.is_empty() {
            Ok(std::mem::take(&mut self.tokens))
        } else {
            Err(std::mem::take(&mut self.errors))
        }
    }

    fn skip_block_comment(&mut self) {
        let start = self.pos;
        self.advance(); // /
        self.advance(); // *
        let mut depth = 1usize;
        let mut saw_newline = false;

        while let Some(c) = self.peek() {
            if c == b'\n' {
                saw_newline = true;
            }
            if c == b'/' && self.peek_next() == Some(b'*') {
                self.advance();
                self.advance();
                depth += 1;
            } else if c == b'*' && self.peek_next() == Some(b'/') {
                self.advance();
                self.advance();
                depth -= 1;
                if depth == 0 {
                    if saw_newline && self.last_ends_stmt() {
                        self.push_token(TokenKind::Semi, self.pos - 1, self.pos);
                    }
                    return;
                }
            } else {
                self.advance();
            }
        }

        self.errors.push(Diagnostic::error(
            "E0001",
            Some(Span::new(start, self.pos)),
            "Block comment '/*' shuru korso kintu '*/' diye bondho koro nai!",
            "unterminated block comment",
        ));
    }

    fn lex_number(&mut self) {
        let start = self.pos;
        let mut radix = 10u32;

        if self.peek() == Some(b'0') {
            match self.peek_next() {
                Some(b'x' | b'X') => {
                    radix = 16;
                    self.advance();
                    self.advance();
                }
                Some(b'b' | b'B') => {
                    radix = 2;
                    self.advance();
                    self.advance();
                }
                _ => {}
            }
        }

        let digits_start = self.pos;
        let mut cleaned = String::new();
        while self.pos < self.bytes.len() {
            let ch = self.src[self.pos..].chars().next().unwrap();
            if ch == '_' {
                self.pos += ch.len_utf8();
                continue;
            }
            let mapped = bangla_to_ascii_digit(ch).unwrap_or(ch);
            let valid = match radix {
                2 => mapped == '0' || mapped == '1',
                10 => mapped.is_ascii_digit(),
                16 => mapped.is_ascii_hexdigit(),
                _ => false,
            };
            if valid {
                cleaned.push(mapped);
                self.pos += ch.len_utf8();
            } else {
                break;
            }
        }
        let _ = digits_start;
        if cleaned.is_empty() {
            self.errors.push(Diagnostic::error(
                "E0002",
                Some(Span::new(start, self.pos)),
                "Number er por kono digit nai!",
                "invalid integer literal with no digits",
            ));
            return;
        }

        match u64::from_str_radix(&cleaned, radix) {
            Ok(val) => self.push_token(TokenKind::IntLit(val as i64), start, self.pos),
            Err(_) => self.errors.push(Diagnostic::error(
                "E0003",
                Some(Span::new(start, self.pos)),
                format!("Ei number '{}' ta 64-bit e atbe na, beshi boro!", &self.src[start..self.pos]),
                format!("integer literal '{}' overflows 64-bit", &self.src[start..self.pos]),
            )),
        }
    }

    fn lex_string(&mut self) {
        let start = self.pos;
        self.advance(); // opening "
        let mut out = String::new();

        while let Some(c) = self.peek() {
            match c {
                b'"' => {
                    self.advance();
                    self.push_token(TokenKind::StringLit(out), start, self.pos);
                    return;
                }
                b'\\' => {
                    self.advance();
                    match self.advance() {
                        Some(b'n') => out.push('\n'),
                        Some(b'r') => out.push('\r'),
                        Some(b't') => out.push('\t'),
                        Some(b'\\') => out.push('\\'),
                        Some(b'"') => out.push('"'),
                        Some(b'0') => out.push('\0'),
                        Some(other) => {
                            self.errors.push(Diagnostic::error(
                                "E0004",
                                Some(Span::new(self.pos - 2, self.pos)),
                                format!("'\\{}' ei escape sequence ta chini na!", other as char),
                                format!("unknown escape sequence '\\{}'", other as char),
                            ));
                        }
                        None => break,
                    }
                }
                b'\n' => {
                    break;
                }
                _ => {
                    let ch = self.src[self.pos..].chars().next().unwrap();
                    self.pos += ch.len_utf8();
                    out.push(ch);
                }
            }
        }

        self.errors.push(Diagnostic::error(
            "E0005",
            Some(Span::new(start, self.pos)),
            "String er sheshe '\"' dite bhule geso!",
            "unterminated string literal",
        ));
    }

    fn lex_ident_or_keyword(&mut self) {
        let start = self.pos;
        while self.pos < self.bytes.len() {
            let ch = self.src[self.pos..].chars().next().unwrap();
            if ch.is_ascii_alphanumeric()
                || ch == '_'
                || (!ch.is_ascii() && (ch.is_alphanumeric() || ('\u{0980}'..='\u{09FF}').contains(&ch)))
            {
                self.pos += ch.len_utf8();
            } else {
                break;
            }
        }

        let text = &self.src[start..self.pos];
        let kind = match text {
            "dhor" | "ধরো" => TokenKind::Dhoro,
            "fix" | "স্থির" => TokenKind::Sthir,
            "kaj" | "কাজ" => TokenKind::Kaj,
            "dao" | "ফেরত" => TokenKind::Ferot,
            "jodi" | "যদি" => TokenKind::Jodi,
            "na" | "নাহলে" => TokenKind::Nahole,
            "joto" | "যতক্ষণ" => TokenKind::Jotokkhon,
            "ghur" | "ঘুরো" => TokenKind::Ghuro,
            "tham" | "থামো" => TokenKind::Thamo,
            "cholo" | "চলতে_থাক" => TokenKind::CholteThak,
            "rup" | "গঠন" => TokenKind::Gothon,
            "jat" | "ধরন" => TokenKind::Dhoron,
            "shesh" | "শেষে" => TokenKind::Sheshe,
            "baire" | "বাইরে" => TokenKind::Baire,
            "joro" | "জোড়ো" | "জোড়ো" => TokenKind::Joro,
            "ano" | "আনো" => TokenKind::Ano,
            "sotto" | "সত্য" | "সত্যি" => TokenKind::Shotti,
            "mittha" | "মিথ্যা" => TokenKind::Mithha,
            "nai" | "খালি" => TokenKind::Khali,
            "as" => TokenKind::As,
            "শুরু" => TokenKind::Ident("shuru".to_string()),
            _ => TokenKind::Ident(text.to_string()),
        };

        self.push_token(kind, start, self.pos);
    }

    fn lex_punct(&mut self) {
        let start = self.pos;
        let b = self.advance().unwrap();

        let kind = match b {
            b'+' => {
                if self.peek() == Some(b'=') {
                    self.advance();
                    TokenKind::PlusEq
                } else {
                    TokenKind::Plus
                }
            }
            b'-' => {
                if self.peek() == Some(b'>') {
                    self.advance();
                    TokenKind::Arrow
                } else if self.peek() == Some(b'=') {
                    self.advance();
                    TokenKind::MinusEq
                } else {
                    TokenKind::Minus
                }
            }
            b'*' => {
                if self.peek() == Some(b'=') {
                    self.advance();
                    TokenKind::StarEq
                } else {
                    TokenKind::Star
                }
            }
            b'/' => {
                if self.peek() == Some(b'=') {
                    self.advance();
                    TokenKind::SlashEq
                } else {
                    TokenKind::Slash
                }
            }
            b'%' => TokenKind::Percent,
            b'=' => {
                if self.peek() == Some(b'=') {
                    self.advance();
                    TokenKind::EqEq
                } else {
                    TokenKind::Eq
                }
            }
            b'!' => {
                if self.peek() == Some(b'=') {
                    self.advance();
                    TokenKind::BangEq
                } else {
                    TokenKind::Bang
                }
            }
            b'<' => {
                if self.peek() == Some(b'<') {
                    self.advance();
                    TokenKind::Shl
                } else if self.peek() == Some(b'=') {
                    self.advance();
                    TokenKind::LtEq
                } else {
                    TokenKind::Lt
                }
            }
            b'>' => {
                if self.peek() == Some(b'>') {
                    self.advance();
                    TokenKind::Shr
                } else if self.peek() == Some(b'=') {
                    self.advance();
                    TokenKind::GtEq
                } else {
                    TokenKind::Gt
                }
            }
            b'&' => {
                if self.peek() == Some(b'&') {
                    self.advance();
                    TokenKind::AmpAmp
                } else {
                    TokenKind::Amp
                }
            }
            b'|' => {
                if self.peek() == Some(b'|') {
                    self.advance();
                    TokenKind::PipePipe
                } else {
                    TokenKind::Pipe
                }
            }
            b'^' => TokenKind::Caret,
            b'~' => TokenKind::Tilde,
            b'(' => TokenKind::LParen,
            b')' => TokenKind::RParen,
            b'{' => TokenKind::LBrace,
            b'}' => TokenKind::RBrace,
            b'[' => TokenKind::LBracket,
            b']' => TokenKind::RBracket,
            b',' => TokenKind::Comma,
            b':' => TokenKind::Colon,
            b'.' => {
                if self.peek() == Some(b'.') && self.peek_next() == Some(b'.') {
                    self.advance();
                    self.advance();
                    TokenKind::DotDotDot
                } else {
                    TokenKind::Dot
                }
            }
            b';' => TokenKind::Semi,
            other => {
                let ch = if other.is_ascii() {
                    (other as char).to_string()
                } else {
                    self.pos = start;
                    let c = self.src[self.pos..].chars().next().unwrap();
                    self.pos += c.len_utf8();
                    c.to_string()
                };
                self.errors.push(Diagnostic::error(
                    "E0007",
                    Some(Span::new(start, self.pos)),
                    format!("Ei '{}' character ta ki jinish? Chini na to!", ch),
                    format!("unexpected character '{}'", ch),
                ));
                return;
            }
        };

        self.push_token(kind, start, self.pos);
    }
}

fn is_ident_start(b: u8) -> bool {
    b.is_ascii_alphabetic() || b == b'_'
}

fn is_bangla_digit(ch: char) -> bool {
    ('\u{09E6}'..='\u{09EF}').contains(&ch)
}

fn bangla_to_ascii_digit(ch: char) -> Option<char> {
    if is_bangla_digit(ch) {
        let d = (ch as u32) - 0x09E6;
        Some((b'0' + (d as u8)) as char)
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn optional_newline_inserts_semis_only_after_stmt_enders() {
        let src = "kaj shuru() -> i32 {\n    dao 40 +\n    2\n}\n";
        let tokens = tokenize(src).unwrap();
        let kinds: Vec<TokenKind> = tokens.into_iter().map(|t| t.kind).collect();
        assert_eq!(
            kinds,
            vec![
                TokenKind::Kaj,
                TokenKind::Ident("shuru".into()),
                TokenKind::LParen,
                TokenKind::RParen,
                TokenKind::Arrow,
                TokenKind::Ident("i32".into()),
                TokenKind::LBrace,
                TokenKind::Ferot,
                TokenKind::IntLit(40),
                TokenKind::Plus,
                TokenKind::IntLit(2),
                TokenKind::Semi,
                TokenKind::RBrace,
                TokenKind::Semi,
                TokenKind::Eof,
            ]
        );
    }
}
