//! Backup files that are encrypted with a password of the user.
//!
//! Only files that leave the app are sealed. The automatic backups in the app's folder aren't, because the library next to them isn't
//! either, and they have to open when the library is damaged. A sealed backup is still a gzip file with the usual name, so everything that
//! recognizes backups recognizes it as well. Inside, it has a header and the sealed backup:
//!
//! ```text
//! "vendetta-sealed" ‖ version (1) ‖ memory in KiB (u32) ‖ iterations (u32) ‖ lanes (u32) ‖ salt (16) ‖ nonce (24) ‖ ciphertext ‖ tag (16)
//! ```
//!
//! The key comes from Argon2id, and the content is encrypted with XChaCha20-Poly1305, with the header as associated data.

use std::io::{Read, Write};
use std::sync::atomic::Ordering;

use argon2::{Algorithm, Argon2, Block, Params, Version};
use chacha20poly1305::aead::{Aead, Payload};
use chacha20poly1305::{KeyInit, XChaCha20Poly1305};
use flate2::{Compression, read::GzDecoder, write::GzEncoder};
use unicode_normalization::UnicodeNormalization;
use zeroize::Zeroizing;

use crate::Vendetta;
use crate::backup::MAX_UNPACKED_BYTES;
use crate::error::{CoreError, Result};
use crate::t;

const MAGIC: &[u8; 16] = b"vendetta-sealed\x01";
const SALT_LENGTH: usize = 16;
const NONCE_LENGTH: usize = 24;
const HEADER_LENGTH: usize = MAGIC.len() + 3 * 4 + SALT_LENGTH + NONCE_LENGTH;
/// The second recommendation of RFC 9106, with one lane because phones have few fast cores. A guess takes about as long as opening the file.
const COST: Cost = Cost { memory_kib: 64 << 10, iterations: 3, lanes: 1 };
/// The limits for files from elsewhere, which could otherwise use up the memory or run for hours.
const MAX_COST: Cost = Cost { memory_kib: 256 << 10, iterations: 16, lanes: 8 };
/// The password in the secure storage of the device.
pub(super) const PASSWORD_KEY: &str = "backup-password";
/// Set while exported backups are sealed. If the secure storage loses the password, no readable backup gets out by mistake.
pub(crate) const IS_SEALED_SETTING: &str = "backup-sealed";

#[derive(Clone, Copy)]
struct Cost {
    memory_kib: u32,
    iterations: u32,
    lanes: u32,
}

/// Unicode has several forms of letters such as "é", and keyboards differ in which one they type.
fn derive_key(password: &str, salt: &[u8], cost: Cost) -> Result<Zeroizing<[u8; 32]>> {
    let params = Params::new(cost.memory_kib, cost.iterations, cost.lanes, Some(32)).map_err(CoreError::internal)?;
    let mut key = Zeroizing::new([0; 32]);
    // With enough space from the start, or parts of it would stay behind each time it grows. No letter gets more than three times as long.
    let mut normal = Zeroizing::new(String::with_capacity(password.len() * 3));
    normal.extend(password.nfc());
    let mut memory = Zeroizing::new(vec![Block::default(); params.block_count()]);
    Argon2::new(Algorithm::Argon2id, Version::V0x13, params).hash_password_into_with_memory(normal.as_bytes(), salt, &mut *key, &mut *memory).map_err(CoreError::internal)?;
    Ok(key)
}
fn cipher(key: &[u8; 32]) -> XChaCha20Poly1305 {
    XChaCha20Poly1305::new(key.into())
}

