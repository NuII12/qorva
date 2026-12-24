use std::fmt;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Position {
    pub offset: usize,
    pub line: usize,
    pub column: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Span {
    pub start: Position,
    pub end: Position,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Keyword {
    Protocol,
    Version,
    Message,
    State,
    Receive,
    Send,
    Transition,
    Requires,
    Ensures,
    Invariant,
    Repeated,
    True,
    False,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TokenKind {
    Keyword(Keyword),
    Identifier(String),
    Integer(String),
    StringLiteral(String),

    LeftBrace,
    RightBrace,
    LeftParen,
    RightParen,

    Colon,
    Semicolon,
    Comma,
    Dot,
    At,
    Arrow,

    Equal,
    EqualEqual,
    Bang,
    BangEqual,
    Less,
    LessEqual,
    Greater,
    GreaterEqual,
    AndAnd,
    OrOr,

    Plus,
    Minus,
    Star,
    Slash,
    Percent,

    Eof,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Token {
    pub kind: TokenKind,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LexError {
    pub message: String,
    pub position: Position,
}

impl fmt::Display for LexError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "Lexer error at {}:{}: {}",
            self.position.line, self.position.column, self.message
        )
    }
}

impl std::error::Error for LexError {}

pub fn lex(source: &str) -> Result<Vec<Token>, LexError> {
    Lexer::new(source).scan_tokens()
}

struct Lexer<'a> {
    source: &'a str,
    offset: usize,
    line: usize,
    column: usize,
}

impl<'a> Lexer<'a> {
    fn new(source: &'a str) -> Self {
        Self {
            source,
            offset: 0,
            line: 1,
            column: 1,
        }
    }

    fn scan_tokens(mut self) -> Result<Vec<Token>, LexError> {
        let mut tokens = Vec::new();

        while !self.is_at_end() {
            self.skip_ignored()?;

            if self.is_at_end() {
                break;
            }

            let start = self.position();
            let kind = self.scan_token(start)?;
            let end = self.position();

            tokens.push(Token {
                kind,
                span: Span { start, end },
            });
        }

        let position = self.position();

        tokens.push(Token {
            kind: TokenKind::Eof,
            span: Span {
                start: position,
                end: position,
            },
        });

        Ok(tokens)
    }

    fn skip_ignored(&mut self) -> Result<(), LexError> {
        loop {
            match self.peek() {
                Some(ch) if ch.is_whitespace() => {
                    self.advance();
                }

                Some('/') if self.peek_next() == Some('/') => {
                    self.advance();
                    self.advance();

                    while let Some(ch) = self.peek() {
                        if ch == '\n' {
                            break;
                        }

                        self.advance();
                    }
                }

                Some('/') if self.peek_next() == Some('*') => {
                    let start = self.position();

                    self.advance();
                    self.advance();

                    let mut terminated = false;

                    while !self.is_at_end() {
                        if self.peek() == Some('*') && self.peek_next() == Some('/') {
                            self.advance();
                            self.advance();
                            terminated = true;
                            break;
                        }

                        self.advance();
                    }

                    if !terminated {
                        return Err(self.error(start, "unterminated block comment"));
                    }
                }

                _ => break,
            }
        }

        Ok(())
    }

    fn scan_token(&mut self, start: Position) -> Result<TokenKind, LexError> {
        let ch = self.advance().expect("expected a character");

        let kind = match ch {
            '{' => TokenKind::LeftBrace,
            '}' => TokenKind::RightBrace,
            '(' => TokenKind::LeftParen,
            ')' => TokenKind::RightParen,

            ':' => TokenKind::Colon,
            ';' => TokenKind::Semicolon,
            ',' => TokenKind::Comma,
            '.' => TokenKind::Dot,
            '@' => TokenKind::At,

            '+' => TokenKind::Plus,
            '*' => TokenKind::Star,
            '/' => TokenKind::Slash,
            '%' => TokenKind::Percent,

            '-' => {
                if self.match_char('>') {
                    TokenKind::Arrow
                } else {
                    TokenKind::Minus
                }
            }

            '=' => {
                if self.match_char('=') {
                    TokenKind::EqualEqual
                } else {
                    TokenKind::Equal
                }
            }

            '!' => {
                if self.match_char('=') {
                    TokenKind::BangEqual
                } else {
                    TokenKind::Bang
                }
            }

            '<' => {
                if self.match_char('=') {
                    TokenKind::LessEqual
                } else {
                    TokenKind::Less
                }
            }

            '>' => {
                if self.match_char('=') {
                    TokenKind::GreaterEqual
                } else {
                    TokenKind::Greater
                }
            }

            '&' => {
                if self.match_char('&') {
                    TokenKind::AndAnd
                } else {
                    return Err(self.error(start, "expected '&' after '&'"));
                }
            }

            '|' => {
                if self.match_char('|') {
                    TokenKind::OrOr
                } else {
                    return Err(self.error(start, "expected '|' after '|'"));
                }
            }

            '"' => return self.scan_string(start),

            ch if ch.is_ascii_alphabetic() || ch == '_' => {
                return Ok(self.scan_identifier(ch));
            }

            ch if ch.is_ascii_digit() => {
                return Ok(self.scan_integer(ch));
            }

            other => {
                return Err(self.error(start, format!("unexpected character '{}'", other)));
            }
        };

        Ok(kind)
    }

    fn scan_identifier(&mut self, first: char) -> TokenKind {
        let mut value = String::new();
        value.push(first);

        while let Some(ch) = self.peek() {
            if ch.is_ascii_alphanumeric() || ch == '_' {
                value.push(self.advance().unwrap());
            } else {
                break;
            }
        }

        let keyword = match value.as_str() {
            "protocol" => Some(Keyword::Protocol),
            "version" => Some(Keyword::Version),
            "message" => Some(Keyword::Message),
            "state" => Some(Keyword::State),
            "receive" => Some(Keyword::Receive),
            "send" => Some(Keyword::Send),
            "transition" => Some(Keyword::Transition),
            "requires" => Some(Keyword::Requires),
            "ensures" => Some(Keyword::Ensures),
            "invariant" => Some(Keyword::Invariant),
            "REPEATED" => Some(Keyword::Repeated),
            "true" => Some(Keyword::True),
            "false" => Some(Keyword::False),
            _ => None,
        };

        match keyword {
            Some(keyword) => TokenKind::Keyword(keyword),
            None => TokenKind::Identifier(value),
        }
    }

    fn scan_integer(&mut self, first: char) -> TokenKind {
        let mut value = String::new();
        value.push(first);

        while let Some(ch) = self.peek() {
            if ch.is_ascii_digit() || ch == '_' {
                value.push(self.advance().unwrap());
            } else {
                break;
            }
        }

        TokenKind::Integer(value)
    }

    fn scan_string(&mut self, start: Position) -> Result<TokenKind, LexError> {
        let mut value = String::new();

        loop {
            let Some(ch) = self.peek() else {
                return Err(self.error(start, "unterminated string literal"));
            };

            match ch {
                '"' => {
                    self.advance();
                    return Ok(TokenKind::StringLiteral(value));
                }

                '\\' => {
                    self.advance();

                    let Some(escaped) = self.advance() else {
                        return Err(self.error(start, "unterminated escape sequence"));
                    };

                    let decoded = match escaped {
                        'n' => '\n',
                        'r' => '\r',
                        't' => '\t',
                        '\\' => '\\',
                        '"' => '"',
                        other => {
                            return Err(
                                self.error(start, format!("unsupported escape '\\{}'", other))
                            );
                        }
                    };

                    value.push(decoded);
                }

                '\n' | '\r' => {
                    return Err(self.error(start, "unescaped newline in string"));
                }

                other => {
                    value.push(other);
                    self.advance();
                }
            }
        }
    }

    fn match_char(&mut self, expected: char) -> bool {
        if self.peek() == Some(expected) {
            self.advance();
            true
        } else {
            false
        }
    }

    fn peek(&self) -> Option<char> {
        self.source.get(self.offset..)?.chars().next()
    }

    fn peek_next(&self) -> Option<char> {
        self.source.get(self.offset..)?.chars().nth(1)
    }

    fn advance(&mut self) -> Option<char> {
        let ch = self.peek()?;

        self.offset += ch.len_utf8();

        if ch == '\n' {
            self.line += 1;
            self.column = 1;
        } else {
            self.column += 1;
        }

        Some(ch)
    }

    fn is_at_end(&self) -> bool {
        self.offset >= self.source.len()
    }

    fn position(&self) -> Position {
        Position {
            offset: self.offset,
            line: self.line,
            column: self.column,
        }
    }

    fn error(&self, position: Position, message: impl Into<String>) -> LexError {
        LexError {
            message: message.into(),
            position,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recognizes_protocol_keywords() {
        let tokens = lex("protocol PULSE { version 1 }").unwrap();

        assert_eq!(tokens[0].kind, TokenKind::Keyword(Keyword::Protocol));

        assert!(
            tokens
                .iter()
                .any(|token| { token.kind == TokenKind::Keyword(Keyword::Version) })
        );
    }

    #[test]
    fn recognizes_identifiers_and_types() {
        let tokens = lex("client_id: UINT64").unwrap();

        assert_eq!(
            tokens[0].kind,
            TokenKind::Identifier("client_id".to_string())
        );

        assert_eq!(tokens[2].kind, TokenKind::Identifier("UINT64".to_string()));
    }

    #[test]
    fn recognizes_field_ids() {
        let tokens = lex("@ 42").unwrap();

        assert_eq!(tokens[0].kind, TokenKind::At);
        assert_eq!(tokens[1].kind, TokenKind::Integer("42".to_string()));
    }

    #[test]
    fn recognizes_operators() {
        let tokens = lex("-> == != <= >= && ||").unwrap();

        let kinds: Vec<TokenKind> = tokens.into_iter().map(|token| token.kind).collect();

        assert_eq!(
            kinds,
            vec![
                TokenKind::Arrow,
                TokenKind::EqualEqual,
                TokenKind::BangEqual,
                TokenKind::LessEqual,
                TokenKind::GreaterEqual,
                TokenKind::AndAnd,
                TokenKind::OrOr,
                TokenKind::Eof,
            ]
        );
    }

    #[test]
    fn decodes_string_escapes() {
        let tokens = lex(r#""hello\nworld""#).unwrap();

        assert_eq!(
            tokens[0].kind,
            TokenKind::StringLiteral("hello\nworld".to_string())
        );
    }

    #[test]
    fn skips_comments() {
        let source = "// comment\nprotocol /* comment */ PULSE {}";
        let tokens = lex(source).unwrap();

        assert_eq!(tokens[0].kind, TokenKind::Keyword(Keyword::Protocol));

        assert_eq!(tokens[1].kind, TokenKind::Identifier("PULSE".to_string()));
    }

    #[test]
    fn reports_invalid_characters() {
        let error = lex("$").unwrap_err();

        assert_eq!(error.position.line, 1);
        assert!(error.message.contains("unexpected character"));
    }

    #[test]
    fn reports_unterminated_strings() {
        let error = lex(r#""unfinished"#).unwrap_err();

        assert!(error.message.contains("unterminated string"));
    }

    #[test]
    fn reports_unterminated_comments() {
        let error = lex("/* unfinished").unwrap_err();

        assert!(error.message.contains("unterminated block comment"));
    }
}
