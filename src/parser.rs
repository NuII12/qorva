use std::fmt;

use crate::ast::{Field, Message, Program, Protocol};
use crate::lexer::{Keyword, Position, Token, TokenKind};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParseError {
    pub message: String,
    pub position: Position,
}

impl fmt::Display for ParseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "Parser error at {}:{}: {}",
            self.position.line, self.position.column, self.message
        )
    }
}

impl std::error::Error for ParseError {}

pub fn parse(tokens: &[Token]) -> Result<Program, ParseError> {
    if tokens.is_empty() {
        return Err(ParseError {
            message: "empty token stream".to_string(),
            position: Position {
                offset: 0,
                line: 1,
                column: 1,
            },
        });
    }

    Parser { tokens, current: 0 }.parse_program()
}

struct Parser<'a> {
    tokens: &'a [Token],
    current: usize,
}

impl<'a> Parser<'a> {
    fn parse_program(&mut self) -> Result<Program, ParseError> {
        self.consume_keyword(Keyword::Protocol, "expected 'protocol'")?;

        let name = self.consume_identifier("expected protocol name")?;

        self.consume_kind(TokenKind::LeftBrace, "expected '{' after protocol name")?;

        self.consume_keyword(Keyword::Version, "expected 'version' declaration")?;

        let version = self.consume_number("expected protocol version")?;

        let mut messages = Vec::new();

        while self.check_keyword(Keyword::Message) {
            messages.push(self.parse_message()?);
        }

        self.consume_kind(
            TokenKind::RightBrace,
            "expected '}' after protocol declaration",
        )?;

        self.consume_kind(
            TokenKind::Eof,
            "unexpected content after protocol declaration",
        )?;

        Ok(Program {
            protocol: Protocol {
                name,
                version,
                messages,
            },
        })
    }

    fn parse_message(&mut self) -> Result<Message, ParseError> {
        self.consume_keyword(Keyword::Message, "expected 'message'")?;

        let name = self.consume_identifier("expected message name")?;

        self.consume_kind(TokenKind::LeftBrace, "expected '{' after message name")?;

        let mut fields = Vec::new();

        while !self.check(&TokenKind::RightBrace) && !self.is_at_end() {
            fields.push(self.parse_field()?);
        }

        self.consume_kind(TokenKind::RightBrace, "expected '}' after message fields")?;

        Ok(Message { name, fields })
    }

    fn parse_field(&mut self) -> Result<Field, ParseError> {
        let name = self.consume_identifier("expected field name")?;

        self.consume_kind(TokenKind::Colon, "expected ':' after field name")?;

        let repeated = if self.check_keyword(Keyword::Repeated) {
            self.advance();
            true
        } else {
            false
        };

        let type_name = self.consume_identifier("expected field type")?;

        self.consume_kind(TokenKind::At, "expected '@' before field ID")?;

        let id = self.consume_number("expected numeric field ID")?;

        Ok(Field {
            name,
            type_name,
            id,
            repeated,
        })
    }

    fn consume_identifier(&mut self, message: &str) -> Result<String, ParseError> {
        if let TokenKind::Identifier(value) = self.peek().kind.clone() {
            self.advance();
            Ok(value)
        } else {
            Err(self.error_here(message))
        }
    }

    fn consume_number(&mut self, message: &str) -> Result<u32, ParseError> {
        let token = self.peek().clone();

        let TokenKind::Integer(value) = token.kind else {
            return Err(self.error_here(message));
        };

        self.advance();

        let bytes = value.as_bytes();

        for (index, byte) in bytes.iter().enumerate() {
            if *byte == b'_'
                && (index == 0
                    || index + 1 == bytes.len()
                    || !bytes[index - 1].is_ascii_digit()
                    || !bytes[index + 1].is_ascii_digit())
            {
                return Err(self.error_at(
                    token.span.start,
                    format!("invalid numeric literal '{}'", value),
                ));
            }
        }

        let normalized = value.replace('_', "");

        normalized.parse::<u32>().map_err(|_| {
            self.error_at(
                token.span.start,
                format!("number '{}' is outside the supported u32 range", value),
            )
        })
    }

    fn consume_keyword(&mut self, keyword: Keyword, message: &str) -> Result<Token, ParseError> {
        self.consume_kind(TokenKind::Keyword(keyword), message)
    }

    fn consume_kind(&mut self, kind: TokenKind, message: &str) -> Result<Token, ParseError> {
        if self.check(&kind) {
            Ok(self.advance())
        } else {
            Err(self.error_here(message))
        }
    }