fn seal(backup: &[u8], password: &str, cost: Cost) -> Result<Vec<u8>> {
    let (mut salt, mut nonce) = ([0; SALT_LENGTH], [0; NONCE_LENGTH]);
    getrandom::fill(&mut salt).map_err(CoreError::internal)?;
    getrandom::fill(&mut nonce).map_err(CoreError::internal)?;
    let mut content = MAGIC.to_vec();
    [cost.memory_kib, cost.iterations, cost.lanes].iter().for_each(|n| content.extend(n.to_be_bytes()));
    content.extend(salt);
    content.extend(nonce);
    let sealed = cipher(&*derive_key(password, &salt, cost)?).encrypt(&nonce.into(), Payload { msg: backup, aad: &content }).map_err(CoreError::internal)?;
    content.extend(sealed);
    // Encrypted data can't be compressed.
    let mut file = GzEncoder::new(vec![], Compression::none());
    file.write_all(&content)?;
    Ok(file.finish()?)
}

/// The content of a sealed backup, or `None` if the file isn't one.
fn sealed_content(file: &[u8], max_bytes: u64) -> Result<Option<Vec<u8>>> {
    if !is_sealed(file) {
        return Ok(None);
    }
    let mut content = vec![];
    GzDecoder::new(file).take(max_bytes + 1).read_to_end(&mut content).map_err(|_| damaged())?;
    if content.len() as u64 > max_bytes {
        return Err(CoreError::plugin(t::backup::THIS_BACKUP_IS_TOO_LARGE.get()));
    }
    Ok(Some(content))
}
/// Whether a file needs a password. Only unpacks its start, because most don't.
pub(super) fn is_sealed(file: &[u8]) -> bool {
    let mut start = vec![];
    GzDecoder::new(file).take(MAGIC.len() as u64).read_to_end(&mut start).is_ok() && start == MAGIC
}
fn damaged() -> CoreError {
    CoreError::plugin(t::backup::IS_DAMAGED.get())
}

/// Returns `None` if the password is wrong. A changed file can't be told apart from that.
fn unseal(content: &[u8], password: &str) -> Result<Option<Vec<u8>>> {
    let (header, sealed) = content.split_at_checked(HEADER_LENGTH).ok_or_else(damaged)?;
    let number = |i: usize| u32::from_be_bytes(std::array::from_fn(|n| header[MAGIC.len() + 4 * i + n]));
    let cost = Cost { memory_kib: number(0), iterations: number(1), lanes: number(2) };
    if cost.memory_kib > MAX_COST.memory_kib || cost.iterations > MAX_COST.iterations || cost.lanes > MAX_COST.lanes {
        return Err(damaged());
    }
    let (salt, nonce) = header[HEADER_LENGTH - SALT_LENGTH - NONCE_LENGTH..].split_at(SALT_LENGTH);
    let nonce: [u8; NONCE_LENGTH] = nonce.try_into().map_err(CoreError::internal)?;
    // It only fails for costs that make no sense.
    let key = derive_key(password, salt, cost).map_err(|_| damaged())?;
    Ok(cipher(&key).decrypt(&nonce.into(), Payload { msg: sealed, aad: header }).ok())
}

#[uniffi::export]
impl Vendetta {
    /// Whether exported backups are sealed with a password.
    pub fn has_backup_password(&self) -> Result<bool> {
        Ok(self.store.setting(IS_SEALED_SETTING)?.is_some())
    }
    /// Seals the backups that are exported from now on, or stops that without a password. Earlier files keep their password.
    pub fn set_backup_password(&self, password: Option<String>) -> Result<()> {
        let is_sealed = password.is_some();
        // In these orders, the switch is never on without a password, and stays on if this is interrupted: what is recorded for the device counts
        // at the next start.
        if is_sealed {
            self.platform.set_secret(PASSWORD_KEY.into(), password)?;
            self.record_backup_sealing(true)?;
        }
        self.store.set_setting(IS_SEALED_SETTING, is_sealed.then_some("1"))?;
        if !is_sealed {
            self.record_backup_sealing(false)?;
            self.platform.set_secret(PASSWORD_KEY.into(), None)?;
        }
        // Last, so that a copy that is being made with the old password doesn't count.
        self.backup_password_changes.fetch_add(1, Ordering::SeqCst);
        self.forget_server_copy()
    }

