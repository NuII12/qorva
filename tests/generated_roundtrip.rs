mod pulse {
    include!("../generated/pulse.rs");
}

mod all_types {
    include!("../generated/all_types.rs");
}

use qorva::wire::{WireError, write_bytes_field, write_varint_field};

#[test]
fn connect_round_trip() {
    let original = pulse::Connect {
        client_id: 42,
        username: "Qorvix".to_string(),
    };

    let encoded = original.encode().unwrap();
    let decoded = pulse::Connect::decode(&encoded).unwrap();

    assert_eq!(decoded, original);
}

#[test]
fn response_round_trip() {
    let original = pulse::Response {
        session_id: 98765,
        accepted: true,
    };

    let encoded = original.encode().unwrap();
    let decoded = pulse::Response::decode(&encoded).unwrap();

    assert_eq!(decoded, original);
}

#[test]
fn matches_known_wire_format() {
    let message = pulse::Connect {
        client_id: 150,
        username: "testing".to_string(),
    };

    let encoded = message.encode().unwrap();

    assert_eq!(
        encoded,
        vec![
            0x08, 0x96, 0x01, 0x12, 0x07, b't', b'e', b's', b't', b'i', b'n', b'g',
        ]
    );
}

#[test]
fn round_trips_all_supported_types() {
    let original = all_types::Sample {
        u8_value: u8::MAX,
        u16_value: u16::MAX,
        u32_value: u32::MAX,
        u64_value: u64::MAX,

        i8_value: i8::MIN,
        i16_value: i16::MIN,
        i32_value: i32::MIN,
        i64_value: i64::MIN,

        float32_value: -12.5,
        float64_value: 123.25,

        bool_value: true,
        text_value: "QORVA protocol runtime".to_string(),
        bytes_value: vec![0x00, 0x01, 0xff, 0x7f],
    };

    let encoded = original.encode().unwrap();
    let decoded = all_types::Sample::decode(&encoded).unwrap();

    assert_eq!(decoded, original);
}

#[test]
fn missing_fields_use_defaults() {
    let decoded = pulse::Connect::decode(&[]).unwrap();

    assert_eq!(decoded.client_id, 0);
    assert_eq!(decoded.username, "");
}

#[test]
fn unknown_fields_are_skipped() {
    let original = pulse::Connect {
        client_id: 42,
        username: "Qorvix".to_string(),
    };

    let mut encoded = original.encode().unwrap();

    write_varint_field(&mut encoded, 99, 12345).unwrap();

    let decoded = pulse::Connect::decode(&encoded).unwrap();

    assert_eq!(decoded, original);
}

#[test]
fn duplicate_fields_use_last_value() {
    let mut encoded = Vec::new();

    write_varint_field(&mut encoded, 1, 10).unwrap();
    write_varint_field(&mut encoded, 1, 20).unwrap();

    let decoded = pulse::Connect::decode(&encoded).unwrap();

    assert_eq!(decoded.client_id, 20);
}

#[test]
fn wrong_wire_type_is_rejected() {
    let mut encoded = Vec::new();

    write_bytes_field(&mut encoded, 1, b"wrong type").unwrap();

    let result = pulse::Connect::decode(&encoded);

    assert!(matches!(result, Err(WireError::UnexpectedWireType { .. })));
}

#[test]
fn invalid_utf8_is_rejected() {
    let mut encoded = Vec::new();

    write_bytes_field(&mut encoded, 2, &[0xff, 0xfe]).unwrap();

    let result = pulse::Connect::decode(&encoded);

    assert_eq!(result, Err(WireError::InvalidUtf8 { field_number: 2 }));
}

#[test]
fn truncated_message_is_rejected() {
    let result = pulse::Connect::decode(&[0x08, 0x80]);

    assert_eq!(result, Err(WireError::UnexpectedEof));
}

#[test]
fn generated_protocol_metadata_is_available() {
    assert_eq!(pulse::PROTOCOL_NAME, "PULSE");
    assert_eq!(pulse::PROTOCOL_VERSION, 1);

    assert_eq!(all_types::PROTOCOL_NAME, "ALL_TYPES");
    assert_eq!(all_types::PROTOCOL_VERSION, 1);
}

mod repeated {
    include!("../generated/repeated.rs");
}

#[test]
fn repeated_fields_round_trip() {
    let original = repeated::Data {
        numbers: vec![10, 20, 30],
        names: vec!["Alice".into(), "Bob".into()],
        payloads: vec![vec![1, 2], vec![3, 4]],
    };

    let encoded = original.encode().unwrap();
    let decoded = repeated::Data::decode(&encoded).unwrap();

    assert_eq!(decoded, original);
}

#[test]
fn empty_repeated_fields_round_trip() {
    let original = repeated::Data {
        numbers: vec![],
        names: vec![],
        payloads: vec![],
    };

    let encoded = original.encode().unwrap();
    let decoded = repeated::Data::decode(&encoded).unwrap();

    assert_eq!(decoded, original);
}
