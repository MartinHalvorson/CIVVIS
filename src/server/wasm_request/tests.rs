//! The browser worker sends strings, including JSON encoded inside the body.

use super::*;

#[test]
fn plain_frame_fields_borrow_the_request_buffer() {
    let frame = br#"{"method":"POST","path":"/step","body":"{}","seed":37}"#;
    let request: WasmRequestEnvelope<'_> = serde_json::from_slice(frame).unwrap();
    assert!(matches!(request.method, Some(Cow::Borrowed("POST"))));
    assert!(matches!(request.path, Some(Cow::Borrowed("/step"))));
    assert!(matches!(request.body, Some(Cow::Borrowed("{}"))));
    assert_eq!(request.seed, Some(37));
}

#[test]
fn escaped_save_body_outlives_the_frame_and_optional_fields_stay_optional() {
    let save = serde_json::json!({"game": "x".repeat(65_537)}).to_string();
    let frame = serde_json::to_vec(&serde_json::json!({"path": "/load", "body": save})).unwrap();
    let request: WasmRequestEnvelope<'_> = serde_json::from_slice(&frame).unwrap();
    assert!(matches!(request.path, Some(Cow::Borrowed("/load"))));
    assert!(matches!(request.body, Some(Cow::Owned(_))));
    let decoded = request.body.unwrap().into_owned();
    drop(frame);
    assert_eq!(decoded, save);

    let poll: WasmRequestEnvelope<'_> =
        serde_json::from_str(r#"{"body":null,"path":"/state"}"#).unwrap();
    assert!(poll.method.is_none() && poll.body.is_none());
    assert!(matches!(poll.path, Some(Cow::Borrowed("/state"))));
}
