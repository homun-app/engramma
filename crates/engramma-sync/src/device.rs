// SPDX-License-Identifier: Apache-2.0

//! The device identity (v0.6, P2): ONE seed on disk, THREE keys derived
//! from it, never the same key for two uses. `<root>/device.key` holds a
//! 32-byte random seed, the owner's alone from its first byte;
//! HKDF-SHA256 with distinct labels derives the iroh TRANSPORT key
//! (Ed25519), the operation SIGNING key (Ed25519) and the HPKE key
//! (X25519). The device id IS the signing public key: every signature
//! names its author by construction.
//!
//! The seed never leaves the disk. The system keychain is a follow-up
//! (DESIGN § 10).

use ed25519_dalek::SigningKey;
use hkdf::Hkdf;
use sha2::Sha256;

use crate::Error;

/// The HKDF salt: fixed, public — the labels do the separating.
const HKDF_SALT: &[u8] = b"engramma/device/v1";
/// The label of the iroh transport key (an iroh node id is an Ed25519 key).
const LABEL_TRANSPORT: &[u8] = b"engramma/device/transport/v1";
/// The label of the operation signing key.
const LABEL_SIGNING: &[u8] = b"engramma/device/signing/v1";
/// The label of the HPKE (X25519) key.
const LABEL_HPKE: &[u8] = b"engramma/device/hpke/v1";

/// One device's keys, all derived from the one seed.
pub struct DeviceKey {
    seed: [u8; 32],
    transport: SigningKey,
    signing: SigningKey,
    // the DERIVED X25519 private key (DHKEM's DeriveKeyPair over the
    // HKDF-derived secret) — NOT the raw derived secret, which is only
    // the intermediate input
    hpke_secret: [u8; 32],
}

impl DeviceKey {
    /// Load `<root>/device.key`, or create it on first need (a 32-byte
    /// random seed, private from its birth). The directory is created if
    /// missing.
    ///
    /// # Errors
    /// [`Error::Io`] on filesystem failures — a file that holds fewer
    /// than 32 bytes included.
    pub fn load_or_create(root: &std::path::Path) -> Result<Self, Error> {
        use std::io::Write;
        let path = root.join("device.key");
        if path.exists() {
            return Self::read(&path);
        }
        // the folder of a memory is the owner's before anything is written
        // in it
        engramma_core::private::prepare_root(root)?;
        let mut seed = [0_u8; 32];
        // the seed is the device's whole identity: the OS CSPRNG, no
        // counters, no time
        getrandom::fill(&mut seed).map_err(std::io::Error::other)?;
        // born private, and never written over what is there: a file
        // another process made in the meantime is refused by `create_new`,
        // and that one is read — as at the first look
        let mut file = match engramma_core::private::create_new(&path) {
            Ok(file) => file,
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => return Self::read(&path),
            Err(e) => return Err(e.into()),
        };
        if let Err(e) = file.write_all(&seed).and_then(|()| file.sync_all()) {
            // a partial file of OURS is nobody's key: it goes before the
            // failure is said
            drop(file);
            let _ = std::fs::remove_file(&path);
            return Err(e.into());
        }
        Ok(Self::from_seed(seed))
    }

    /// The file as it is: 32 bytes, the seed. One that is short may be
    /// another process's, being written this instant: it gets a second.
    fn read(path: &std::path::Path) -> Result<Self, Error> {
        use std::io::Read;
        let mut seed = [0_u8; 32];
        for _ in 0..20 {
            match std::fs::File::open(path)?.read_exact(&mut seed) {
                Ok(()) => return Ok(Self::from_seed(seed)),
                Err(e) if e.kind() == std::io::ErrorKind::UnexpectedEof => {
                    std::thread::sleep(std::time::Duration::from_millis(50));
                }
                Err(e) => return Err(e.into()),
            }
        }
        std::fs::File::open(path)?.read_exact(&mut seed)?;
        Ok(Self::from_seed(seed))
    }

    /// Derive everything from a known seed (tests).
    #[must_use]
    pub fn from_seed(seed: [u8; 32]) -> Self {
        let derive = |label: &[u8]| -> [u8; 32] {
            let hk = Hkdf::<Sha256>::new(Some(HKDF_SALT), &seed);
            let mut okm = [0_u8; 32];
            hk.expand(label, &mut okm).expect(
                /* label and okm are fixed sizes */ "hkdf expand cannot fail",
            );
            okm
        };
        let mut hpke_secret = derive(LABEL_HPKE);
        hpke_secret[0] &= 248;
        hpke_secret[31] &= 127;
        hpke_secret[31] |= 64;
        Self {
            seed,
            transport: SigningKey::from_bytes(&derive(LABEL_TRANSPORT)),
            signing: SigningKey::from_bytes(&derive(LABEL_SIGNING)),
            hpke_secret,
        }
    }

    /// The device id: the hex encoding of the SIGNING public key.
    #[must_use]
    pub fn device_id(&self) -> String {
        hex(&self.signing.verifying_key().to_bytes())
    }

    /// The device's seed (tests and the server task re-derive the keys
    /// in their own thread; the seed never leaves the process).
    #[must_use]
    pub fn clone_seed(&self) -> [u8; 32] {
        self.seed
    }

    /// The transport key's SEED (iroh's SecretKey is an Ed25519 seed):
    /// only the device itself holds it; peers know the public key.
    #[must_use]
    pub fn transport_seed(&self) -> [u8; 32] {
        self.transport.to_bytes()[..32].try_into().expect(
            /* signing key is 64 bytes: seed‖public */ "seed is 32 bytes",
        )
    }

