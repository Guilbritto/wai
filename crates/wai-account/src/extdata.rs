//! An extension's synced data (`ext.<id>.bin` in the gist): the files its manifest declares under
//! `[sync] files`, read from its data folder, sealed with the account key. Nothing else from
//! the folder leaves the computer.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use anyhow::anyhow;
use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use serde::{Deserialize, Serialize};

use crate::crypto::{self, Key};

/// A declared file larger than this is not synced.
pub const MAX_FILE: u64 = 512 * 1024;

/// The sealed blob's plain text: each file's bytes (base64) by its declared path.
#[derive(Serialize, Deserialize)]
struct Files {
    files: BTreeMap<String, String>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Packed {
    /// base64(nonce ‖ AES-256-GCM(`{"files":{…}}`)), the gist file's content.
    pub blob: String,
    /// Declared files left out for being over [`MAX_FILE`], for the sync status.
    pub skipped: Vec<String>,
}

/// The declared files present in `data_dir`, sealed for `ext_id`. A declared file that does not
/// exist is left out.
pub fn pack(
    ext_id: &str,
    data_dir: &Path,
    declared: &[String],
    key: &Key,
) -> anyhow::Result<Packed> {
    let mut files = BTreeMap::new();
    let mut skipped = Vec::new();
    for path in declared {
        let full = data_dir.join(path);
        match std::fs::metadata(&full) {
            Ok(meta) if meta.len() > MAX_FILE => skipped.push(path.clone()),
            Ok(meta) if meta.is_file() => {
                files.insert(path.clone(), STANDARD.encode(std::fs::read(&full)?));
            }
            Ok(_) => {}
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(e) => return Err(e.into()),
        }
    }
    let plain = serde_json::to_vec(&Files { files })?;
    Ok(Packed {
        blob: STANDARD.encode(crypto::seal(key, ext_id, &plain)?),
        skipped,
    })
}

/// Writes the declared files `blob` carries into `data_dir` (each through a temp file and a
/// rename). A blob that does not open leaves every local file as it was and fails with
/// "Could not read <name> data from the sync.". Files the manifest does not declare are ignored.
pub fn unpack(
    ext_id: &str,
    name: &str,
    data_dir: &Path,
    declared: &[String],
    blob: &str,
    key: &Key,
) -> anyhow::Result<()> {
    let unreadable = || anyhow!("Could not read {name} data from the sync.");
    let sealed = STANDARD.decode(blob.trim()).map_err(|_| unreadable())?;
    let plain = crypto::open(key, ext_id, &sealed).map_err(|_| unreadable())?;
    let carried: Files = serde_json::from_slice(&plain).map_err(|_| unreadable())?;
    let mut writes: Vec<(PathBuf, Vec<u8>)> = Vec::new();
    for (path, content) in carried.files {
        if declared.contains(&path) {
            let bytes = STANDARD.decode(content).map_err(|_| unreadable())?;
            writes.push((data_dir.join(path), bytes));
        }
    }
    let temp = |path: &Path| {
        let mut name = path.as_os_str().to_owned();
        name.push(".wai-sync-tmp");
        PathBuf::from(name)
    };
    for (path, bytes) in &writes {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        std::fs::write(temp(path), bytes)?;
    }
    for (path, _) in &writes {
        std::fs::rename(temp(path), path)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    const KEY: Key = [9; 32];

    fn declared(paths: &[&str]) -> Vec<String> {
        paths.iter().map(|p| p.to_string()).collect()
    }

    /// The files a blob carries, opened with the account key.
    fn carried(ext_id: &str, blob: &str) -> BTreeMap<String, Vec<u8>> {
        let plain = crypto::open(&KEY, ext_id, &STANDARD.decode(blob).unwrap()).unwrap();
        let files: Files = serde_json::from_slice(&plain).unwrap();
        (files.files.into_iter())
            .map(|(path, b64)| (path, STANDARD.decode(b64).unwrap()))
            .collect()
    }

    fn write(dir: &Path, path: &str, bytes: &[u8]) {
        let full = dir.join(path);
        std::fs::create_dir_all(full.parent().unwrap()).unwrap();
        std::fs::write(full, bytes).unwrap();
    }

    fn names(dir: &Path) -> Vec<String> {
        let mut names: Vec<_> = std::fs::read_dir(dir)
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        names.sort();
        names
    }

    #[test]
    fn packs_only_declared_files() {
        let data = tempfile::tempdir().unwrap();
        write(data.path(), "config.json", b"{\"theme\":\"dark\"}");
        write(data.path(), "state/notes.json", b"[1,2]");
        write(data.path(), "cache.db", b"cache");

        let wanted = declared(&["config.json", "state/notes.json", "not-there.json"]);
        let packed = pack("wai-notes", data.path(), &wanted, &KEY).unwrap();
        assert_eq!(
            carried("wai-notes", &packed.blob),
            BTreeMap::from([
                ("config.json".to_string(), b"{\"theme\":\"dark\"}".to_vec()),
                ("state/notes.json".to_string(), b"[1,2]".to_vec()),
            ])
        );
        assert!(packed.skipped.is_empty());
    }

    #[test]
    fn undeclared_files_never_packed() {
        let data = tempfile::tempdir().unwrap();
        write(data.path(), "config.json", b"{}");
        write(data.path(), "token.txt", b"SECRET-TOKEN");
        write(data.path(), "sub/token.txt", b"SECRET-TOKEN");

        let packed = pack("wai-notes", data.path(), &declared(&["config.json"]), &KEY).unwrap();
        let files = carried("wai-notes", &packed.blob);
        assert_eq!(files.keys().collect::<Vec<_>>(), ["config.json"]);
        let plain =
            crypto::open(&KEY, "wai-notes", &STANDARD.decode(&packed.blob).unwrap()).unwrap();
        let plain = String::from_utf8(plain).unwrap();
        assert!(!plain.contains("token"), "{plain}");
        assert!(!plain.contains(&STANDARD.encode("SECRET-TOKEN")), "{plain}");

        // Nothing declared: nothing packed.
        let packed = pack("wai-notes", data.path(), &[], &KEY).unwrap();
        assert!(carried("wai-notes", &packed.blob).is_empty());
    }

    #[test]
    fn packed_blob_is_ciphertext() {
        let data = tempfile::tempdir().unwrap();
        let secret = b"{\"api_key\":\"sk-very-secret\"}";
        write(data.path(), "config.json", secret);

        let packed = pack("wai-notes", data.path(), &declared(&["config.json"]), &KEY).unwrap();
        let sealed = STANDARD.decode(&packed.blob).unwrap();
        // Neither the content (raw or base64) nor the file name is readable.
        for needle in [
            secret.as_slice(),
            STANDARD.encode(secret).as_bytes(),
            b"config.json",
            b"files",
        ] {
            assert!(!sealed.windows(needle.len()).any(|w| w == needle));
            assert!(
                !packed
                    .blob
                    .as_bytes()
                    .windows(needle.len())
                    .any(|w| w == needle)
            );
        }
        // AES-256-GCM: 12-byte nonce + plain text + 16-byte tag; opens only with this key and id.
        let plain = serde_json::to_vec(&Files {
            files: BTreeMap::from([("config.json".to_string(), STANDARD.encode(secret))]),
        })
        .unwrap();
        assert_eq!(sealed.len(), 12 + plain.len() + 16);
        assert_eq!(crypto::open(&KEY, "wai-notes", &sealed).unwrap(), plain);
        assert!(crypto::open(&[1; 32], "wai-notes", &sealed).is_err());
        assert!(crypto::open(&KEY, "wai-todo", &sealed).is_err());
    }

    #[test]
    fn file_over_512kb_skipped_and_named() {
        let data = tempfile::tempdir().unwrap();
        write(data.path(), "big.bin", &vec![1; 512 * 1024 + 1]);
        write(data.path(), "edge.bin", &vec![2; 512 * 1024]);
        write(data.path(), "config.json", b"{}");

        let wanted = declared(&["big.bin", "edge.bin", "config.json"]);
        let packed = pack("wai-notes", data.path(), &wanted, &KEY).unwrap();
        assert_eq!(packed.skipped, ["big.bin"]);
        let files = carried("wai-notes", &packed.blob);
        assert_eq!(
            files.keys().collect::<Vec<_>>(),
            ["config.json", "edge.bin"]
        );
        assert_eq!(files["edge.bin"].len(), 512 * 1024);
    }

    #[test]
    fn bad_ciphertext_keeps_local_files_with_message() {
        let source = tempfile::tempdir().unwrap();
        write(source.path(), "config.json", b"from the other computer");
        let wanted = declared(&["config.json"]);
        let good = pack("wai-notes", source.path(), &wanted, &KEY)
            .unwrap()
            .blob;

        let mut flipped = STANDARD.decode(&good).unwrap();
        let last = flipped.len() - 1;
        flipped[last] ^= 1;
        let other_key = pack("wai-notes", source.path(), &wanted, &[3; 32])
            .unwrap()
            .blob;
        let other_ext = pack("wai-todo", source.path(), &wanted, &KEY).unwrap().blob;

        for bad in [
            STANDARD.encode(flipped),
            other_key,
            other_ext,
            "not base64 at all!".to_string(),
            String::new(),
        ] {
            let data = tempfile::tempdir().unwrap();
            write(data.path(), "config.json", b"local");
            let refused =
                unpack("wai-notes", "Notes", data.path(), &wanted, &bad, &KEY).unwrap_err();
            assert_eq!(
                refused.to_string(),
                "Could not read Notes data from the sync."
            );
            assert_eq!(
                std::fs::read(data.path().join("config.json")).unwrap(),
                b"local"
            );
            assert_eq!(names(data.path()), ["config.json"]);
        }
    }

    #[test]
    fn unpack_writes_declared_files() {
        let source = tempfile::tempdir().unwrap();
        write(source.path(), "config.json", b"{\"theme\":\"light\"}");
        write(source.path(), "state/notes.json", b"[3]");
        let wanted = declared(&["config.json", "state/notes.json"]);
        let blob = pack("wai-notes", source.path(), &wanted, &KEY)
            .unwrap()
            .blob;

        let root = tempfile::tempdir().unwrap();
        // The data folder may not exist yet; a local file is replaced.
        let data = root.path().join("extension-data").join("wai-notes");
        write(&data, "config.json", b"old");
        unpack("wai-notes", "Notes", &data, &wanted, &blob, &KEY).unwrap();
        assert_eq!(
            std::fs::read(data.join("config.json")).unwrap(),
            b"{\"theme\":\"light\"}"
        );
        assert_eq!(
            std::fs::read(data.join("state/notes.json")).unwrap(),
            b"[3]"
        );
        assert_eq!(names(&data), ["config.json", "state"]);
        assert_eq!(names(&data.join("state")), ["notes.json"]);

        // A blob carrying files this computer's manifest does not declare: only declared ones
        // are written.
        let fresh = root.path().join("other");
        unpack(
            "wai-notes",
            "Notes",
            &fresh,
            &declared(&["config.json"]),
            &blob,
            &KEY,
        )
        .unwrap();
        assert_eq!(names(&fresh), ["config.json"]);
        let sneaky = serde_json::to_vec(&Files {
            files: BTreeMap::from([
                ("../escape.txt".to_string(), STANDARD.encode("x")),
                ("other.txt".to_string(), STANDARD.encode("y")),
            ]),
        })
        .unwrap();
        let sneaky = STANDARD.encode(crypto::seal(&KEY, "wai-notes", &sneaky).unwrap());
        unpack("wai-notes", "Notes", &fresh, &wanted, &sneaky, &KEY).unwrap();
        assert_eq!(names(&fresh), ["config.json"]);
        assert_eq!(names(root.path()), ["extension-data", "other"]);
    }
}
