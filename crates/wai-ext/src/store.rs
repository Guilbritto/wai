//! Installed extensions: each in `<config>/extensions/<id>/`, with what the user consented to in
//! `<config>/extensions.json`.

use std::collections::BTreeMap;
use std::io::{ErrorKind, Write as _};
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::install::{
    self, InstallError, MANIFEST_FILE, Source, Staged, data_root, extensions_dir, staging_path,
};
use crate::{ExtId, Manifest, Permission, parse_manifest, parse_permission};

#[derive(Debug, Clone, PartialEq)]
pub struct Installed {
    pub manifest: Manifest,
    /// `<config>/extensions/<id>`.
    pub dir: PathBuf,
    /// `<config>/extension-data/<id>`: survives updates and uninstalls; may not exist yet.
    pub data: PathBuf,
    pub enabled: bool,
    /// What the user consented to. Calls are checked against this, not against the manifest,
    /// which can change on disk.
    pub granted: Vec<Permission>,
}

impl Installed {
    /// A command the manifest names: a bare name is looked up on PATH, a relative path is inside
    /// the extension's folder.
    pub fn program(&self, command: &str) -> PathBuf {
        if command.contains(['/', '\\']) {
            self.dir.join(command)
        } else {
            PathBuf::from(command)
        }
    }
}

/// One entry of `extensions.json`.
#[derive(Serialize, Deserialize)]
struct Record {
    id: String,
    version: String,
    enabled: bool,
    granted: Vec<String>,
    /// Where it was installed from: a git URL, or `index` for a package from an extension index.
    /// None for a folder, and for records written before wai kept it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    source: Option<String>,
}

/// What a record keeps of a source: another computer can install from a git URL or an index,
/// never from this computer's folder.
fn recorded(source: &Source) -> Option<String> {
    match source {
        Source::Folder(_) => None,
        Source::Git { url, .. } => Some(url.clone()),
        Source::Package { .. } => Some(INDEX_SOURCE.into()),
    }
}

/// The recorded source of an extension installed from an extension index.
pub const INDEX_SOURCE: &str = "index";

#[derive(Debug, Clone)]
pub struct ExtStore {
    config_dir: PathBuf,
    installed: Vec<Installed>,
    /// By extension id, the recorded source of those that have one.
    sources: BTreeMap<String, String>,
}

impl ExtStore {
    /// A missing or corrupt `extensions.json` is an empty store.
    pub fn open(config_dir: &Path) -> ExtStore {
        let records: Vec<Record> = std::fs::read(config_dir.join("extensions.json"))
            .ok()
            .and_then(|bytes| serde_json::from_slice(&bytes).ok())
            .unwrap_or_default();
        // ponytail: an extension that no longer loads is left out (and its record goes with the
        // next save); its folder is replaced when it is installed again.
        let installed = records
            .iter()
            .filter_map(|r| {
                load(config_dir, r)
                    .inspect_err(|e| eprintln!("wai: extension {:?} left out: {e}", r.id))
                    .ok()
            })
            .collect();
        let sources = (records.into_iter())
            .filter_map(|r| Some((r.id, r.source?)))
            .collect();
        ExtStore {
            config_dir: config_dir.to_path_buf(),
            installed,
            sources,
        }
    }

    /// Copies or clones `source` into the staging area and parses its manifest. Nothing is
    /// installed, recorded or enabled; dropping the stage removes it (drop it off the main
    /// thread).
    pub fn stage(&self, source: &Source) -> Result<Staged, InstallError> {
        install::stage(&self.config_dir, source)
    }

    /// Has `download` write the package at `url` into the staging area, then stages it as a
    /// `Source::Package` pinned to `sha256`. The download is deleted either way.
    pub fn stage_package(
        &self,
        url: &str,
        sha256: &str,
        download: impl FnOnce(&Path) -> Result<(), String>,
    ) -> Result<Staged, InstallError> {
        let archive = staging_path(&self.config_dir)?.with_extension("tar.gz");
        let source = Source::Package {
            url: url.into(),
            sha256: sha256.into(),
            archive: archive.clone(),
        };
        let staged = download(&archive)
            .map_err(InstallError::Download)
            .and_then(|()| self.stage(&source));
        std::fs::remove_file(&archive).ok();
        staged
    }

