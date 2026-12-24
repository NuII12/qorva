use std::collections::HashSet;

use crate::ast::Program;
use qorva::wire::validate_field_number;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CodegenError {
    pub message: String,
}

impl std::fmt::Display for CodegenError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Code generation error: {}", self.message)
    }
}

impl std::error::Error for CodegenError {}

#[derive(Debug)]
struct PreparedField {
    name: String,
    type_name: String,
    rust_type: &'static str,
    id: u32,
    repeated: bool,
}

fn map_type(type_name: &str) -> Option<&'static str> {
    match type_name {
        "UINT8" => Some("u8"),
        "UINT16" => Some("u16"),
        "UINT32" => Some("u32"),
        "UINT64" => Some("u64"),
        "INT8" => Some("i8"),
        "INT16" => Some("i16"),
        "INT32" => Some("i32"),
        "INT64" => Some("i64"),
        "FLOAT32" => Some("f32"),
        "FLOAT64" => Some("f64"),
        "BOOL" => Some("bool"),
        "TEXT" => Some("String"),
        "BYTES" => Some("Vec<u8>"),
        _ => None,
    }
}

fn wire_type_name(type_name: &str) -> &'static str {
    match type_name {
        "FLOAT32" => "Fixed32",
        "FLOAT64" => "Fixed64",
        "TEXT" | "BYTES" => "LengthDelimited",
        _ => "Varint",
    }
}

fn is_rust_keyword(name: &str) -> bool {
    matches!(
        name,
        "as" | "break"
            | "const"
            | "continue"
            | "crate"
            | "else"
            | "enum"
            | "extern"
            | "false"
            | "fn"
            | "for"
            | "if"
            | "impl"
            | "in"
            | "let"
            | "loop"
            | "match"
            | "mod"
            | "move"
            | "mut"
            | "pub"
            | "ref"
            | "return"
            | "self"
            | "Self"
            | "static"
            | "struct"
            | "super"
            | "trait"
            | "true"
            | "type"
            | "unsafe"
            | "use"
            | "where"
            | "while"
            | "async"
            | "await"
            | "dyn"
            | "abstract"
            | "become"
            | "box"
            | "do"
            | "final"
            | "macro"
            | "override"
            | "priv"
            | "typeof"
            | "unsized"
            | "virtual"
            | "yield"
            | "try"
            | "gen"
    )
}

fn to_type_name(source: &str) -> String {
    let mut result = String::new();

    for part in source.split('_').filter(|part| !part.is_empty()) {
        let mut chars = part.chars();

        if let Some(first) = chars.next() {
            result.push(first.to_ascii_uppercase());

            for ch in chars {
                result.push(ch.to_ascii_lowercase());
            }
        }
    }

    if result.is_empty() {
        result.push_str("GeneratedType");
    }

    if is_rust_keyword(&result) {
        result.push_str("Type");
    }

    result
}

fn to_field_name(source: &str) -> String {
    let mut result = source.to_ascii_lowercase();

    if result == "_" {
        result = "_field".to_string();
    }

    if is_rust_keyword(&result) {
        result.push('_');
    }

    result
}

