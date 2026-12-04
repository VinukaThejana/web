//! The browser's end-to-end encryption (`public/assets/js/e2e.js`), redone
//! here so secrets and chat rooms made by `vk` open in the browser: AES-256-GCM
//! with a fresh 12-byte IV, ciphertext followed by the 16-byte tag, and keys
//! carried only in a link's `#k=` fragment as unpadded base64url.

use aes_gcm::{
    Aes256Gcm, Nonce,
    aead::{Aead, KeyInit},
};
use anyhow::{Context, Result};
use base64::{
    Engine,
    engine::general_purpose::{STANDARD, URL_SAFE_NO_PAD},
};
use serde::Serialize;
use sha2::Sha256;

const KEY_BYTES: usize = 32;
const IV_BYTES: usize = 12;
const SALT_BYTES: usize = 16;
/// A chat room id: 16 random bytes.
const ROOM_BYTES: usize = 16;
/// Matches `PBKDF2_ITERATIONS` in `e2e.js`.
const PBKDF2_ITERATIONS: u32 = 210_000;

/// `N` random bytes from the OS generator.
fn random<const N: usize>() -> [u8; N] {
    let mut bytes = [0u8; N];
    getrandom::fill(&mut bytes).expect("OS random number generator failed");
    bytes
}

/// `len` random characters from `[a-z0-9]`.
pub fn random_slug(len: usize) -> String {
    const CHARS: &[u8] = b"abcdefghijklmnopqrstuvwxyz0123456789";
    let mut bytes = vec![0u8; len];
    getrandom::fill(&mut bytes).expect("OS random number generator failed");
    bytes
        .iter()
        .map(|b| char::from(CHARS[usize::from(*b) % CHARS.len()]))
        .collect()
}

/// A new chat room: its id and its key, both base64url, as the lobby makes them.
pub struct Room {
    pub id: String,
    pub key: String,
}

pub fn new_room() -> Room {
    Room {
        id: URL_SAFE_NO_PAD.encode(random::<ROOM_BYTES>()),
        key: URL_SAFE_NO_PAD.encode(random::<KEY_BYTES>()),
    }
}

/// An encrypted secret: the body `POST /api/v1/secrets` takes, less its
/// lifetime and reads. Binary fields are standard base64.
#[derive(Debug, Serialize)]
pub struct Sealed {
    pub ct: String,
    pub iv: String,
    pub salt: Option<String>,
}

/// `text` encrypted as `E2E.createSecret` does, and the key for the link.
pub fn seal_secret(text: &str, passphrase: Option<&str>) -> Result<(Sealed, String)> {
    let raw = random::<KEY_BYTES>();
    let salt = passphrase.map(|_| random::<SALT_BYTES>());
    let key = match (salt, passphrase) {
        (Some(salt), Some(passphrase)) => derive(&raw, &salt, passphrase),
        _ => raw,
    };
    let iv = random::<IV_BYTES>();
    let cipher = Aes256Gcm::new_from_slice(&key).context("invalid AES key length")?;
    let ct = cipher
        .encrypt(&Nonce::from(iv), text.as_bytes())
        .map_err(|_| anyhow::anyhow!("encrypting the secret failed"))?;

    let sealed = Sealed {
        ct: STANDARD.encode(ct),
        iv: STANDARD.encode(iv),
        salt: salt.map(|s| STANDARD.encode(s)),
    };
    Ok((sealed, URL_SAFE_NO_PAD.encode(raw)))
}

/// A secret's key with a passphrase: PBKDF2-SHA256 over the raw key followed
/// by the passphrase's UTF-8 bytes, salted with the secret's salt.
fn derive(raw: &[u8; KEY_BYTES], salt: &[u8; SALT_BYTES], passphrase: &str) -> [u8; KEY_BYTES] {
    let material = [raw.as_slice(), passphrase.as_bytes()].concat();
    let mut key = [0u8; KEY_BYTES];
    pbkdf2::pbkdf2_hmac::<Sha256>(&material, salt, PBKDF2_ITERATIONS, &mut key);
    key
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Opens `sealed` with the link key `key`, as the secret page does.
    fn open(sealed: &Sealed, key: &str, passphrase: Option<&str>) -> String {
        let raw: [u8; KEY_BYTES] = URL_SAFE_NO_PAD.decode(key).unwrap().try_into().unwrap();
        let key = match (&sealed.salt, passphrase) {
            (Some(salt), Some(p)) => {
                derive(&raw, &STANDARD.decode(salt).unwrap().try_into().unwrap(), p)
            }
            _ => raw,
        };
        let iv: [u8; IV_BYTES] = STANDARD.decode(&sealed.iv).unwrap().try_into().unwrap();
        let plain = Aes256Gcm::new_from_slice(&key)
            .unwrap()
            .decrypt(
                &Nonce::from(iv),
                STANDARD.decode(&sealed.ct).unwrap().as_slice(),
            )
            .unwrap();
        String::from_utf8(plain).unwrap()
    }

    #[test]
    fn secrets_open_with_their_link_key_and_passphrase() {
        let (sealed, key) = seal_secret("API_KEY=abc\n", None).unwrap();
        assert!(sealed.salt.is_none());
        assert_eq!(STANDARD.decode(&sealed.ct).unwrap().len(), 12 + 16);
        assert_eq!(open(&sealed, &key, None), "API_KEY=abc\n");

        let (sealed, key) = seal_secret("hunter2", Some("pass phrase")).unwrap();
        assert_eq!(
            STANDARD
                .decode(sealed.salt.as_ref().unwrap())
                .unwrap()
                .len(),
            16
        );
        assert_eq!(open(&sealed, &key, Some("pass phrase")), "hunter2");
    }

    /// The same derivation as WebCrypto's PBKDF2 in `e2e.js`: a vector
    /// computed with `crypto.subtle.deriveBits` in Node for raw = 32 × 0x01,
    /// salt = 16 × 0x02, passphrase "pw".
    #[test]
    fn passphrase_keys_match_webcrypto() {
        let key = derive(&[1; KEY_BYTES], &[2; SALT_BYTES], "pw");
        assert_eq!(URL_SAFE_NO_PAD.encode(key), WEBCRYPTO_VECTOR);
    }

    const WEBCRYPTO_VECTOR: &str = "tkgk3wQBiJiTdrq0rGF1ojZFhp7gYm1AdLa-ZiXgtvU";

    #[test]
    fn rooms_have_the_lobby_shape() {
        let room = new_room();
        assert_eq!(room.id.len(), 22);
        assert_eq!(URL_SAFE_NO_PAD.decode(&room.key).unwrap().len(), KEY_BYTES);
    }
}
