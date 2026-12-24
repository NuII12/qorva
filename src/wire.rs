use std::fmt;

pub const MAX_FIELD_NUMBER: u32 = (1 << 29) - 1;
pub const MAX_FIELD_LENGTH: usize = i32::MAX as usize;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum WireType {
    Varint = 0,
    Fixed64 = 1,
    LengthDelimited = 2,
    Fixed32 = 5,
}

impl TryFrom<u8> for WireType {
    type Error = WireError;

    fn try_from(value: u8) -> Result<Self, Self::Error> {
        match value {
            0 => Ok(Self::Varint),
            1 => Ok(Self::Fixed64),
            2 => Ok(Self::LengthDelimited),
            5 => Ok(Self::Fixed32),
            3 | 4 => Err(WireError::UnsupportedGroupWireType(value)),
            other => Err(WireError::InvalidWireType(other)),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Tag {
    pub field_number: u32,
    pub wire_type: WireType,
}

pub fn expect_wire_type(tag: Tag, expected: WireType) -> Result<(), WireError> {
    if tag.wire_type != expected {
        return Err(WireError::UnexpectedWireType {
            field_number: tag.field_number,
            expected,
            actual: tag.wire_type,
        });
    }

    Ok(())
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WireError {
    UnexpectedEof,
    VarintOverflow,
    InvalidFieldNumber(u32),
    FieldNumberOverflow,
    ReservedFieldNumber(u32),
    InvalidWireType(u8),
    UnsupportedGroupWireType(u8),
    LengthTooLarge(usize),
    LengthOverflow,
    UnexpectedWireType {
        field_number: u32,
        expected: WireType,
        actual: WireType,
    },
    IntegerOutOfRange {
        field_number: u32,
        target: &'static str,
    },
    InvalidUtf8 {
        field_number: u32,
    },
}

impl fmt::Display for WireError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::UnexpectedEof => write!(f, "unexpected end of input"),
            Self::VarintOverflow => write!(f, "varint exceeds 64 bits"),
            Self::FieldNumberOverflow => write!(f, "field number exceeds the supported range"),
            Self::InvalidFieldNumber(number) => {
                write!(f, "invalid field number {}", number)
            }
            Self::ReservedFieldNumber(number) => {
                write!(f, "field number {} is reserved", number)
            }
            Self::InvalidWireType(value) => {
                write!(f, "invalid wire type {}", value)
            }
            Self::UnsupportedGroupWireType(value) => {
                write!(f, "group wire type {} is not supported", value)
            }
            Self::LengthTooLarge(length) => {
                write!(f, "length {} exceeds the supported limit", length)
            }
            Self::LengthOverflow => {
                write!(f, "length cannot be represented on this platform")
            }
            Self::UnexpectedWireType {
                field_number,
                expected,
                actual,
            } => write!(
                f,
                "field {}: expected wire type {:?}, got {:?}",
                field_number, expected, actual
            ),
            Self::IntegerOutOfRange {
                field_number,
                target,
            } => write!(
                f,
                "field {}: value is outside the range of {}",
                field_number, target
            ),
            Self::InvalidUtf8 { field_number } => {
                write!(f, "field {} contains invalid UTF-8", field_number)
            }
        }
    }
}

impl std::error::Error for WireError {}

pub fn validate_field_number(number: u32) -> Result<(), WireError> {
    if number == 0 || number > MAX_FIELD_NUMBER {
        return Err(WireError::InvalidFieldNumber(number));
    }

    if (19_000..=19_999).contains(&number) {
        return Err(WireError::ReservedFieldNumber(number));
    }

    Ok(())
}

pub fn encode_varint(mut value: u64, output: &mut Vec<u8>) {
    while value >= 0x80 {
        output.push((value as u8 & 0x7f) | 0x80);
        value >>= 7;
    }

    output.push(value as u8);
}

pub fn encode_tag(
    field_number: u32,
    wire_type: WireType,
    output: &mut Vec<u8>,
) -> Result<(), WireError> {
    validate_field_number(field_number)?;

    let key = ((field_number as u64) << 3) | wire_type as u64;
    encode_varint(key, output);

    Ok(())
}

pub fn write_varint_field(
    output: &mut Vec<u8>,
    field_number: u32,
    value: u64,
) -> Result<(), WireError> {
    encode_tag(field_number, WireType::Varint, output)?;
    encode_varint(value, output);
    Ok(())
}

pub fn write_fixed32_field(
    output: &mut Vec<u8>,
    field_number: u32,
    value: u32,
) -> Result<(), WireError> {
    encode_tag(field_number, WireType::Fixed32, output)?;
    output.extend_from_slice(&value.to_le_bytes());
    Ok(())
}

pub fn write_fixed64_field(
    output: &mut Vec<u8>,
    field_number: u32,
    value: u64,
) -> Result<(), WireError> {
    encode_tag(field_number, WireType::Fixed64, output)?;
    output.extend_from_slice(&value.to_le_bytes());
    Ok(())
}

pub fn write_bytes_field(
    output: &mut Vec<u8>,
    field_number: u32,
    value: &[u8],
) -> Result<(), WireError> {
    if value.len() > MAX_FIELD_LENGTH {
        return Err(WireError::LengthTooLarge(value.len()));
    }

    encode_tag(field_number, WireType::LengthDelimited, output)?;
    encode_varint(value.len() as u64, output);
    output.extend_from_slice(value);

    Ok(())
}

pub struct WireReader<'a> {
    input: &'a [u8],
    cursor: usize,
}