    /// Moves the stage into `<config>/extensions/<id>/` and records the consent, enabled. v1
    /// consent is all or nothing: `granted` must be exactly what the manifest asks for. An
    /// installed id is refused here; `update` replaces it.
    pub fn commit(
        &mut self,
        staged: Staged,
        granted: Vec<Permission>,
    ) -> Result<ExtId, InstallError> {
        let asked = &staged.manifest().permissions;
        if !(granted.iter().all(|p| asked.contains(p)) && asked.iter().all(|p| granted.contains(p)))
        {
            return Err(InstallError::Consent);
        }
        let id = staged.manifest().id.clone();
        if self.position(&id).is_ok() {
            return Err(InstallError::AlreadyInstalled(id.as_str().into()));
        }
        let dir = extensions_dir(&self.config_dir).join(id.as_str());
        // A folder without a record is what an interrupted uninstall left.
        remove_dir(&dir)?;
        std::fs::rename(staged.dir(), &dir)?;
        // Only installed extensions' sources are saved: a failed save below leaves no trace.
        match recorded(staged.source()) {
            Some(source) => self.sources.insert(id.as_str().into(), source),
            None => self.sources.remove(id.as_str()),
        };
        self.installed.push(Installed {
            manifest: staged.manifest().clone(),
            dir: dir.clone(),
            data: data_root(&self.config_dir).join(id.as_str()),
            enabled: true,
            granted,
        });
        if let Err(e) = self.save() {
            self.installed.pop();
            std::fs::remove_dir_all(&dir).ok();
            return Err(e.into());
        }
        Ok(id)
    }

    /// Replaces the code of an installed extension with `staged` (same id), keeping `enabled` and
    /// the data folder. `granted` must be exactly what the new manifest asks for. Returns the id
    /// and where the old code folder went: the caller deletes it off the main thread (like
    /// `uninstall`) and stops the extension's processes first.
    pub fn update(
        &mut self,
        staged: Staged,
        granted: Vec<Permission>,
    ) -> Result<(ExtId, PathBuf), InstallError> {
        let asked = &staged.manifest().permissions;
        if !(granted.iter().all(|p| asked.contains(p)) && asked.iter().all(|p| granted.contains(p)))
        {
            return Err(InstallError::Consent);
        }
        let id = staged.manifest().id.clone();
        let ix = self
            .position(&id)
            .map_err(|_| InstallError::NotInstalled(id.as_str().into()))?;
        let dir = self.installed[ix].dir.clone();
        let trash = staging_path(&self.config_dir)?;
        std::fs::rename(&dir, &trash)?;
        if let Err(e) = std::fs::rename(staged.dir(), &dir) {
            std::fs::rename(&trash, &dir).ok();
            return Err(e.into());
        }
        let old_manifest =
            std::mem::replace(&mut self.installed[ix].manifest, staged.manifest().clone());
        let old_granted = std::mem::replace(&mut self.installed[ix].granted, granted);
        if let Err(e) = self.save() {
            self.installed[ix].manifest = old_manifest;
            self.installed[ix].granted = old_granted;
            std::fs::rename(&dir, staged.dir()).ok();
            std::fs::rename(&trash, &dir).ok();
            return Err(e.into());
        }
        Ok((id, trash))
    }

    pub fn list(&self) -> Vec<Installed> {
        self.installed.clone()
    }

    /// Where `id` was installed from (see [`INDEX_SOURCE`]); none for a folder or an old record.
    pub fn source(&self, id: &ExtId) -> Option<&str> {
        self.sources.get(id.as_str()).map(String::as_str)
    }

    pub fn set_enabled(&mut self, id: &ExtId, on: bool) -> std::io::Result<()> {
        let ix = self.position(id)?;
        let was = std::mem::replace(&mut self.installed[ix].enabled, on);
        let saved = self.save();
        if saved.is_err() {
            self.installed[ix].enabled = was;
        }
        saved
    }

    /// Removes the record and moves the folder into the staging area, both quick, and returns
    /// where it went: the caller deletes it off the main thread (launch clears what a crash
    /// leaves). Callers stop the extension's processes first (Review Focus 3): nothing here
    /// knows about them.
    pub fn uninstall(&mut self, id: &ExtId) -> std::io::Result<PathBuf> {
        let ix = self.position(id)?;
        let removed = self.installed.remove(ix);
        if let Err(e) = self.save() {
            self.installed.insert(ix, removed);
            return Err(e);
        }
        let trash = staging_path(&self.config_dir)?;
        match std::fs::rename(&removed.dir, &trash) {
            Err(e) if e.kind() != ErrorKind::NotFound => Err(e),
            _ => Ok(trash),
        }
    }

    fn position(&self, id: &ExtId) -> std::io::Result<usize> {
        let ix = self.installed.iter().position(|i| &i.manifest.id == id);
        ix.ok_or_else(|| {
            std::io::Error::new(
                ErrorKind::NotFound,
                format!("{} is not installed", id.as_str()),
            )
        })
    }

    /// Atomic: a temp file, created with create_new after removing whatever held its name
    /// (R40), renamed over `extensions.json`.
    fn save(&self) -> std::io::Result<()> {
        let records: Vec<Record> = (self.installed.iter())
            .map(|i| Record {
                id: i.manifest.id.as_str().into(),
                version: i.manifest.version.clone(),
                enabled: i.enabled,
                granted: i.granted.iter().map(ToString::to_string).collect(),
                source: self.sources.get(i.manifest.id.as_str()).cloned(),
            })
            .collect();
        std::fs::create_dir_all(&self.config_dir)?;
        let tmp = self.config_dir.join("extensions.json.tmp");
        match std::fs::remove_file(&tmp) {
            Err(e) if e.kind() != ErrorKind::NotFound => return Err(e),
            _ => {}
        }
        let mut file = std::fs::File::create_new(&tmp)?;
        file.write_all(&serde_json::to_vec_pretty(&records)?)?;
        file.sync_all()?;
        std::fs::rename(&tmp, self.config_dir.join("extensions.json"))
    }
}

