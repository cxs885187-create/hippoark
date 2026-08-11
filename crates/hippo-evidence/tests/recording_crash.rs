use hippo_evidence::{EvidenceCodec, EvidenceError};
use hippo_secrets::{KeyPurpose, KeySource, TestKeySource, derive_key};

fn codec() -> EvidenceCodec {
    let master = TestKeySource::new([0x7a; 32]).load_or_create().unwrap();
    EvidenceCodec::new(derive_key(&master, KeyPurpose::Evidence).unwrap())
}

#[test]
fn truncated_recording_object_never_decodes_as_committed_audio() {
    let codec = codec();
    let encoded = codec
        .encode(
            b"subject-demo-a/session-demo/00000000000000000000",
            b"synthetic-audio",
        )
        .expect("encoded chunk");

    for cut in [0, 1, 5, encoded.len() / 2, encoded.len() - 1] {
        let truncated = &encoded.as_slice()[..cut];
        let error = codec
            .decode(
                b"subject-demo-a/session-demo/00000000000000000000",
                truncated,
            )
            .unwrap_err();
        assert!(matches!(
            error,
            EvidenceError::InvalidObject | EvidenceError::AuthenticationFailed
        ));
    }
}

#[test]
fn repeated_recording_encodes_use_fresh_nonce_and_remain_bound_to_aad() {
    let codec = codec();
    let aad = b"subject-demo-a/session-demo/00000000000000000001";
    let first = codec.encode(aad, b"same-synthetic-audio").unwrap();
    let second = codec.encode(aad, b"same-synthetic-audio").unwrap();

    assert_ne!(first.as_slice(), second.as_slice());
    assert_eq!(
        codec.decode(aad, first.as_slice()).unwrap().as_slice(),
        b"same-synthetic-audio"
    );
    assert_eq!(
        codec.decode(aad, second.as_slice()).unwrap().as_slice(),
        b"same-synthetic-audio"
    );
    assert!(matches!(
        codec.decode(
            b"subject-demo-b/session-demo/00000000000000000001",
            first.as_slice()
        ),
        Err(EvidenceError::AuthenticationFailed)
    ));
}

#[test]
fn malformed_recording_object_does_not_expose_plaintext_in_debug_output() {
    let codec = codec();
    let error = codec
        .decode(b"subject-demo-a/session-demo/2", b"not-a-valid-object")
        .unwrap_err();
    let debug = format!("{error:?}");
    let display = error.to_string();

    assert!(!debug.contains("not-a-valid-object"));
    assert!(!display.contains("not-a-valid-object"));
}