impl<'a> WireReader<'a> {
    pub fn new(input: &'a [u8]) -> Self {
        Self { input, cursor: 0 }
    }

    pub fn position(&self) -> usize {
        self.cursor
    }

    pub fn is_at_end(&self) -> bool {
        self.cursor == self.input.len()
    }

    pub fn read_varint(&mut self) -> Result<u64, WireError> {
        let mut result = 0u64;

        for index in 0..10 {
            let byte = *self
                .input
                .get(self.cursor)
                .ok_or(WireError::UnexpectedEof)?;

            self.cursor += 1;

            if index == 9 && byte > 1 {
                return Err(WireError::VarintOverflow);
            }

            result |= ((byte & 0x7f) as u64) << (index * 7);

            if byte & 0x80 == 0 {
                return Ok(result);
            }
        }

        Err(WireError::VarintOverflow)
    }

    pub fn read_tag(&mut self) -> Result<Option<Tag>, WireError> {
        if self.is_at_end() {
            return Ok(None);
        }

        let key = self.read_varint()?;
        let field_number = u32::try_from(key >> 3).map_err(|_| WireError::FieldNumberOverflow)?;
        let wire_value = (key & 0x07) as u8;

        validate_field_number(field_number)?;

        let wire_type = WireType::try_from(wire_value)?;

        Ok(Some(Tag {
            field_number,
            wire_type,
        }))
    }