fn load(config_dir: &Path, r: &Record) -> Result<Installed, String> {
    // Validated: the id names a folder that uninstall removes.
    let id = ExtId::new(&r.id).map_err(|e| e.to_string())?;
    let dir = extensions_dir(config_dir).join(id.as_str());
    let text = wai_settings::read_config(&dir.join(MANIFEST_FILE))
        .map_err(|e| e.to_string())?
        .ok_or("its manifest is gone")?;
    let manifest = parse_manifest(&text, &dir).map_err(|e| e.to_string())?;
    if manifest.id != id {
        return Err(format!("its manifest names {:?}", manifest.id.as_str()));
    }
    let granted = (r.granted.iter())
        .map(|p| parse_permission(p))
        .collect::<Result<_, _>>()
        .map_err(|e| e.to_string())?;
    Ok(Installed {
        manifest,
        dir,
        data: data_root(config_dir).join(id.as_str()),
        enabled: r.enabled,
        granted,
    })
}

/// `remove_dir_all`, where a folder already gone is fine.
fn remove_dir(dir: &Path) -> std::io::Result<()> {
    match std::fs::remove_dir_all(dir) {
        Err(e) if e.kind() != ErrorKind::NotFound => Err(e),
        _ => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    use std::fs::File;

    use flate2::Compression;
    use flate2::write::GzEncoder;

    use super::*;
    use crate::install::sha256_file;

    const MANIFEST: &str = "id = \"pkg\"
name = \"Pkg\"
version = \"0.1.0\"
";

    fn package(dir: &Path) -> PathBuf {
        let path = dir.join("p.tar.gz");
        let gz = GzEncoder::new(File::create(&path).unwrap(), Compression::default());
        let mut tar = tar::Builder::new(gz);
        let mut header = tar::Header::new_gnu();
        header.set_size(MANIFEST.len() as u64);
        header.set_mode(0o644);
        tar.append_data(&mut header, MANIFEST_FILE, MANIFEST.as_bytes())
            .unwrap();
        tar.into_inner().unwrap().finish().unwrap();
        path
    }

    fn records(config: &Path) -> serde_json::Value {
        serde_json::from_slice(&std::fs::read(config.join("extensions.json")).unwrap()).unwrap()
    }

    #[test]
    fn record_source_round_trips() {
        let tmp = tempfile::tempdir().unwrap();
        let config = tmp.path().join("config");
        let archive = package(tmp.path());
        let sha256 = sha256_file(&archive).unwrap();

        // Installed from an index package: recorded as `index`.
        let mut store = ExtStore::open(&config);
        let staged = store
            .stage_package("https://example.com/p.tar.gz", &sha256, |dest| {
                std::fs::copy(&archive, dest)
                    .map(drop)
                    .map_err(|e| e.to_string())
            })
            .unwrap();
        let id = store.commit(staged, vec![]).unwrap();
        assert_eq!(store.source(&id), Some("index"));
        assert_eq!(records(&config)[0]["source"], "index");

        // It survives a reopen and the next save.
        let mut store = ExtStore::open(&config);
        assert_eq!(store.source(&id), Some("index"));
        store.set_enabled(&id, false).unwrap();
        assert_eq!(records(&config)[0]["source"], "index");
        assert_eq!(ExtStore::open(&config).source(&id), Some("index"));

        // A git URL is kept as written.
        let text = r#"[{"id":"pkg","version":"0.1.0","enabled":true,"granted":[],"source":"https://github.com/o/pkg.git"}]"#;
        std::fs::write(config.join("extensions.json"), text).unwrap();
        let mut store = ExtStore::open(&config);
        assert_eq!(store.source(&id), Some("https://github.com/o/pkg.git"));
        store.set_enabled(&id, true).unwrap();
        assert_eq!(
            records(&config)[0]["source"],
            "https://github.com/o/pkg.git"
        );

        // A record from before `source`, and a folder install, have none, and none is written.
        let text = r#"[{"id":"pkg","version":"0.1.0","enabled":true,"granted":[]}]"#;
        std::fs::write(config.join("extensions.json"), text).unwrap();
        let mut store = ExtStore::open(&config);
        assert_eq!(store.list().len(), 1);
        assert_eq!(store.source(&id), None);
        let trash = store.uninstall(&id).unwrap();
        std::fs::remove_dir_all(trash).unwrap();
        let folder = tmp.path().join("src");
        std::fs::create_dir_all(&folder).unwrap();
        std::fs::write(folder.join(MANIFEST_FILE), MANIFEST).unwrap();
        let staged = store.stage(&Source::Folder(folder)).unwrap();
        let id = store.commit(staged, vec![]).unwrap();
        assert_eq!(store.source(&id), None);
        assert!(records(&config)[0].get("source").is_none());
    }
}
