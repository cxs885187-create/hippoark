//! Stateless encrypted evidence object encoding.
//!
//! Filesystem roots, object naming, publication, and reads are owned only by
//! `hippo-ledger`'s `FieldEvidence` aggregate.
//!
//! ```compile_fail
//! use hippo_evidence::EvidenceStore;
//! ```

mod recording_manifest;

use std::fmt;

use aes_gcm::aead::{Aead, KeyInit, Payload};
use aes_gcm::{Aes256Gcm, Nonce};
use hippo_secrets::DerivedKey;
use hmac::{Hmac, Mac};
use sha2::Sha256;
use thiserror::Error;
use zeroize::{Zeroize, ZeroizeOnDrop, Zeroizing};

pub use recording_manifest::{ChunkStatus, CommitReceipt, RecordingManifest};

const MAGIC: &[u8; 4] = b"HPAE";
const VERSION: u8 = 1;
const NONCE_LENGTH: usize = 12;
const TAG_LENGTH: usize = 16;
const HEADER_LENGTH: usize = MAGIC.len() + 1 + NONCE_LENGTH;
pub const MAX_AUDIO_CHUNK_BYTES: usize = 8 * 1024 * 1024;
pub const MAX_ENCODED_OBJECT_BYTES: usize = MAX_AUDIO_CHUNK_BYTES + HEADER_LENGTH + TAG_LENGTH;

#[derive(Clone, Copy, Debug, Eq, Error, PartialEq)]
pub enum EvidenceError {
    #[error("empty audio chunks are not accepted")]
    EmptyAudio,
    #[error("audio chunk exceeds the evidence size limit")]
    ChunkTooLarge,
    #[error("evidence encryption failed")]
    Encryption,
    #[error("evidence authentication failed")]
    AuthenticationFailed,
    #[error("evidence object format is invalid")]
    InvalidObject,
}

/// A path-independent AES-256-GCM evidence object codec.
pub struct EvidenceCodec {
    key: DerivedKey,
}

impl EvidenceCodec {
    pub fn new(key: DerivedKey) -> Self {
        Self { key }
    }

    pub fn encode(&self, aad: &[u8], plaintext: &[u8]) -> Result<SensitiveBytes, EvidenceError> {
        if plaintext.len() > MAX_AUDIO_CHUNK_BYTES {
            return Err(EvidenceError::ChunkTooLarge);
        }
        let mut nonce = [0_u8; NONCE_LENGTH];
        getrandom::fill(&mut nonce).map_err(|_| EvidenceError::Encryption)?;
        let cipher = Aes256Gcm::new_from_slice(self.key.as_bytes())
            .map_err(|_| EvidenceError::Encryption)?;
        let ciphertext = encrypt_zeroizing(&cipher, &nonce, plaintext, aad)?;
        let mut encoded = Zeroizing::new(Vec::with_capacity(HEADER_LENGTH + ciphertext.len()));
        encoded.extend_from_slice(MAGIC);
        encoded.push(VERSION);
        encoded.extend_from_slice(&nonce);
        encoded.extend_from_slice(&ciphertext);
        Ok(SensitiveBytes { bytes: encoded })
    }

    pub fn decode(&self, aad: &[u8], encoded: &[u8]) -> Result<SensitiveBytes, EvidenceError> {
        if encoded.len() > MAX_ENCODED_OBJECT_BYTES {
            return Err(EvidenceError::ChunkTooLarge);
        }
        if encoded.len() < HEADER_LENGTH + TAG_LENGTH
            || encoded.get(..MAGIC.len()) != Some(MAGIC.as_slice())
            || encoded.get(MAGIC.len()) != Some(&VERSION)
        {
            return Err(EvidenceError::InvalidObject);
        }
        let nonce = encoded
            .get(MAGIC.len() + 1..HEADER_LENGTH)
            .ok_or(EvidenceError::InvalidObject)?;
        let ciphertext = encoded
            .get(HEADER_LENGTH..)
            .ok_or(EvidenceError::InvalidObject)?;
        let cipher = Aes256Gcm::new_from_slice(self.key.as_bytes())
            .map_err(|_| EvidenceError::Encryption)?;
        cipher
            .decrypt(
                Nonce::from_slice(nonce),
                Payload {
                    msg: ciphertext,
                    aad,
                },
            )
            .map(SensitiveBytes::new)
            .map_err(|_| EvidenceError::AuthenticationFailed)
    }

