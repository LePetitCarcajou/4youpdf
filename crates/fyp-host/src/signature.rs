//! Who made a module: the signature next to it, checked offline (ADR 0003).
//!
//! `module.minisig` is a minisign signature by the key of the project. It
//! covers one message made of both files, [`message`], so that neither the
//! code nor the permissions of the manifest can change without it, and a
//! signed manifest cannot be paired with the code of another module. The
//! host rebuilds the message from the files it is about to use: nothing
//! says what was signed but the bytes themselves.
//!
//! `tools/sign_modules.py` writes the same message and has minisign sign it.

use minisign_verify::{Error, PublicKey, Signature};

/// File holding a module's signature, next to its `manifest.toml`.
pub const SIGNATURE_FILE: &str = "module.minisig";

/// Largest `module.minisig` the host reads. A real one is about 300 bytes.
pub(crate) const MAX_SIGNATURE_BYTES: u64 = 4 << 10;

/// The public key of the project, as the second line of `4youpdf.pub`
/// gives it: an Ed25519 key, which starts with `RW`. The secret half never
/// leaves its owner's computer. A build that holds `None` accepts no module as
/// signed.
const PROJECT_KEY: Option<&str> = Some("RWSK+bw9RZfyp8cFaS7SNxhBVPLOUehpfQwfnCC36OJ6e5LJuwx7VWWc");

/// First bytes of the signed message. The key of the project may sign other
/// things one day: none of them starts like this. A change of the layout
/// changes the number.
const MESSAGE_HEADER: &[u8] = b"4youpdf-module-v1\n";

/// Why a module does not count as signed by the project.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum SignatureProblem {
    /// No `module.minisig` next to the manifest.
    #[error("it is not signed")]
    Missing,
    /// `module.minisig` is not a signature the host reads: too large, not
    /// text, damaged, or in the old format without prehashing.
    #[error("its module.minisig is not a readable signature")]
    Malformed,
    /// This build holds no project key to check the signature against.
    #[error("this build holds no project key to check its signature")]
    NoProjectKey,
    /// The signature names another key than the project's.
    #[error("it is signed by another key than the project's")]
    OtherKey,
    /// The signature does not match: the manifest, the code or the
    /// signature changed, or was forged.
    #[error("its signature does not match its files")]
    Mismatch,
}

/// The project's key, if this build holds one.
pub(crate) fn project_key() -> Option<PublicKey> {
    // A key that does not decode is no key: nothing passes. A test keeps
    // that from happening.
    PROJECT_KEY.and_then(|key| PublicKey::from_base64(key).ok())
}

/// The signed message, in the pieces to hash: the header, then the manifest
/// and the code, each after its length in bytes (64 bits, little-endian).
/// The lengths leave one way only to cut the message in two files.
fn message<'a>(manifest: &'a [u8], wasm: &'a [u8], lengths: &'a [[u8; 8]; 2]) -> [&'a [u8]; 5] {
    [MESSAGE_HEADER, &lengths[0], manifest, &lengths[1], wasm]
}

fn length(bytes: &[u8]) -> [u8; 8] {
    // usize is at most 64 bits on every target of Rust.
    u64::try_from(bytes.len()).unwrap_or(u64::MAX).to_le_bytes()
}

/// Whether `signature`, the content of `module.minisig` if there is one, is
/// that of `key` over these very files.
pub(crate) fn verify(
    key: Option<&PublicKey>,
    manifest: &[u8],
    wasm: &[u8],
    signature: Option<&[u8]>,
) -> Result<(), SignatureProblem> {
    let text = signature.ok_or(SignatureProblem::Missing)?;
    let signature = std::str::from_utf8(text)
        .ok()
        .and_then(|text| Signature::decode(text).ok())
        .ok_or(SignatureProblem::Malformed)?;
    let key = key.ok_or(SignatureProblem::NoProjectKey)?;
    let problem = |e: Error| match e {
        Error::UnexpectedKeyId | Error::UnexpectedAlgorithm => SignatureProblem::OtherKey,
        Error::UnsupportedLegacyMode => SignatureProblem::Malformed,
        _ => SignatureProblem::Mismatch,
    };
    let mut verifier = key.verify_stream(&signature).map_err(problem)?;
    for piece in message(manifest, wasm, &[length(manifest), length(wasm)]) {
        verifier.update(piece);
    }
    verifier.finalize().map_err(problem)
}

#[cfg(test)]
#[allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]
pub(crate) mod tests {
    use super::*;
    use std::path::{Path, PathBuf};