    /// A backup for a place outside of the app, sealed if the user set a password. Without a time, a new one is made, otherwise it is the
    /// automatic backup from then.
    pub fn export_backup(&self, created_at: Option<i64>) -> Result<Vec<u8>> {
        self.seal_backup(created_at.map_or_else(|| self.create_backup(), |at| self.read_local_backup(at))?)
    }
    /// The same for the content of a backup that was already read, such as one from the server.
    pub fn seal_backup(&self, backup: Vec<u8>) -> Result<Vec<u8>> {
        if !self.has_backup_password()? {
            return Ok(backup);
        }
        let password = self.platform.secret(PASSWORD_KEY.into()).map(Zeroizing::new).ok_or_else(|| CoreError::plugin(t::backup::PASSWORD_IS_MISSING.get()))?;
        seal(&backup, &password, COST)
    }

    /// Opens a file that the user picked, so that it can be restored. Returns `None` if it is sealed with another password than `password` or
    /// the saved one. A file that isn't sealed is returned as it is.
    pub fn unseal_backup(&self, data: Vec<u8>, password: Option<String>) -> Result<Option<Vec<u8>>> {
        let Some(content) = sealed_content(&data, MAX_UNPACKED_BYTES)? else { return Ok(Some(data)) };
        let Some(password) = password.or_else(|| self.platform.secret(PASSWORD_KEY.into())).map(Zeroizing::new) else { return Ok(None) };
        unseal(&content, &password)
    }
}