    fn check_keyword(&self, keyword: Keyword) -> bool {
        self.check(&TokenKind::Keyword(keyword))
    }

    fn check(&self, kind: &TokenKind) -> bool {
        &self.peek().kind == kind
    }

    fn advance(&mut self) -> Token {
        let token = self.peek().clone();

        if !matches!(&token.kind, TokenKind::Eof) {
            self.current += 1;
        }

        token
    }

    fn peek(&self) -> &Token {
        self.tokens
            .get(self.current)
            .unwrap_or_else(|| self.tokens.last().expect("non-empty token stream"))
    }

    fn is_at_end(&self) -> bool {
        matches!(&self.peek().kind, TokenKind::Eof)
    }

    fn error_here(&self, message: impl Into<String>) -> ParseError {
        self.error_at(self.peek().span.start, message)
    }

    fn error_at(&self, position: Position, message: impl Into<String>) -> ParseError {
        ParseError {
            message: message.into(),
            position,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lexer;

    fn parse_source(source: &str) -> Result<Program, ParseError> {
        let tokens = lexer::lex(source).unwrap();
        parse(&tokens)
    }

    const BASIC_PROTOCOL: &str = r#"
        protocol PULSE {
            version 1

            message CONNECT {
                client_id: UINT64 @ 1
                username: TEXT @ 2
            }

            message RESPONSE {
                session_id: UINT64 @ 1
                accepted: BOOL @ 2
            }
        }
    "#;

    #[test]
    fn parses_protocol_definition() {
        let program = parse_source(BASIC_PROTOCOL).unwrap();

        assert_eq!(program.protocol.name, "PULSE");
        assert_eq!(program.protocol.version, 1);
    }

    #[test]
    fn parses_messages_and_fields() {
        let program = parse_source(BASIC_PROTOCOL).unwrap();

        assert_eq!(program.protocol.messages.len(), 2);

        let connect = &program.protocol.messages[0];

        assert_eq!(connect.name, "CONNECT");
        assert_eq!(connect.fields.len(), 2);

        assert_eq!(connect.fields[0].name, "client_id");
        assert_eq!(connect.fields[0].type_name, "UINT64");
        assert_eq!(connect.fields[0].id, 1);

        assert_eq!(connect.fields[1].name, "username");
        assert_eq!(connect.fields[1].type_name, "TEXT");
        assert_eq!(connect.fields[1].id, 2);
    }

    #[test]
    fn parses_multiple_messages() {
        let program = parse_source(BASIC_PROTOCOL).unwrap();

        assert_eq!(program.protocol.messages[1].name, "RESPONSE");

        assert_eq!(program.protocol.messages[1].fields[1].type_name, "BOOL");
    }

    #[test]
    fn rejects_missing_field_colon() {
        let source = r#"
            protocol TEST {
                version 1
                message DATA {
                    value UINT64 @ 1
                }
            }
        "#;

        let error = parse_source(source).unwrap_err();

        assert!(error.message.contains("expected ':'"));
    }

    #[test]
    fn rejects_missing_field_id() {
        let source = r#"
            protocol TEST {
                version 1
                message DATA {
                    value: UINT64
                }
            }
        "#;

        let error = parse_source(source).unwrap_err();

        assert!(error.message.contains("expected '@'"));
    }

    #[test]
    fn rejects_missing_protocol_version() {
        let source = r#"
            protocol TEST {
                message DATA {}
            }
        "#;

        let error = parse_source(source).unwrap_err();

        assert!(error.message.contains("version"));
    }

    #[test]
    fn rejects_unexpected_trailing_content() {
        let source = r#"
            protocol TEST {
                version 1
            }

            protocol EXTRA {
                version 1
            }
        "#;

        let error = parse_source(source).unwrap_err();

        assert!(error.message.contains("unexpected content"));
    }

    #[test]
    fn rejects_numbers_outside_u32_range() {
        let source = r#"
            protocol TEST {
                version 4294967296
            }
        "#;

        let error = parse_source(source).unwrap_err();

        assert!(error.message.contains("u32 range"));
    }

    #[test]
    fn accepts_numeric_separators() {
        let source = r#"
            protocol TEST {
                version 1_000

                message DATA {
                    value: UINT64 @ 1_000
                }
            }
        "#;

        let program = parse_source(source).unwrap();

        assert_eq!(program.protocol.version, 1000);
        assert_eq!(program.protocol.messages[0].fields[0].id, 1000);
    }
}