    pub(crate) fn fixtures() -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures/signed-modules")
    }

    /// The throwaway test key, whose secret half is public.
    pub(crate) fn test_key() -> PublicKey {
        PublicKey::from_file(fixtures().join("throwaway-test-key.pub")).unwrap()
    }

    fn read(rel: &str) -> Vec<u8> {
        std::fs::read(fixtures().join(rel)).unwrap_or_else(|e| panic!("{rel}: {e}"))
    }

    /// Manifest, code and signature of a signed fixture.
    fn module(name: &str) -> [Vec<u8>; 3] {
        ["manifest.toml", "module.wasm", SIGNATURE_FILE].map(|f| read(&format!("{name}/{f}")))
    }

    fn check(manifest: &[u8], wasm: &[u8], signature: &[u8]) -> Result<(), SignatureProblem> {
        verify(Some(&test_key()), manifest, wasm, Some(signature))
    }

    /// minisign 2 makes a post-quantum key unless told otherwise. It decodes
    /// as well, but its signatures are over [`MAX_SIGNATURE_BYTES`].
    fn is_ed25519(key: &str) -> bool {
        key.starts_with("RW") && PublicKey::from_base64(key).is_ok()
    }

    #[test]
    fn the_project_key_is_valid_and_is_not_the_test_key() {
        let post_quantum = "U0wBI0VniavN7yAhIiMkJSYnKCkqKywtLi+ZDOYph5KxKIRqjko6aJVM";
        assert!(PublicKey::from_base64(post_quantum).is_ok());
        assert!(!is_ed25519(post_quantum));
        assert!(PROJECT_KEY.is_some_and(is_ed25519));
        assert!(project_key().is_some());
        if let Some(key) = project_key() {
            let published = String::from_utf8(read("throwaway-test-key.pub")).unwrap();
            let line = published.lines().nth(1).unwrap();
            assert!(key != PublicKey::from_base64(line).unwrap());
        }
    }

    /// The same bytes as `test_sign_modules.py` expects of the script.
    #[test]
    fn the_signed_message_frames_both_files() {
        let (manifest, wasm) = (b"abc".as_slice(), b"\0asm".as_slice());
        let lengths = [length(manifest), length(wasm)];
        assert_eq!(
            message(manifest, wasm, &lengths).concat(),
            b"4youpdf-module-v1\n\x03\0\0\0\0\0\0\0abc\x04\0\0\0\0\0\0\0\0asm"
        );
    }

    #[test]
    fn a_signature_covers_every_byte_of_both_files() {
        let [manifest, wasm, signature] = module("merge");
        assert_eq!(check(&manifest, &wasm, &signature), Ok(()));
        for at in 0..manifest.len() {
            let mut changed = manifest.clone();
            changed[at] ^= 1;
            let result = check(&changed, &wasm, &signature);
            assert_eq!(result, Err(SignatureProblem::Mismatch), "manifest, {at}");
        }
        for at in 0..wasm.len() {
            let mut changed = wasm.clone();
            changed[at] ^= 1;
            let result = check(&manifest, &changed, &signature);
            assert_eq!(result, Err(SignatureProblem::Mismatch), "code, {at}");
        }
        // Bytes moved from one file to the other.
        let mut longer = manifest.clone();
        longer.push(wasm[0]);
        assert_eq!(
            check(&longer, &wasm[1..], &signature),
            Err(SignatureProblem::Mismatch)
        );
    }

    /// Every byte of lines 2 to 4. The first line, the « untrusted
    /// comment », and anything after the fourth are not signed, and the host
    /// neither uses nor shows them.
    #[test]
    fn a_changed_signature_is_refused() {
        let [manifest, wasm, signature] = module("merge");
        let first_line = signature.iter().position(|&b| b == b'\n').unwrap() + 1;
        let end = signature.trim_ascii_end().len();
        for at in first_line..end {
            let mut changed = signature.clone();
            changed[at] ^= 1;
            assert!(check(&manifest, &wasm, &changed).is_err(), "byte {at}");
        }
        for len in 0..end {
            assert!(check(&manifest, &wasm, &signature[..len]).is_err(), "{len}");
        }
        let text = String::from_utf8(signature).unwrap();
        let comment = text.replace("org.fouryoupdf.merge", "org.fouryoupdf.other");
        assert!(comment != text);
        assert_eq!(
            check(&manifest, &wasm, comment.as_bytes()),
            Err(SignatureProblem::Mismatch)
        );
    }

    #[test]
    fn signed_modules_cannot_exchange_their_files() {
        let [manifest, wasm, signature] = module("merge");
        let [other_manifest, other_wasm, other_signature] = module("second");
        assert_eq!(
            check(&other_manifest, &other_wasm, &other_signature),
            Ok(())
        );
        for (manifest, wasm, signature) in [
            (&manifest, &wasm, &other_signature),
            (&manifest, &other_wasm, &signature),
            (&manifest, &other_wasm, &other_signature),
            (&other_manifest, &wasm, &signature),
            (&other_manifest, &wasm, &other_signature),
        ] {
            assert_eq!(
                check(manifest, wasm, signature),
                Err(SignatureProblem::Mismatch)
            );
        }
    }

    #[test]
    fn only_the_signature_of_the_right_key_counts() {
        let [manifest, wasm, signature] = module("merge");
        assert_eq!(
            check(&manifest, &wasm, &read("merge-by-other-key.minisig")),
            Err(SignatureProblem::OtherKey)
        );
        assert_eq!(
            verify(None, &manifest, &wasm, Some(&signature)),
            Err(SignatureProblem::NoProjectKey)
        );
        assert_eq!(
            verify(Some(&test_key()), &manifest, &wasm, None),
            Err(SignatureProblem::Missing)
        );
    }

    #[test]
    fn hostile_signature_files_are_refused_without_a_panic() {
        let [manifest, wasm, signature] = module("merge");
        let text = String::from_utf8(signature.clone()).unwrap();
        let mut lines: Vec<&str> = text.lines().collect();
        lines[2] = "trusted comment: é\u{202e}\0";
        let odd_comment = lines.join("\n");
        assert!(check(&manifest, &wasm, odd_comment.as_bytes()).is_err());
        let hostile: [&[u8]; 8] = [
            b"",
            b"\n\n\n\n",
            b"\xff\xfe\0\0",
            &[0; 4096],
            &b"A".repeat(4096),
            "untrusted comment: \u{e9}\n\u{e9}\ntrusted comment: \n\n".as_bytes(),
            b"untrusted comment: x\nRUQ=\ntrusted comment: x\nAA==\n",
            b"untrusted comment: x\nRUQ\ntrusted comm",
        ];
        for bytes in hostile {
            assert_eq!(
                check(&manifest, &wasm, bytes),
                Err(SignatureProblem::Malformed)
            );
        }
        // The old format, which signs the message itself and not its hash.
        assert_eq!(
            check(&manifest, &wasm, &read("merge-legacy.minisig")),
            Err(SignatureProblem::Malformed)
        );
    }
}