    pub fn read_fixed32(&mut self) -> Result<u32, WireError> {
        let bytes = self.read_exact(4)?;
        Ok(u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]))
    }

    pub fn read_fixed64(&mut self) -> Result<u64, WireError> {
        let bytes = self.read_exact(8)?;
        Ok(u64::from_le_bytes([
            bytes[0], bytes[1], bytes[2], bytes[3], bytes[4], bytes[5], bytes[6], bytes[7],
        ]))
    }

    pub fn read_length_delimited(&mut self) -> Result<&'a [u8], WireError> {
        let length = usize::try_from(self.read_varint()?).map_err(|_| WireError::LengthOverflow)?;

        if length > MAX_FIELD_LENGTH {
            return Err(WireError::LengthTooLarge(length));
        }

        self.read_exact(length)
    }

    pub fn skip_value(&mut self, wire_type: WireType) -> Result<(), WireError> {
        match wire_type {
            WireType::Varint => {
                self.read_varint()?;
            }
            WireType::Fixed64 => {
                self.read_exact(8)?;
            }
            WireType::LengthDelimited => {
                self.read_length_delimited()?;
            }
            WireType::Fixed32 => {
                self.read_exact(4)?;
            }
        }

        Ok(())
    }

    fn read_exact(&mut self, length: usize) -> Result<&'a [u8], WireError> {
        let end = self
            .cursor
            .checked_add(length)
            .ok_or(WireError::LengthOverflow)?;

        let bytes = self
            .input
            .get(self.cursor..end)
            .ok_or(WireError::UnexpectedEof)?;

        self.cursor = end;

        Ok(bytes)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn encodes_known_varint() {
        let mut output = Vec::new();
        encode_varint(150, &mut output);

        assert_eq!(output, vec![0x96, 0x01]);
    }

    #[test]
    fn decodes_known_varint() {
        let mut reader = WireReader::new(&[0x96, 0x01]);

        assert_eq!(reader.read_varint().unwrap(), 150);
        assert!(reader.is_at_end());
    }

    #[test]
    fn round_trips_maximum_u64() {
        let mut output = Vec::new();
        encode_varint(u64::MAX, &mut output);

        let mut reader = WireReader::new(&output);

        assert_eq!(reader.read_varint().unwrap(), u64::MAX);
    }

    #[test]
    fn detects_truncated_varint() {
        let mut reader = WireReader::new(&[0x80]);

        assert_eq!(reader.read_varint(), Err(WireError::UnexpectedEof));
    }

    #[test]
    fn detects_varint_overflow() {
        let input = [0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0x02];

        let mut reader = WireReader::new(&input);

        assert_eq!(reader.read_varint(), Err(WireError::VarintOverflow));
    }

    #[test]
    fn encodes_known_field_tag() {
        let mut output = Vec::new();

        encode_tag(1, WireType::Varint, &mut output).unwrap();

        assert_eq!(output, vec![0x08]);
    }

    #[test]
    fn reads_field_tag() {
        let mut reader = WireReader::new(&[0x08, 0x96, 0x01]);

        let tag = reader.read_tag().unwrap().unwrap();

        assert_eq!(tag.field_number, 1);
        assert_eq!(tag.wire_type, WireType::Varint);
        assert_eq!(reader.read_varint().unwrap(), 150);
    }

    #[test]
    fn encodes_known_text_field() {
        let mut output = Vec::new();

        write_bytes_field(&mut output, 2, b"testing").unwrap();

        assert_eq!(
            output,
            vec![0x12, 0x07, b't', b'e', b's', b't', b'i', b'n', b'g']
        );
    }

    #[test]
    fn reads_length_delimited_value() {
        let mut reader = WireReader::new(&[0x12, 0x07, b't', b'e', b's', b't', b'i', b'n', b'g']);

        let tag = reader.read_tag().unwrap().unwrap();

        assert_eq!(tag.wire_type, WireType::LengthDelimited);
        assert_eq!(reader.read_length_delimited().unwrap(), b"testing");
    }

    #[test]
    fn writes_and_reads_fixed32() {
        let mut output = Vec::new();

        write_fixed32_field(&mut output, 1, 0x12345678).unwrap();

        let mut reader = WireReader::new(&output);
        let tag = reader.read_tag().unwrap().unwrap();

        assert_eq!(tag.wire_type, WireType::Fixed32);
        assert_eq!(reader.read_fixed32().unwrap(), 0x12345678);
    }

    #[test]
    fn writes_and_reads_fixed64() {
        let mut output = Vec::new();

        write_fixed64_field(&mut output, 1, 0x123456789abcdef0).unwrap();

        let mut reader = WireReader::new(&output);
        let tag = reader.read_tag().unwrap().unwrap();

        assert_eq!(tag.wire_type, WireType::Fixed64);
        assert_eq!(reader.read_fixed64().unwrap(), 0x123456789abcdef0);
    }

    #[test]
    fn skips_unknown_varint_field() {
        let mut reader = WireReader::new(&[0x08, 0x96, 0x01, 0x10, 0x01]);

        let first = reader.read_tag().unwrap().unwrap();
        reader.skip_value(first.wire_type).unwrap();

        let second = reader.read_tag().unwrap().unwrap();

        assert_eq!(second.field_number, 2);
        assert_eq!(reader.read_varint().unwrap(), 1);
    }

    #[test]
    fn skips_unknown_length_delimited_field() {
        let mut reader = WireReader::new(&[0x0a, 0x03, b'a', b'b', b'c', 0x10, 0x01]);

        let first = reader.read_tag().unwrap().unwrap();
        reader.skip_value(first.wire_type).unwrap();

        let second = reader.read_tag().unwrap().unwrap();

        assert_eq!(second.field_number, 2);
        assert_eq!(reader.read_varint().unwrap(), 1);
    }

    #[test]
    fn rejects_zero_field_number() {
        let mut output = Vec::new();

        assert_eq!(
            encode_tag(0, WireType::Varint, &mut output),
            Err(WireError::InvalidFieldNumber(0))
        );
    }

    #[test]
    fn rejects_reserved_field_number() {
        let mut output = Vec::new();

        assert_eq!(
            encode_tag(19_000, WireType::Varint, &mut output),
            Err(WireError::ReservedFieldNumber(19_000))
        );
    }

    #[test]
    fn rejects_field_number_above_limit() {
        let mut output = Vec::new();

        assert_eq!(
            encode_tag(MAX_FIELD_NUMBER + 1, WireType::Varint, &mut output),
            Err(WireError::InvalidFieldNumber(MAX_FIELD_NUMBER + 1))
        );
    }

    #[test]
    fn rejects_unsupported_group_wire_types() {
        let mut reader = WireReader::new(&[0x0b]);

        assert_eq!(
            reader.read_tag(),
            Err(WireError::UnsupportedGroupWireType(3))
        );
    }

    #[test]
    fn rejects_invalid_wire_types() {
        let mut reader = WireReader::new(&[0x0e]);

        assert_eq!(reader.read_tag(), Err(WireError::InvalidWireType(6)));
    }

    #[test]
    fn rejects_truncated_fixed32() {
        let mut reader = WireReader::new(&[0x01, 0x02]);

        assert_eq!(reader.read_fixed32(), Err(WireError::UnexpectedEof));
    }

    #[test]
    fn rejects_truncated_length_delimited_value() {
        let mut reader = WireReader::new(&[0x05, b'a', b'b']);

        assert_eq!(
            reader.read_length_delimited(),
            Err(WireError::UnexpectedEof)
        );
    }

    #[test]
    fn reads_empty_message() {
        let mut reader = WireReader::new(&[]);

        assert_eq!(reader.read_tag().unwrap(), None);
        assert!(reader.is_at_end());
    }
}

#[cfg(test)]
mod overflow_tests {
    use super::*;

    #[test]
    fn rejects_field_number_that_overflows_u32() {
        let input = [0x80, 0x80, 0x80, 0x80, 0x80, 0x10];

        let mut reader = WireReader::new(&input);

        assert_eq!(reader.read_tag(), Err(WireError::FieldNumberOverflow));
    }

    #[test]
    fn rejects_field_number_above_protocol_limit() {
        let mut output = Vec::new();
        let value = MAX_FIELD_NUMBER + 1;

        encode_varint((value as u64) << 3, &mut output);

        let mut reader = WireReader::new(&output);

        assert_eq!(reader.read_tag(), Err(WireError::InvalidFieldNumber(value)));
    }
}