    pub fn key_fingerprint(&self) -> Result<[u8; 32], EvidenceError> {
        let mut fingerprint = <Hmac<Sha256> as Mac>::new_from_slice(self.key.as_bytes())
            .map_err(|_| EvidenceError::Encryption)?;
        fingerprint.update(b"hippoark/evidence-store-binding/key-fingerprint/v1");
        Ok(fingerprint.finalize().into_bytes().into())
    }
}

impl fmt::Debug for EvidenceCodec {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("EvidenceCodec(REDACTED)")
    }
}

pub struct SensitiveBytes {
    bytes: Zeroizing<Vec<u8>>,
}

impl SensitiveBytes {
    pub fn new(bytes: Vec<u8>) -> Self {
        Self {
            bytes: Zeroizing::new(bytes),
        }
    }

    pub fn as_slice(&self) -> &[u8] {
        &self.bytes
    }

    pub fn len(&self) -> usize {
        self.bytes.len()
    }

    pub fn is_empty(&self) -> bool {
        self.bytes.is_empty()
    }
}

impl Zeroize for SensitiveBytes {
    fn zeroize(&mut self) {
        self.bytes.zeroize();
    }
}

impl ZeroizeOnDrop for SensitiveBytes {}

impl Drop for SensitiveBytes {
    fn drop(&mut self) {
        self.zeroize();
    }
}

impl fmt::Debug for SensitiveBytes {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("SensitiveBytes(REDACTED)")
    }
}

fn encrypt_zeroizing(
    cipher: &Aes256Gcm,
    nonce: &[u8; NONCE_LENGTH],
    plaintext: &[u8],
    aad: &[u8],
) -> Result<Zeroizing<Vec<u8>>, EvidenceError> {
    cipher
        .encrypt(
            Nonce::from_slice(nonce),
            Payload {
                msg: plaintext,
                aad,
            },
        )
        .map(Zeroizing::new)
        .map_err(|_| EvidenceError::Encryption)
}

#[cfg(test)]
mod tests {
    use hippo_secrets::{KeyPurpose, KeySource, TestKeySource, derive_key};

    use super::*;

    fn codec(key: [u8; 32]) -> EvidenceCodec {
        let master = TestKeySource::new(key).load_or_create().unwrap();
        EvidenceCodec::new(derive_key(&master, KeyPurpose::Evidence).unwrap())
    }

    #[test]
    fn codec_round_trip_binds_ciphertext_to_aad() {
        let codec = codec([0x31; 32]);
        let encoded = codec.encode(b"subject/session/0", b"audio").unwrap();

        let plaintext = codec
            .decode(b"subject/session/0", encoded.as_slice())
            .unwrap();

        assert_eq!(plaintext.as_slice(), b"audio");
        assert!(matches!(
            codec.decode(b"subject/session/1", encoded.as_slice()),
            Err(EvidenceError::AuthenticationFailed)
        ));
    }

    #[test]
    fn wrong_key_and_tampering_never_return_plaintext() {
        let primary = codec([0x41; 32]);
        let wrong = codec([0x42; 32]);
        let mut encoded = primary.encode(b"identity", b"audio").unwrap();

        assert!(matches!(
            wrong.decode(b"identity", encoded.as_slice()),
            Err(EvidenceError::AuthenticationFailed)
        ));
        let last = encoded.bytes.len() - 1;
        encoded.bytes[last] ^= 1;
        assert!(matches!(
            primary.decode(b"identity", encoded.as_slice()),
            Err(EvidenceError::AuthenticationFailed)
        ));
    }

    #[test]
    fn ciphertext_and_plaintext_owned_buffers_are_zeroizing() {
        fn assert_sensitive<T: Zeroize + ZeroizeOnDrop>() {}
        assert_sensitive::<SensitiveBytes>();

        let cipher = Aes256Gcm::new_from_slice(&[0x42; 32]).unwrap();
        let ciphertext =
            encrypt_zeroizing(&cipher, &[0x24; NONCE_LENGTH], b"audio", b"identity").unwrap();
        let _: &Zeroizing<Vec<u8>> = &ciphertext;
    }

    #[test]
    fn malformed_and_oversized_objects_are_rejected_before_decryption() {
        let codec = codec([0x51; 32]);
        assert_eq!(
            codec.decode(b"identity", b"not-an-object").unwrap_err(),
            EvidenceError::InvalidObject
        );
        let oversized = vec![0_u8; MAX_ENCODED_OBJECT_BYTES + 1];
        assert_eq!(
            codec.decode(b"identity", &oversized).unwrap_err(),
            EvidenceError::ChunkTooLarge
        );
    }
}
