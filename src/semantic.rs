use std::collections::HashSet;
use std::fmt;

use crate::ast::Program;
use qorva::wire::validate_field_number;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SemanticError {
    pub message: String,
}

impl fmt::Display for SemanticError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Semantic error: {}", self.message)
    }
}

impl std::error::Error for SemanticError {}

const SUPPORTED_TYPES: &[&str] = &[
    "UINT8", "UINT16", "UINT32", "UINT64", "INT8", "INT16", "INT32", "INT64", "FLOAT32", "FLOAT64",
    "BOOL", "TEXT", "BYTES",
];

pub fn analyze(program: &Program) -> Result<(), Vec<SemanticError>> {
    let mut errors = Vec::new();
    let protocol = &program.protocol;

    if protocol.version == 0 {
        errors.push(SemanticError {
            message: format!(
                "protocol '{}' must have a version greater than zero",
                protocol.name
            ),
        });
    }

    let mut message_names = HashSet::new();

    for message in &protocol.messages {
        if !message_names.insert(message.name.as_str()) {
            errors.push(SemanticError {
                message: format!("duplicate message name '{}'", message.name),
            });
        }

        let mut field_names = HashSet::new();
        let mut field_ids = HashSet::new();

        for field in &message.fields {
            if !SUPPORTED_TYPES.contains(&field.type_name.as_str()) {
                errors.push(SemanticError {
                    message: format!(
                        "message '{}': field '{}' uses unsupported type '{}'",
                        message.name, field.name, field.type_name
                    ),
                });
            }

            if !field_names.insert(field.name.as_str()) {
                errors.push(SemanticError {
                    message: format!(
                        "message '{}': duplicate field name '{}'",
                        message.name, field.name
                    ),
                });
            }

            if let Err(error) = validate_field_number(field.id) {
                errors.push(SemanticError {
                    message: format!(
                        "message '{}': field '{}' has invalid ID: {}",
                        message.name, field.name, error
                    ),
                });
            }

            if !field_ids.insert(field.id) {
                errors.push(SemanticError {
                    message: format!(
                        "message '{}': duplicate field ID {}",
                        message.name, field.id
                    ),
                });
            }
        }
    }

    if errors.is_empty() {
        Ok(())
    } else {
        Err(errors)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{lexer, parser};

    fn analyze_source(source: &str) -> Result<(), Vec<SemanticError>> {
        let tokens = lexer::lex(source).expect("source should lex");
        let program = parser::parse(&tokens).expect("source should parse");
        analyze(&program)
    }

    const VALID_PROTOCOL: &str = r#"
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
    fn accepts_valid_protocol() {
        assert!(analyze_source(VALID_PROTOCOL).is_ok());
    }

    #[test]
    fn rejects_duplicate_message_names() {
        let source = r#"
            protocol TEST {
                version 1
                message DATA {}
                message DATA {}
            }
        "#;

        let errors = analyze_source(source).unwrap_err();

        assert!(
            errors
                .iter()
                .any(|error| { error.message.contains("duplicate message name") })
        );
    }

    #[test]
    fn rejects_duplicate_field_names() {
        let source = r#"
            protocol TEST {
                version 1
                message DATA {
                    value: UINT32 @ 1
                    value: TEXT @ 2
                }
            }
        "#;

        let errors = analyze_source(source).unwrap_err();

        assert!(
            errors
                .iter()
                .any(|error| { error.message.contains("duplicate field name") })
        );
    }

    #[test]
    fn rejects_duplicate_field_ids() {
        let source = r#"
            protocol TEST {
                version 1
                message DATA {
                    first: UINT32 @ 1
                    second: TEXT @ 1
                }
            }
        "#;

        let errors = analyze_source(source).unwrap_err();

        assert!(
            errors
                .iter()
                .any(|error| { error.message.contains("duplicate field ID") })
        );
    }

    #[test]
    fn rejects_unknown_types() {
        let source = r#"
            protocol TEST {
                version 1
                message DATA {
                    value: UNKNOWN @ 1
                }
            }
        "#;

        let errors = analyze_source(source).unwrap_err();

        assert!(
            errors
                .iter()
                .any(|error| { error.message.contains("unsupported type 'UNKNOWN'") })
        );
    }

    #[test]
    fn rejects_zero_field_ids() {
        let source = r#"
            protocol TEST {
                version 1
                message DATA {
                    value: UINT32 @ 0
                }
            }
        "#;

        let errors = analyze_source(source).unwrap_err();

        assert!(
            errors
                .iter()
                .any(|error| { error.message.contains("invalid field number 0") })
        );
    }

    #[test]
    fn rejects_reserved_field_ids() {
        let source = r#"
            protocol TEST {
                version 1
                message DATA {
                    value: UINT32 @ 19000
                }
            }
        "#;

        let errors = analyze_source(source).unwrap_err();

        assert!(
            errors
                .iter()
                .any(|error| { error.message.contains("field number 19000 is reserved") })
        );
    }

    #[test]
    fn rejects_field_ids_above_protocol_limit() {
        let source = r#"
            protocol TEST {
                version 1
                message DATA {
                    value: UINT32 @ 536870912
                }
            }
        "#;

        let errors = analyze_source(source).unwrap_err();

        assert!(
            errors
                .iter()
                .any(|error| { error.message.contains("536870912") })
        );
    }

    #[test]
    fn rejects_zero_protocol_version() {
        let source = r#"
            protocol TEST {
                version 0
            }
        "#;

        let errors = analyze_source(source).unwrap_err();

        assert!(
            errors
                .iter()
                .any(|error| { error.message.contains("version greater than zero") })
        );
    }

    #[test]
    fn accepts_repeated_ids_in_different_messages() {
        let source = r#"
            protocol TEST {
                version 1
                message FIRST {
                    value: UINT32 @ 1
                }
                message SECOND {
                    value: TEXT @ 1
                }
            }
        "#;

        assert!(analyze_source(source).is_ok());
    }

    #[test]
    fn accepts_all_supported_types() {
        let source = r#"
            protocol TYPES {
                version 1
                message DATA {
                    a: UINT8 @ 1
                    b: UINT16 @ 2
                    c: UINT32 @ 3
                    d: UINT64 @ 4
                    e: INT8 @ 5
                    f: INT16 @ 6
                    g: INT32 @ 7
                    h: INT64 @ 8
                    i: FLOAT32 @ 9
                    j: FLOAT64 @ 10
                    k: BOOL @ 11
                    l: TEXT @ 12
                    m: BYTES @ 13
                }
            }
        "#;

        assert!(analyze_source(source).is_ok());
    }
}