    /// The public iroh transport key (Ed25519), as 32 raw bytes.
    #[must_use]
    pub fn transport_public(&self) -> [u8; 32] {
        self.transport.verifying_key().to_bytes()
    }

    /// The public signing key (Ed25519), as 32 raw bytes — this IS the id.
    #[must_use]
    pub fn signing_public(&self) -> [u8; 32] {
        self.signing.verifying_key().to_bytes()
    }

    /// The HPKE (X25519) SECRET key, as 32 raw bytes (the holder opens
    /// its wraps with this; it never leaves the device).
    #[must_use]
    pub fn hpke_secret(&self) -> [u8; 32] {
        self.hpke_secret
    }

    /// The HPKE (X25519) public key, as 32 raw bytes.
    #[must_use]
    pub fn hpke_public(&self) -> [u8; 32] {
        let sk = x25519_dalek::StaticSecret::from(self.hpke_secret);
        x25519_dalek::PublicKey::from(&sk).to_bytes()
    }

    /// Sign a message with the operation signing key.
    #[must_use]
    pub fn sign(&self, msg: &[u8]) -> Vec<u8> {
        use ed25519_dalek::Signer;
        self.signing.sign(msg).to_bytes().to_vec()
    }

    /// Verify a signature against a signing public key.
    ///
    /// # Errors
    /// [`Error::BadSignature`] when the signature does not verify.
    pub fn verify(public: &[u8; 32], msg: &[u8], sig: &[u8]) -> Result<(), Error> {
        use ed25519_dalek::Verifier;
        let Ok(pk) = ed25519_dalek::VerifyingKey::from_bytes(public) else {
            return Err(Error::BadSignature);
        };
        let Ok(sig) = ed25519_dalek::Signature::from_slice(sig) else {
            return Err(Error::BadSignature);
        };
        pk.verify(msg, &sig).map_err(|_| Error::BadSignature)
    }
}

pub fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// The registry log's node id (a fixed, distinct name: the registry is its
/// own small log, not a cell).
#[must_use]
pub fn registry_node() -> &'static str {
    "engrammaregistry"
}

#[cfg(test)]
mod tests {
    use super::*;

    fn root() -> (tempfile::TempDir, std::path::PathBuf) {
        let dir = tempfile::Builder::new()
            .prefix("engramma-test-")
            .tempdir()
            .expect(/* t */ "a fresh folder");
        let root = dir.path().join("memory");
        (dir, root)
    }

    /// v0.8.0-beta.8: the seed is the device's whole identity. The file is
    /// born private — `0600` whatever the umask, on Unix — and a second
    /// load reads it, never writes another.
    #[test]
    fn the_device_key_is_its_owners_alone_from_its_birth() {
        let (_dir, root) = root();
        let first = DeviceKey::load_or_create(&root).unwrap(/* t */);
        let path = root.join("device.key");
        let bytes = std::fs::read(&path).unwrap(/* t */);
        assert_eq!(bytes.len(), 32, "the seed, and nothing else");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt as _;
            assert_eq!(
                std::fs::metadata(&path)
                    .unwrap(/* t */)
                    .permissions()
                    .mode()
                    & 0o777,
                0o600,
                "no bit for group or others"
            );
        }
        let again = DeviceKey::load_or_create(&root).unwrap(/* t */);
        assert_eq!(again.clone_seed(), first.clone_seed(), "the same device");
        assert_eq!(std::fs::read(&path).unwrap(/* t */), bytes, "untouched");
    }

    /// A key another process is still writing is waited for, not refused.
    #[test]
    fn a_device_key_being_written_is_waited_for() {
        let (_dir, root) = root();
        std::fs::create_dir_all(&root).unwrap(/* t */);
        let path = root.join("device.key");
        std::fs::write(&path, b"").unwrap(/* t */);
        let writer = std::thread::spawn(move || {
            std::thread::sleep(std::time::Duration::from_millis(200));
            std::fs::write(&path, [7_u8; 32]).unwrap(/* t */);
        });
        let key = DeviceKey::load_or_create(&root).unwrap(/* t */);
        writer.join().unwrap(/* t */);
        assert_eq!(key.clone_seed(), DeviceKey::from_seed([7; 32]).clone_seed());
    }

    /// v0.8.0-beta.8: `create_new` refuses a `device.key` that is there
    /// though a moment ago it was not — another process made it — and the
    /// file is read again, as at the first look: never written over. The
    /// race itself cannot be forced from one process; a link that hangs in
    /// the air puts `load_or_create` exactly where the race would: "not
    /// there" at the look, "already there" at the creation.
    #[cfg(unix)]
    #[test]
    fn a_device_key_that_appeared_meanwhile_is_never_overwritten() {
        let (dir, root) = root();
        std::fs::create_dir_all(&root).unwrap(/* t */);
        let link = root.join("device.key");
        let elsewhere = dir.path().join("elsewhere.key");
        std::os::unix::fs::symlink(&elsewhere, &link).unwrap(/* t */);
        assert!(!link.exists(), "the link hangs in the air");
        // `.err()`: a key is never printed, not even by a failing test
        let why = DeviceKey::load_or_create(&root)
            .err()
            .expect(/* refused */ "the link is not written through");
        assert!(
            matches!(&why, Error::Io(e) if e.kind() == std::io::ErrorKind::NotFound),
            "read again, and not found: {why}"
        );
        assert!(
            std::fs::symlink_metadata(&link)
                .unwrap(/* t */)
                .file_type()
                .is_symlink(),
            "the link is as it was"
        );
        assert!(!elsewhere.exists(), "nothing was written through it");
    }
}