fn encode_statement(field: &PreparedField) -> String {
    let id = field.id;
    let name = &field.name;

    let value = if field.repeated {
        "*value".to_string()
    } else {
        format!("self.{}", name)
    };

    let statement = match field.type_name.as_str() {
        "UINT8" | "UINT16" | "UINT32" | "UINT64" => {
            format!(
                "::qorva::wire::write_varint_field(&mut output, {}, {} as u64)?;\n",
                id, value
            )
        }
        "INT8" | "INT16" | "INT32" | "INT64" => {
            format!(
                "::qorva::wire::write_varint_field(&mut output, {}, ({} as i64) as u64)?;\n",
                id, value
            )
        }
        "FLOAT32" => {
            let expression = if field.repeated {
                "(*value).to_bits()".to_string()
            } else {
                format!("self.{}.to_bits()", name)
            };
            format!(
                "::qorva::wire::write_fixed32_field(&mut output, {}, {})?;\n",
                id, expression
            )
        }
        "FLOAT64" => {
            let expression = if field.repeated {
                "(*value).to_bits()".to_string()
            } else {
                format!("self.{}.to_bits()", name)
            };
            format!(
                "::qorva::wire::write_fixed64_field(&mut output, {}, {})?;\n",
                id, expression
            )
        }
        "BOOL" => {
            format!(
                "::qorva::wire::write_varint_field(&mut output, {}, u64::from({}))?;\n",
                id, value
            )
        }
        "TEXT" => {
            let expression = if field.repeated {
                "value.as_bytes()".to_string()
            } else {
                format!("self.{}.as_bytes()", name)
            };
            format!(
                "::qorva::wire::write_bytes_field(&mut output, {}, {})?;\n",
                id, expression
            )
        }
        "BYTES" => {
            let expression = if field.repeated {
                "value.as_slice()".to_string()
            } else {
                format!("self.{}.as_slice()", name)
            };
            format!(
                "::qorva::wire::write_bytes_field(&mut output, {}, {})?;\n",
                id, expression
            )
        }
        _ => unreachable!("types are validated before generation"),
    };

    if field.repeated {
        format!("for value in &self.{} {{\n    {}}}\n", name, statement)
    } else {
        statement
    }
}

fn decode_expression(field: &PreparedField) -> String {
    let id = field.id;

    match field.type_name.as_str() {
        "UINT8" | "UINT16" | "UINT32" => {
            format!(
                "{}::try_from(reader.read_varint()?)
                    .map_err(|_| ::qorva::wire::WireError::IntegerOutOfRange {{
                        field_number: {},
                        target: {:?},
                    }})?",
                field.rust_type, id, field.rust_type
            )
        }

        "UINT64" => "reader.read_varint()?".to_string(),

        "INT8" | "INT16" | "INT32" => {
            format!(
                "{}::try_from(reader.read_varint()? as i64)
                    .map_err(|_| ::qorva::wire::WireError::IntegerOutOfRange {{
                        field_number: {},
                        target: {:?},
                    }})?",
                field.rust_type, id, field.rust_type
            )
        }

        "INT64" => "reader.read_varint()? as i64".to_string(),

        "FLOAT32" => "f32::from_bits(reader.read_fixed32()?)".to_string(),

        "FLOAT64" => "f64::from_bits(reader.read_fixed64()?)".to_string(),

        "BOOL" => "reader.read_varint()? != 0".to_string(),

        "TEXT" => {
            format!(
                "String::from_utf8(
                    reader.read_length_delimited()?.to_vec()
                ).map_err(|_| ::qorva::wire::WireError::InvalidUtf8 {{
                    field_number: {},
                }})?",
                id
            )
        }

        "BYTES" => "reader.read_length_delimited()?.to_vec()".to_string(),

        _ => unreachable!("types are validated before generation"),
    }
}