impl Vendetta {
    /// Whether backups should be sealed, but the secure storage has lost the password.
    pub(super) fn is_backup_password_missing(&self) -> Result<bool> {
        Ok(self.has_backup_password()? && self.platform.secret(PASSWORD_KEY.into()).is_none())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::Fixture;

    /// Fast, because debug builds take long for the real one.
    const TEST_COST: Cost = Cost { memory_kib: 64, iterations: 1, lanes: 1 };

    #[test]
    fn sealed_backup_opens_only_with_its_password() {
        let file = seal(b"the library", "Caf\u{e9}", TEST_COST).unwrap();
        let content = sealed_content(&file, MAX_UNPACKED_BYTES).unwrap().unwrap();
        assert!(!content.windows(7).any(|w| w == b"library"));
        assert_eq!(unseal(&content, "Cafe\u{301}").unwrap().unwrap(), b"the library", "the same password from another keyboard");
        assert!(unseal(&content, "cafe").unwrap().is_none());
        // Every part of the file is authenticated.
        for i in MAGIC.len()..content.len() {
            let mut changed = content.clone();
            changed[i] ^= 1;
            assert!(!matches!(unseal(&changed, "Caf\u{e9}"), Ok(Some(_))), "byte {i}");
        }
        assert!(unseal(&content[..HEADER_LENGTH - 1], "Caf\u{e9}").is_err());
        assert_ne!(file, seal(b"the library", "Caf\u{e9}", TEST_COST).unwrap());
    }

    #[test]
    fn expensive_files_are_rejected() {
        let content = sealed_content(&seal(b"", "a", TEST_COST).unwrap(), MAX_UNPACKED_BYTES).unwrap().unwrap();
        for (place, cost) in [(0, u32::MAX), (0, 0), (1, u32::MAX), (1, 0), (2, u32::MAX), (2, 0)] {
            let (mut content, start) = (content.clone(), MAGIC.len() + 4 * place);
            content[start..start + 4].copy_from_slice(&cost.to_be_bytes());
            let error = unseal(&content, "a").unwrap_err();
            assert_eq!(crate::describe_error(error).summary, crate::describe_error(damaged()).summary, "{place} {cost}");
        }
    }
    /// A file that was cut off isn't one with a wrong password, and neither is a very large one.
    #[test]
    fn unreadable_files_say_why() {
        let summary = |error: CoreError| crate::describe_error(error).summary;
        let file = seal(&[7; 5000], "a", TEST_COST).unwrap();
        let length = sealed_content(&file, MAX_UNPACKED_BYTES).unwrap().unwrap().len() as u64;
        assert!(sealed_content(&file, length).unwrap().is_some());
        assert_eq!(summary(sealed_content(&file, length - 1).unwrap_err()), t::backup::THIS_BACKUP_IS_TOO_LARGE.get());
        assert_eq!(summary(sealed_content(&file[..file.len() / 2], MAX_UNPACKED_BYTES).unwrap_err()), t::backup::IS_DAMAGED.get());
        assert!(sealed_content(b"something else", MAX_UNPACKED_BYTES).unwrap().is_none());
    }

    /// Files from this version must open in all later ones.
    #[test]
    fn format_does_not_change() {
        let key = derive_key("password", b"0123456789abcdef", TEST_COST).unwrap();
        assert_eq!(key[..8], [115, 203, 167, 161, 146, 245, 124, 200]);
    }

    #[test]
    fn exported_backups_are_sealed_and_local_ones_are_not() {
        let fixture = Fixture::new();
        let core = fixture.open();
        core.store.save_tracker("t", "1.0.0", "", "", "").unwrap();
        let item = crate::SeriesItem { id: "a".into(), title: "A".into(), ..Default::default() };
        core.set_tracking("t".into(), item, Some(Default::default())).unwrap();
        let is_open = |data: &[u8]| core.describe_backup(data.to_vec()).is_ok();

        let plain = core.export_backup(None).unwrap();
        assert!(is_open(&plain));
        assert_eq!(core.unseal_backup(plain.clone(), None).unwrap(), Some(plain.clone()), "nothing to unseal");

        core.set_backup_password(Some("horse".into())).unwrap();
        let local = core.create_local_backup().unwrap().created_at;
        let content = core.read_local_backup(local).unwrap();
        assert!(is_open(&content));
        assert!(!format!("{:?}", crate::backup::parse_backup(&content).unwrap()).contains("horse"), "the password isn't in the backup");
        for file in [core.export_backup(None).unwrap(), core.export_backup(Some(local)).unwrap(), core.seal_backup(content).unwrap()] {
            assert!(!is_open(&file));
            assert!(is_open(&core.unseal_backup(file.clone(), None).unwrap().unwrap()), "the saved password is used");
            assert_eq!(core.unseal_backup(file, Some("other".into())).unwrap(), None);
        }
        let sealed = core.export_backup(None).unwrap();
        let other = Fixture::new();
        let other = other.open();
        assert_eq!(other.unseal_backup(sealed.clone(), None).unwrap(), None, "another device has to ask");
        assert!(other.unseal_backup(sealed.clone(), Some("horse".into())).unwrap().is_some());

        // Such as after the app was moved to a new phone without its secure storage.
        core.platform.set_secret(PASSWORD_KEY.into(), None).unwrap();
        assert!(core.export_backup(None).is_err(), "no readable copy instead of a sealed one");

        core.set_backup_password(None).unwrap();
        assert!(is_open(&core.export_backup(None).unwrap()));
        assert!(!core.has_backup_password().unwrap());
    }

    #[test]
    fn password_stays_if_it_cannot_be_removed() {
        let fixture = crate::tests::Fixture::new();
        let core = fixture.open();
        core.set_backup_password(Some("horse".into())).unwrap();
        core.store.db().pragma_update(None, "query_only", true).unwrap();
        core.set_backup_password(None).unwrap_err();
        core.store.db().pragma_update(None, "query_only", false).unwrap();
        assert!(sealed_content(&core.export_backup(None).unwrap(), MAX_UNPACKED_BYTES).unwrap().is_some());
        core.set_backup_password(None).unwrap();
        assert!(sealed_content(&core.export_backup(None).unwrap(), MAX_UNPACKED_BYTES).unwrap().is_none());
    }
}
