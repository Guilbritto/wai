//! Extension data sealed for the gist: AES-256-GCM under the account key, a random 12-byte nonce
//! in front, and `wai-sync:<ext_id>` as associated data so one extension's blob never opens as
//! another's.

use anyhow::anyhow;
use ring::aead::{AES_256_GCM, Aad, LessSafeKey, NONCE_LEN, Nonce, UnboundKey};
use ring::rand::{SecureRandom as _, SystemRandom};

/// The account's 256-bit key, from the account server.
pub type Key = [u8; 32];

fn cipher(key: &Key) -> LessSafeKey {
    LessSafeKey::new(UnboundKey::new(&AES_256_GCM, key).expect("a 32-byte key fits AES-256"))
}

fn aad(ext_id: &str) -> Aad<Vec<u8>> {
    Aad::from(format!("wai-sync:{ext_id}").into_bytes())
}

/// nonce ‖ ciphertext ‖ tag.
pub fn seal(key: &Key, ext_id: &str, bytes: &[u8]) -> anyhow::Result<Vec<u8>> {
    let mut nonce = [0; NONCE_LEN];
    SystemRandom::new()
        .fill(&mut nonce)
        .map_err(|_| anyhow!("no system randomness"))?;
    let mut sealed = bytes.to_vec();
    cipher(key)
        .seal_in_place_append_tag(
            Nonce::assume_unique_for_key(nonce),
            aad(ext_id),
            &mut sealed,
        )
        .map_err(|_| anyhow!("data too large to seal"))?;
    Ok([nonce.as_slice(), &sealed].concat())
}

/// The bytes `seal` was given, or an error when the key, the extension id or any byte differs.
pub fn open(key: &Key, ext_id: &str, sealed: &[u8]) -> anyhow::Result<Vec<u8>> {
    let unreadable = || anyhow!("not sealed with this key for {ext_id}");
    let (nonce, rest) = sealed.split_at_checked(NONCE_LEN).ok_or_else(unreadable)?;
    let nonce = Nonce::try_assume_unique_for_key(nonce).map_err(|_| unreadable())?;
    let mut buffer = rest.to_vec();
    let opened = cipher(key)
        .open_in_place(nonce, aad(ext_id), &mut buffer)
        .map_err(|_| unreadable())?;
    Ok(opened.to_vec())
}

#[cfg(test)]
mod tests {
    use super::*;

    const KEY: Key = [7; 32];
    const DATA: &[u8] = br#"{"files":{"config.json":"e30="}}"#;

    #[test]
    fn round_trip() {
        let sealed = seal(&KEY, "wai-notes", DATA).unwrap();
        // 12-byte nonce in front, 16-byte tag behind, and no plain text inside.
        assert_eq!(sealed.len(), 12 + DATA.len() + 16);
        assert!(!sealed.windows(DATA.len()).any(|w| w == DATA));
        assert_eq!(open(&KEY, "wai-notes", &sealed).unwrap(), DATA);
        // A fresh random nonce each time.
        let again = seal(&KEY, "wai-notes", DATA).unwrap();
        assert_ne!(sealed[..12], again[..12]);
        assert_eq!(open(&KEY, "wai-notes", &again).unwrap(), DATA);
    }

    #[test]
    fn wrong_key_does_not_open() {
        let sealed = seal(&KEY, "wai-notes", DATA).unwrap();
        assert!(open(&[8; 32], "wai-notes", &sealed).is_err());
    }

    #[test]
    fn wrong_extension_id_does_not_open() {
        let sealed = seal(&KEY, "wai-notes", DATA).unwrap();
        assert!(open(&KEY, "wai-todo", &sealed).is_err());
    }

    #[test]
    fn flipped_byte_does_not_open() {
        let sealed = seal(&KEY, "wai-notes", DATA).unwrap();
        // Nonce, ciphertext and tag.
        for at in [0, 12, sealed.len() - 1] {
            let mut bad = sealed.clone();
            bad[at] ^= 1;
            assert!(open(&KEY, "wai-notes", &bad).is_err(), "byte {at}");
        }
        assert!(open(&KEY, "wai-notes", &sealed[..11]).is_err());
    }
}