pub fn generate_rust(program: &Program) -> Result<String, CodegenError> {
    let protocol = &program.protocol;
    let mut output = String::new();

    let mut message_names = HashSet::new();
    let mut prepared_messages = Vec::new();

    for message in &protocol.messages {
        let struct_name = to_type_name(&message.name);

        if !message_names.insert(struct_name.clone()) {
            return Err(CodegenError {
                message: format!(
                    "message '{}' conflicts with generated Rust type '{}'",
                    message.name, struct_name
                ),
            });
        }

        let mut field_names = HashSet::new();
        let mut field_ids = HashSet::new();
        let mut prepared_fields = Vec::new();

        for field in &message.fields {
            let name = to_field_name(&field.name);

            if !field_names.insert(name.clone()) {
                return Err(CodegenError {
                    message: format!(
                        "field '{}' conflicts with generated Rust field '{}'",
                        field.name, name
                    ),
                });
            }

            if !field_ids.insert(field.id) {
                return Err(CodegenError {
                    message: format!(
                        "message '{}': duplicate field ID {}",
                        message.name, field.id
                    ),
                });
            }

            validate_field_number(field.id).map_err(|error| CodegenError {
                message: format!(
                    "message '{}': invalid field ID {}: {}",
                    message.name, field.id, error
                ),
            })?;

            let rust_type = map_type(&field.type_name).ok_or_else(|| CodegenError {
                message: format!(
                    "unsupported type '{}' in field '{}'",
                    field.type_name, field.name
                ),
            })?;

            prepared_fields.push(PreparedField {
                name,
                type_name: field.type_name.clone(),
                rust_type,
                id: field.id,
                repeated: field.repeated,
            });
        }

        prepared_messages.push((struct_name, prepared_fields));
    }

    output.push_str("// Generated by QORVA. Do not edit manually.\n");
    output.push_str("// Source: QORVA protocol definition.\n\n");

    output.push_str(&format!(
        "pub const PROTOCOL_NAME: &str = {:?};\n",
        protocol.name
    ));

    output.push_str(&format!(
        "pub const PROTOCOL_VERSION: u32 = {};\n\n",
        protocol.version
    ));

    for (struct_name, fields) in prepared_messages {
        output.push_str("#[derive(Debug, Clone, PartialEq)]\n");
        output.push_str(&format!("pub struct {} {{\n", struct_name));

        for field in &fields {
            let field_type = if field.repeated {
                format!("Vec<{}>", field.rust_type)
            } else {
                field.rust_type.to_string()
            };

            output.push_str(&format!("    pub {}: {},\n", field.name, field_type));
        }

        output.push_str("}\n\n");

        output.push_str(&format!("impl {} {{\n", struct_name));

        output.push_str(
            "    pub fn encode(
        &self
    ) -> Result<Vec<u8>, ::qorva::wire::WireError> {
        let mut output = Vec::new();

",
        );

        for field in &fields {
            for line in encode_statement(field).lines() {
                output.push_str("        ");
                output.push_str(line.trim());
                output.push('\n');
            }
        }

        output.push_str(
            "
        Ok(output)
    }

",
        );

        output.push_str(
            "    pub fn decode(
        input: &[u8]
    ) -> Result<Self, ::qorva::wire::WireError> {
        use ::qorva::wire::{expect_wire_type, WireReader, WireType};

        let mut reader = WireReader::new(input);
",
        );

        for field in &fields {
            if field.repeated {
                output.push_str(&format!(
                    "        let mut {}: Vec<{}> = Vec::new();\n",
                    field.name, field.rust_type
                ));
            } else {
                output.push_str(&format!(
                    "        let mut {}: Option<{}> = None;\n",
                    field.name, field.rust_type
                ));
            }
        }

        output.push_str(
            "
        while let Some(tag) = reader.read_tag()? {
            match tag.field_number {
",
        );

        for field in &fields {
            output.push_str(&format!("                {} => {{\n", field.id));

            output.push_str(&format!(
                "                    expect_wire_type(
                        tag, WireType::{}
                    )?;\n",
                wire_type_name(&field.type_name)
            ));

            if field.repeated {
                output.push_str(&format!(
                    "                    {}.push({});\n",
                    field.name,
                    decode_expression(field)
                ));
            } else {
                output.push_str(&format!(
                    "                    {} = Some({});\n",
                    field.name,
                    decode_expression(field)
                ));
            }

            output.push_str("                }\n");
        }

        output.push_str(
            "                _ => reader.skip_value(tag.wire_type)?,
            }
        }

        Ok(Self {
",
        );

        for field in &fields {
            if field.repeated {
                output.push_str(&format!("            {}: {},\n", field.name, field.name));
            } else {
                output.push_str(&format!(
                    "            {}: {}.unwrap_or_default(),\n",
                    field.name, field.name
                ));
            }
        }

        output.push_str(
            "        })
    }
}

",
        );
    }

    Ok(output)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{lexer, parser};

    fn generate(source: &str) -> Result<String, CodegenError> {
        let tokens = lexer::lex(source).unwrap();
        let program = parser::parse(&tokens).unwrap();
        generate_rust(&program)
    }

    #[test]
    fn generates_protocol_metadata() {
        let source = "protocol PULSE { version 1 }";
        let result = generate(source).unwrap();

        assert!(result.contains("pub const PROTOCOL_NAME: &str = \"PULSE\";"));
        assert!(result.contains("pub const PROTOCOL_VERSION: u32 = 1;"));
    }

    #[test]
    fn generates_structs_and_codec_methods() {
        let source = r#"
            protocol PULSE {
                version 1
                message CONNECT {
                    client_id: UINT64 @ 1
                    username: TEXT @ 2
                    accepted: BOOL @ 3
                    payload: BYTES @ 4
                }
            }
        "#;

        let result = generate(source).unwrap();

        assert!(result.contains("pub struct Connect"));
        assert!(result.contains("pub client_id: u64"));
        assert!(result.contains("pub username: String"));
        assert!(result.contains("pub accepted: bool"));
        assert!(result.contains("pub payload: Vec<u8>"));
        assert!(result.contains("pub fn encode("));
        assert!(result.contains("pub fn decode("));
        assert!(result.contains("skip_value(tag.wire_type)"));
    }

    #[test]
    fn generates_fixed_width_float_codecs() {
        let source = r#"
            protocol TEST {
                version 1
                message DATA {
                    x: FLOAT32 @ 1
                    y: FLOAT64 @ 2
                }
            }
        "#;

        let result = generate(source).unwrap();

        assert!(result.contains("write_fixed32_field"));
        assert!(result.contains("write_fixed64_field"));
        assert!(result.contains("f32::from_bits"));
        assert!(result.contains("f64::from_bits"));
    }

    #[test]
    fn generates_signed_integer_codecs() {
        let source = r#"
            protocol TEST {
                version 1
                message DATA {
                    value: INT32 @ 1
                }
            }
        "#;

        let result = generate(source).unwrap();

        assert!(result.contains("i32::try_from"));
        assert!(result.contains("IntegerOutOfRange"));
    }

    #[test]
    fn converts_message_names() {
        let source = r#"
            protocol TEST {
                version 1
                message USER_PROFILE {}
            }
        "#;

        let result = generate(source).unwrap();

        assert!(result.contains("pub struct UserProfile"));
    }

    #[test]
    fn protects_rust_keyword_fields() {
        let source = r#"
            protocol TEST {
                version 1
                message DATA {
                    type: TEXT @ 1
                }
            }
        "#;

        let result = generate(source).unwrap();

        assert!(result.contains("pub type_: String"));
    }

    #[test]
    fn detects_generated_message_name_collisions() {
        let source = r#"
            protocol TEST {
                version 1
                message USER_PROFILE {}
                message user_profile {}
            }
        "#;

        let error = generate(source).unwrap_err();

        assert!(error.message.contains("conflicts"));
    }

    #[test]
    fn detects_generated_field_name_collisions() {
        let source = r#"
            protocol TEST {
                version 1
                message DATA {
                    VALUE: UINT32 @ 1
                    value: UINT32 @ 2
                }
            }
        "#;

        let error = generate(source).unwrap_err();

        assert!(error.message.contains("conflicts"));
    }

    #[test]
    fn rejects_invalid_field_ids() {
        let source = r#"
            protocol TEST {
                version 1
                message DATA {
                    value: UINT32 @ 19000
                }
            }
        "#;

        let error = generate(source).unwrap_err();

        assert!(error.message.contains("reserved"));
    }
}
