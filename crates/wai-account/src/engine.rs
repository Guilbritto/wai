//! The settings sync: on open, the `wai-sync` gist is read and each item that is newer there is
//! applied here; a local change is uploaded 10 s after the last one. Items are `settings`
//! (`settings.toml` without `terminal.shell`), `extensions` (the installed list) and `ext.<id>`
//! (an extension's declared files, sealed). `<config>/sync.json` keeps what was last synced, so
//! an applied download is not uploaded back.
//!
//! Blocking: callers run it off the UI thread. Time comes in as [`Now`], so the debounce and the
//! retries are tested without waiting.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, UNIX_EPOCH};

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use ring::digest::{SHA256, digest};
use serde::{Deserialize, Serialize};
use wai_ext::{ExtStore, Installed};

use crate::api::{self, Profile};
use crate::extdata::{self, MAX_FILE};
use crate::extensions::{Synced, without_credentials};
use crate::gist::{self, Gist, Gists};
use crate::plan::{Action, Snapshot, Stamp, plan};
use crate::settings::{UNREADABLE, settings_for_upload, write_downloaded};
use crate::store::Stored;

pub const SYNCED: &str = "Synced";
pub const PENDING: &str = "Sync pending";
pub const OFFLINE: &str = "Can't reach the wai server";
pub const REVOKED: &str = "GitHub access was revoked. Sign in again.";

/// Uploads wait this long after the last local change.
pub const DEBOUNCE: Duration = Duration::from_secs(10);
/// The first retry after a failed upload; each next one waits twice as long, up to [`MAX_RETRY`].
pub const FIRST_RETRY: Duration = Duration::from_secs(30);
pub const MAX_RETRY: Duration = Duration::from_secs(5 * 60);

const MANIFEST: &str = "manifest.json";
const SETTINGS: &str = "settings";
const EXTENSIONS: &str = "extensions";
const SYNC_FILE: &str = "sync.json";

/// The account server, as far as the sync needs it: is the session still good?
pub trait Sessions: Send {
    fn me(&self, session: &str) -> Result<Profile, api::Error>;
}

impl Sessions for api::Server {
    fn me(&self, session: &str) -> Result<Profile, api::Error> {
        api::Server::me(self, session)
    }
}

/// The moment a call runs: the monotonic instant for timers, unix ms for change times.
#[derive(Debug, Clone, Copy)]
pub struct Now {
    pub at: Instant,
    pub ms: i64,
}

impl Now {
    pub fn system() -> Self {
        Self {
            at: Instant::now(),
            ms: unix_ms(std::time::SystemTime::now()),
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum Status {
    /// Signed out, or the first sync has not ended yet.
    Idle,
    Synced,
    /// A change waits for GitHub; it is retried.
    Pending,
    /// GitHub refused the token: nothing syncs until the user signs in again.
    Revoked,
    /// The account server refused the session; the caller signs out.
    SessionEnded,
}

/// What the Account section shows of the sync.
#[derive(Debug, Clone, PartialEq)]
pub struct Report {
    pub status: Status,
    /// The last successful sync (unix ms).
    pub last_sync: Option<i64>,
    /// The account server did not answer; the sync goes on with the stored key.
    pub offline: bool,
    /// Items that could not be read or were left out.
    pub notes: Vec<String>,
}

/// One gist item as stamped in `sync.json`: the gist's stamp, and the hash of the local content
/// that matched it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
struct Item {
    changed_at: i64,
    /// The gist's content hash.
    hash: String,
    /// The local content hash after that sync.
    local: String,
}

/// `<config>/sync.json`: what was last synced, for one account.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
struct State {
    account_login: String,
    gist_id: Option<String>,
    items: BTreeMap<String, Item>,
}

#[derive(Serialize, Deserialize)]
struct Manifest {
    version: u32,
    items: Snapshot,
}

/// An item as it is on this computer now.
struct Local {
    /// The gist file's content.
    content: String,
    hash: String,
    /// The file's modification time (unix ms).
    modified: i64,
}

pub struct Engine {
    config: PathBuf,
    gists: Box<dyn Gists + Send>,
    server: Box<dyn Sessions>,
    account: Option<Stored>,
    state: State,
    report: Report,
    /// The extensions list the gist holds, for the offers.
    remote_extensions: Vec<Synced>,
    /// Sealed data of extensions not installed here, by id, applied once installed.
    waiting: BTreeMap<String, (Item, String)>,
    /// Extensions whose data was written since the last [`Engine::take_applied`].
    applied: Vec<String>,
    /// The first sync of this run has ended.
    opened: bool,
    /// When to upload (or retry).
    due: Option<Instant>,
    retry: Duration,
}

impl Engine {
    /// The sync of the account `account` (none: signed out, nothing is ever sent).
    pub fn new(
        config: &Path,
        gists: Box<dyn Gists + Send>,
        server: Box<dyn Sessions>,
        account: Option<Stored>,
    ) -> Self {
        let state: State = std::fs::read(config.join(SYNC_FILE))
            .ok()
            .and_then(|bytes| serde_json::from_slice(&bytes).ok())
            .unwrap_or_default();
        let state = match &account {
            Some(a) if a.login == state.account_login => state,
            Some(a) => State {
                account_login: a.login.clone(),
                ..State::default()
            },
            None => state,
        };
        Self {
            config: config.to_path_buf(),
            gists,
            server,
            account,
            state,
            report: Report {
                status: Status::Idle,
                last_sync: None,
                offline: false,
                notes: Vec::new(),
            },
            remote_extensions: Vec::new(),
            waiting: BTreeMap::new(),
            applied: Vec::new(),
            opened: false,
            due: None,
            retry: FIRST_RETRY,
        }
    }

    pub fn report(&self) -> &Report {
        &self.report
    }

    /// The extensions list of the last download.
    pub fn remote_extensions(&self) -> &[Synced] {
        &self.remote_extensions
    }

    /// The extensions whose data the sync wrote since the last call: a running one restarts to
    /// read it.
    pub fn take_applied(&mut self) -> Vec<String> {
        std::mem::take(&mut self.applied)
    }

    /// When [`Engine::tick`] has work: an upload or a retry.
    pub fn due(&self) -> Option<Instant> {
        self.due
    }

    /// The account is gone (deleted): nothing is sent any more.
    pub fn stop(&mut self) {
        self.account = None;
        self.due = None;
    }

    fn active(&self) -> bool {
        self.account.is_some() && !matches!(self.report.status, Status::Revoked)
    }

    /// wai opened (or the user signed in): checks the session, then applies each newer item of
    /// the gist and uploads each newer local one. A gist that does not exist yet is created.
    pub fn on_open(&mut self, now: Now) {
        let Some(account) = &self.account else { return };
        if !self.active() {
            return;
        }
        match self.server.me(&account.session) {
            Ok(_) => self.report.offline = false,
            Err(api::Error::SessionEnded) => {
                self.account = None;
                self.due = None;
                self.report.status = Status::SessionEnded;
                return;
            }
            Err(_) => self.report.offline = true,
        }
        self.sync_all(now);
    }

    /// A synced file changed here (settings, the installed list, an extension's data): uploaded
    /// [`DEBOUNCE`] after the last change.
    pub fn on_local_change(&mut self, now: Now) {
        if self.active() {
            self.due = Some(now.at + DEBOUNCE);
        }
    }

    /// Runs what is due at `now`.
    pub fn tick(&mut self, now: Now) {
        if !self.active() || self.due.is_none_or(|due| now.at < due) {
            return;
        }
        self.due = None;
        if self.opened {
            self.upload_changes(now);
        } else {
            self.sync_all(now);
        }
    }

    fn installed(&self) -> Vec<Installed> {
        ExtStore::open(&self.config).list()
    }

    fn settings_path(&self) -> PathBuf {
        self.config.join("settings.toml")
    }

    /// Every item present here, with the notes on what was left out.
    fn scan(&self, notes: &mut Vec<String>) -> BTreeMap<String, Local> {
        let mut items = BTreeMap::new();
        let path = self.settings_path();
        if let Ok(text) = std::fs::read_to_string(&path)
            && let Ok(content) = settings_for_upload(&text)
        {
            items.insert(SETTINGS.into(), local(content, modified(&path)));
        }
        let store = ExtStore::open(&self.config);
        let list: Vec<Synced> = (store.list().iter())
            .map(|i| Synced {
                id: i.manifest.id.as_str().into(),
                version: i.manifest.version.clone(),
                // The list is uploaded in plain text: no credential of a git URL goes along.
                source: store.source(&i.manifest.id).map(without_credentials),
            })
            .collect();
        let list = serde_json::to_string(&list).expect("the list serializes");
        let extensions_json = self.config.join("extensions.json");
        items.insert(EXTENSIONS.into(), local(list, modified(&extensions_json)));
        for installed in store.list() {
            if let Some(data) = ext_files(&installed, notes) {
                items.insert(ext_item(installed.manifest.id.as_str()), data);
            }
        }
        items
    }

    /// The local stamp of each item: unchanged since the last sync, it carries that sync's.
    fn snapshot(&self, items: &BTreeMap<String, Local>) -> Snapshot {
        (items.iter())
            .map(|(name, item)| {
                let stamp = match self.state.items.get(name) {
                    Some(synced) if synced.local == item.hash => Stamp {
                        changed_at: synced.changed_at,
                        hash: synced.hash.clone(),
                    },
                    _ => Stamp {
                        changed_at: item.modified,
                        hash: item.hash.clone(),
                    },
                };
                (name.clone(), stamp)
            })
            .collect()
    }

    fn sync_all(&mut self, now: Now) {
        let found = match self.gists.find() {
            Ok(found) => found,
            Err(e) => return self.failed(e, now),
        };
        let mut notes = Vec::new();
        let items = self.scan(&mut notes);
        let result = match found {
            None => self.create(&items, &mut notes),
            Some(gist) => self.merge(gist, &items, &mut notes),
        };
        match result {
            Ok(()) => {
                self.opened = true;
                self.succeeded(notes, now);
            }
            Err(e) => self.failed(e, now),
        }
    }

    /// A new gist with every local item (first sign-in, or the gist was deleted).
    fn create(
        &mut self,
        items: &BTreeMap<String, Local>,
        notes: &mut Vec<String>,
    ) -> Result<(), gist::Error> {
        let stamps: Snapshot = (items.iter())
            .map(|(name, item)| {
                let stamp = Stamp {
                    changed_at: item.modified,
                    hash: item.hash.clone(),
                };
                (name.clone(), stamp)
            })
            .collect();
        let mut files = BTreeMap::new();
        for name in items.keys() {
            if let Some(content) = self.upload_content(name, items, notes) {
                files.insert(file_name(name), content);
            }
        }
        // Data of extensions not installed here stays in the new gist too.
        let mut manifest = stamps.clone();
        for (id, (item, blob)) in &self.waiting {
            files.insert(file_name(&ext_item(id)), blob.clone());
            manifest.insert(ext_item(id), stamp_of(item));
        }
        files.insert(MANIFEST.into(), manifest_text(&manifest));
        // Secret: only someone with the link can read it.
        let made = self.gists.create(&files, false)?;
        self.state.gist_id = Some(made.id);
        self.state.items = (stamps.into_iter())
            .map(|(name, stamp)| {
                let item = Item {
                    changed_at: stamp.changed_at,
                    local: stamp.hash.clone(),
                    hash: stamp.hash,
                };
                (name, item)
            })
            .collect();
        for (id, (item, _)) in &self.waiting {
            self.state.items.insert(ext_item(id), item.clone());
        }
        Ok(())
    }

    /// Applies the gist's newer items here and uploads the newer local ones.
    fn merge(
        &mut self,
        gist: Gist,
        items: &BTreeMap<String, Local>,
        notes: &mut Vec<String>,
    ) -> Result<(), gist::Error> {
        self.state.gist_id = Some(gist.id.clone());
        let mut remote: Snapshot = (gist.files.get(MANIFEST))
            .and_then(|text| serde_json::from_str::<Manifest>(text).ok())
            .map(|m| m.items)
            .unwrap_or_default();
        self.remote_extensions = (gist.files.get(&file_name(EXTENSIONS)))
            .and_then(|text| serde_json::from_str(text).ok())
            .unwrap_or_default();
        let local_stamps = self.snapshot(items);
        let installed = self.installed();
        let mut uploads = BTreeMap::new();
        for (name, action) in plan(&local_stamps, &remote) {
            match action {
                Action::Keep => {
                    if let Some(item) = items.get(&name) {
                        let theirs = &remote[&name];
                        self.state.items.insert(
                            name.clone(),
                            Item {
                                changed_at: theirs.changed_at,
                                hash: theirs.hash.clone(),
                                local: item.hash.clone(),
                            },
                        );
                    }
                }
                Action::Upload => {
                    if let Some(content) = self.upload_content(&name, items, notes) {
                        uploads.insert(file_name(&name), Some(content));
                        remote.insert(name.clone(), local_stamps[&name].clone());
                        let item = Item {
                            changed_at: local_stamps[&name].changed_at,
                            hash: items[&name].hash.clone(),
                            local: items[&name].hash.clone(),
                        };
                        self.state.items.insert(name, item);
                    }
                }
                Action::Apply => {
                    let theirs = remote[&name].clone();
                    let content = gist.files.get(&file_name(&name)).cloned();
                    self.apply(&name, &theirs, content, &installed, items, notes);
                }
            }
        }
        if !uploads.is_empty() {
            uploads.insert(MANIFEST.into(), Some(manifest_text(&remote)));
            self.gists.update(&gist.id, &uploads)?;
        }
        Ok(())
    }

    /// Writes the gist's copy of `name` here. Never installs or uninstalls: a newer list only
    /// changes what is offered.
    fn apply(
        &mut self,
        name: &str,
        theirs: &Stamp,
        content: Option<String>,
        installed: &[Installed],
        items: &BTreeMap<String, Local>,
        notes: &mut Vec<String>,
    ) {
        let Some(content) = content else { return };
        let applied = |local: String| Item {
            changed_at: theirs.changed_at,
            hash: theirs.hash.clone(),
            local,
        };
        if name == SETTINGS {
            let path = self.settings_path();
            if write_downloaded(&path, &content).is_err() {
                notes.push(UNREADABLE.into());
                return;
            }
            let now = std::fs::read_to_string(&path).unwrap_or_default();
            let hash = settings_for_upload(&now).map_or_else(|_| String::new(), |t| hash(&t));
            self.state.items.insert(name.into(), applied(hash));
        } else if name == EXTENSIONS {
            // The local list stays; it matched this stamp as it was.
            let local = items.get(EXTENSIONS).map(|l| l.hash.clone());
            self.state
                .items
                .insert(name.into(), applied(local.unwrap_or_default()));
        } else if let Some(id) = name.strip_prefix("ext.") {
            match installed.iter().find(|i| i.manifest.id.as_str() == id) {
                Some(ext) => {
                    if let Some(item) = self.unpack(ext, theirs, &content, notes) {
                        self.state.items.insert(name.into(), item);
                        self.applied.push(id.into());
                    }
                }
                None => {
                    // Kept in the gist; applied once the extension is installed here.
                    let item = applied(String::new());
                    self.state.items.insert(name.into(), item.clone());
                    self.waiting.insert(id.into(), (item, content));
                }
            }
        }
    }

    /// Opens `blob` into `ext`'s data folder: the stamp it now matches, or none when it does not
    /// open (the local files stay, and a note says so).
    fn unpack(
        &self,
        ext: &Installed,
        theirs: &Stamp,
        blob: &str,
        notes: &mut Vec<String>,
    ) -> Option<Item> {
        let key = &self.account.as_ref()?.key;
        let m = &ext.manifest;
        if let Err(e) = extdata::unpack(m.id.as_str(), &m.name, &ext.data, &m.sync, blob, key) {
            notes.push(e.to_string());
            return None;
        }
        let mut ignored = Vec::new();
        let local = ext_files(ext, &mut ignored).map_or_else(String::new, |l| l.hash);
        Some(Item {
            changed_at: theirs.changed_at,
            hash: theirs.hash.clone(),
            local,
        })
    }

    /// What goes into the gist file of `name`; extension data is sealed now.
    fn upload_content(
        &self,
        name: &str,
        items: &BTreeMap<String, Local>,
        notes: &mut Vec<String>,
    ) -> Option<String> {
        let Some(id) = name.strip_prefix("ext.") else {
            return items.get(name).map(|i| i.content.clone());
        };
        let key = &self.account.as_ref()?.key;
        let ext = self
            .installed()
            .into_iter()
            .find(|i| i.manifest.id.as_str() == id)?;
        match extdata::pack(id, &ext.data, &ext.manifest.sync, key) {
            Ok(packed) => Some(packed.blob),
            Err(e) => {
                notes.push(format!("Could not sync {} data: {e}", ext.manifest.name));
                None
            }
        }
    }

    /// Applies waiting data of extensions installed since, then uploads each item that changed
    /// here since the last sync.
    fn upload_changes(&mut self, now: Now) {
        let mut notes = Vec::new();
        let installed = self.installed();
        let ready: Vec<_> = (self.waiting.keys())
            .filter(|id| {
                installed
                    .iter()
                    .any(|i| i.manifest.id.as_str() == id.as_str())
            })
            .cloned()
            .collect();
        for id in ready {
            if let Some((item, blob)) = self.waiting.remove(&id) {
                let ext = installed.iter().find(|i| i.manifest.id.as_str() == id);
                if let Some(ext) = ext
                    && let Some(done) = self.unpack(ext, &stamp_of(&item), &blob, &mut notes)
                {
                    self.state.items.insert(ext_item(&id), done);
                    self.applied.push(id);
                }
            }
        }
        let items = self.scan(&mut notes);
        let changed: Vec<String> = (items.iter())
            .filter(|(name, item)| {
                (self.state.items.get(*name)).is_none_or(|synced| synced.local != item.hash)
            })
            .map(|(name, _)| name.clone())
            .collect();
        if changed.is_empty() {
            return self.succeeded(notes, now);
        }
        let Some(id) = self.state.gist_id.clone() else {
            return self.sync_all(now);
        };
        let mut manifest: Snapshot = (self.state.items.iter())
            .map(|(name, item)| (name.clone(), stamp_of(item)))
            .collect();
        let mut files = BTreeMap::new();
        let mut done = Vec::new();
        for name in &changed {
            if let Some(content) = self.upload_content(name, &items, &mut notes) {
                let item = &items[name];
                let changed_at = item.modified;
                manifest.insert(
                    name.clone(),
                    Stamp {
                        changed_at,
                        hash: item.hash.clone(),
                    },
                );
                files.insert(file_name(name), Some(content));
                done.push((name.clone(), changed_at, item.hash.clone()));
            }
        }
        files.insert(MANIFEST.into(), Some(manifest_text(&manifest)));
        match self.gists.update(&id, &files) {
            Ok(()) => {
                for (name, changed_at, hash) in done {
                    let item = Item {
                        changed_at,
                        local: hash.clone(),
                        hash,
                    };
                    self.state.items.insert(name, item);
                }
                self.succeeded(notes, now);
            }
            Err(gist::Error::Missing) => {
                // Deleted on GitHub: a new one holds everything.
                match self.create(&items, &mut notes) {
                    Ok(()) => self.succeeded(notes, now),
                    Err(e) => self.failed(e, now),
                }
            }
            Err(e) => self.failed(e, now),
        }
    }

    fn succeeded(&mut self, notes: Vec<String>, now: Now) {
        self.report.status = Status::Synced;
        self.report.last_sync = Some(now.ms);
        self.report.notes = notes;
        self.retry = FIRST_RETRY;
        self.save();
    }

    fn failed(&mut self, error: gist::Error, now: Now) {
        match error {
            gist::Error::Revoked => {
                self.report.status = Status::Revoked;
                self.due = None;
            }
            // A gist gone between the read and the write: the retry creates a new one.
            gist::Error::Missing | gist::Error::Retry(_) => {
                if matches!(error, gist::Error::Missing) {
                    self.state.gist_id = None;
                    self.opened = false;
                }
                self.report.status = Status::Pending;
                self.due = Some(now.at + self.retry);
                self.retry = (self.retry * 2).min(MAX_RETRY);
            }
        }
    }

    fn save(&self) {
        let text = serde_json::to_vec_pretty(&self.state).expect("the state serializes");
        let path = self.config.join(SYNC_FILE);
        let tmp = self.config.join("sync.json.tmp");
        // ponytail: a state that will not save makes the next open apply or upload again.
        if std::fs::write(&tmp, text).is_ok() {
            std::fs::rename(&tmp, &path).ok();
        }
    }
}

fn unix_ms(time: std::time::SystemTime) -> i64 {
    time.duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as i64)
}

/// A file's modification time (unix ms); 0 when it has none.
fn modified(path: &Path) -> i64 {
    std::fs::metadata(path)
        .and_then(|m| m.modified())
        .map_or(0, unix_ms)
}

fn hash(text: &str) -> String {
    digest(&SHA256, text.as_bytes())
        .as_ref()
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

fn local(content: String, modified: i64) -> Local {
    Local {
        hash: hash(&content),
        content,
        modified,
    }
}

fn ext_item(id: &str) -> String {
    format!("ext.{id}")
}

/// The gist file that holds item `name`.
fn file_name(name: &str) -> String {
    match name {
        SETTINGS => "settings.toml".into(),
        EXTENSIONS => "extensions.json".into(),
        ext => format!("{ext}.bin"),
    }
}

fn stamp_of(item: &Item) -> Stamp {
    Stamp {
        changed_at: item.changed_at,
        hash: item.hash.clone(),
    }
}

fn manifest_text(items: &Snapshot) -> String {
    let manifest = Manifest {
        version: 1,
        items: items.clone(),
    };
    serde_json::to_string(&manifest).expect("the manifest serializes")
}

/// `ext`'s declared files present here, hashed over their plain content (the sealed blob differs
/// each time). None when it declares none or none exist yet; files over [`MAX_FILE`] are left
/// out and named in `notes`.
fn ext_files(ext: &Installed, notes: &mut Vec<String>) -> Option<Local> {
    let mut files = BTreeMap::new();
    let mut newest = 0;
    for path in &ext.manifest.sync {
        let full = ext.data.join(path);
        let Ok(meta) = std::fs::metadata(&full) else {
            continue;
        };
        if meta.len() > MAX_FILE {
            notes.push(format!(
                "{path} of {} is over 512 KB and was not synced.",
                ext.manifest.name
            ));
        } else if meta.is_file()
            && let Ok(bytes) = std::fs::read(&full)
        {
            files.insert(path.clone(), STANDARD.encode(bytes));
            newest = newest.max(modified(&full));
        }
    }
    if files.is_empty() {
        return None;
    }
    let plain = serde_json::to_string(&files).expect("the files serialize");
    Some(Local {
        hash: hash(&plain),
        content: String::new(),
        modified: newest,
    })
}

#[cfg(test)]
pub(crate) mod tests {
    use std::sync::{Arc, Mutex, PoisonError};

    use serde_json::Value;
    use wai_ext::{ExtId, Source};

    use super::*;
    use crate::store::tests::stored;

    /// GitHub's gists in memory: the one wai gist, every call made, and the errors to answer.
    #[derive(Default)]
    pub(crate) struct GistsState {
        pub gist: Option<Gist>,
        pub calls: Vec<String>,
        /// Answered (and used up) by the next calls, in order.
        pub errors: Vec<gist::Error>,
        pub next_id: u32,
        /// The `public` flag of each gist created.
        pub created_public: Vec<bool>,
    }

    #[derive(Clone, Default)]
    pub(crate) struct FakeGists(pub Arc<Mutex<GistsState>>);

    impl FakeGists {
        pub(crate) fn with(&self) -> std::sync::MutexGuard<'_, GistsState> {
            self.0.lock().unwrap_or_else(PoisonError::into_inner)
        }

        fn call(&self, call: String) -> Result<(), gist::Error> {
            let mut state = self.with();
            state.calls.push(call);
            match state.errors.is_empty() {
                true => Ok(()),
                false => Err(state.errors.remove(0)),
            }
        }

        pub(crate) fn calls(&self) -> Vec<String> {
            self.with().calls.clone()
        }

        pub(crate) fn file(&self, name: &str) -> Option<String> {
            (self.with().gist.as_ref()).and_then(|g| g.files.get(name).cloned())
        }

        fn manifest(&self) -> Snapshot {
            let text = self.file(MANIFEST).expect("a manifest");
            serde_json::from_str::<Manifest>(&text).unwrap().items
        }
    }

    impl Gists for FakeGists {
        fn find(&self) -> Result<Option<Gist>, gist::Error> {
            self.call("find".into())?;
            Ok(self.with().gist.clone())
        }

        fn create(
            &self,
            files: &BTreeMap<String, String>,
            public: bool,
        ) -> Result<Gist, gist::Error> {
            self.call("create".into())?;
            let mut state = self.with();
            state.created_public.push(public);
            state.next_id += 1;
            let made = Gist {
                id: format!("g{}", state.next_id),
                files: files.clone(),
            };
            state.gist = Some(made.clone());
            Ok(made)
        }

        fn update(
            &self,
            id: &str,
            files: &BTreeMap<String, Option<String>>,
        ) -> Result<(), gist::Error> {
            let names: Vec<_> = files.keys().map(String::as_str).collect();
            self.call(format!("update {id} {}", names.join(",")))?;
            let mut state = self.with();
            let Some(gist) = state.gist.as_mut().filter(|g| g.id == id) else {
                return Err(gist::Error::Missing);
            };
            for (name, content) in files {
                match content {
                    Some(c) => gist.files.insert(name.clone(), c.clone()),
                    None => gist.files.remove(name),
                };
            }
            Ok(())
        }

        fn delete(&self, id: &str) -> Result<(), gist::Error> {
            self.call(format!("delete {id}"))?;
            self.with().gist = None;
            Ok(())
        }
    }

    /// The account server in memory: every session it was asked about, and its answer.
    #[derive(Clone)]
    pub(crate) struct FakeServer {
        pub calls: Arc<Mutex<Vec<String>>>,
        /// None: it answers; a status: that error; 0: unreachable.
        pub down: Option<u16>,
    }

    impl FakeServer {
        pub(crate) fn up() -> Self {
            Self {
                calls: Arc::default(),
                down: None,
            }
        }

        pub(crate) fn calls(&self) -> Vec<String> {
            self.calls.lock().unwrap().clone()
        }
    }

    impl Sessions for FakeServer {
        fn me(&self, session: &str) -> Result<Profile, api::Error> {
            self.calls.lock().unwrap().push(format!("me {session}"));
            match self.down {
                None => Ok(Profile {
                    id: 7,
                    login: "octocat".into(),
                    avatar_url: "https://a/1".into(),
                }),
                Some(401) => Err(api::Error::SessionEnded),
                Some(0) => Err(api::Error::Other(anyhow::anyhow!("connection refused"))),
                Some(status) => Err(api::Error::Status(status)),
            }
        }
    }

    pub(crate) struct Setup {
        pub config: tempfile::TempDir,
        pub gists: FakeGists,
        pub server: FakeServer,
        pub start: Instant,
    }

    impl Setup {
        pub(crate) fn new() -> Self {
            Self {
                config: tempfile::tempdir().unwrap(),
                gists: FakeGists::default(),
                server: FakeServer::up(),
                start: Instant::now(),
            }
        }

        fn path(&self) -> &Path {
            self.config.path()
        }

        pub(crate) fn engine(&self, account: Option<Stored>) -> Engine {
            Engine::new(
                self.path(),
                Box::new(self.gists.clone()),
                Box::new(self.server.clone()),
                account,
            )
        }

        /// `secs` seconds after the start, at unix time `1_000_000 + secs` s.
        pub(crate) fn at(&self, secs: u64) -> Now {
            Now {
                at: self.start + Duration::from_secs(secs),
                ms: (1_000_000 + secs as i64) * 1000,
            }
        }

        pub(crate) fn write_settings(&self, text: &str) {
            std::fs::write(self.path().join("settings.toml"), text).unwrap();
        }

        pub(crate) fn settings(&self) -> String {
            std::fs::read_to_string(self.path().join("settings.toml")).unwrap()
        }

        /// Installs `id` (no process) from a folder; `sync` is its `[sync] files`.
        pub(crate) fn install(&self, id: &str, sync: &[&str]) {
            install(self.path(), id, sync);
        }

        pub(crate) fn installed(&self) -> Vec<String> {
            (ExtStore::open(self.path()).list().iter())
                .map(|i| i.manifest.id.as_str().to_string())
                .collect()
        }

        pub(crate) fn data(&self, id: &str) -> PathBuf {
            self.path().join("extension-data").join(id)
        }
    }

    pub(crate) fn install(config: &Path, id: &str, sync: &[&str]) {
        let src = config.join(format!("src-{id}"));
        std::fs::create_dir_all(&src).unwrap();
        let files: Vec<_> = sync.iter().map(|f| format!("{f:?}")).collect();
        let manifest = format!(
            "api = \"1.23\"\nid = \"{id}\"\nname = \"{id} ext\"\nversion = \"1.0.0\"\n[sync]\nfiles = [{}]\n",
            files.join(", ")
        );
        std::fs::write(src.join("wai-extension.toml"), manifest).unwrap();
        let mut store = ExtStore::open(config);
        let staged = store.stage(&Source::Folder(src)).unwrap();
        store.commit(staged, Vec::new()).unwrap();
    }

    fn uninstall(config: &Path, id: &str) {
        let mut store = ExtStore::open(config);
        store.uninstall(&ExtId::new(id).unwrap()).unwrap();
    }

    fn sealed(id: &str, files: &[(&str, &[u8])]) -> String {
        let dir = tempfile::tempdir().unwrap();
        let declared: Vec<String> = files.iter().map(|(p, _)| p.to_string()).collect();
        for (path, bytes) in files {
            std::fs::write(dir.path().join(path), bytes).unwrap();
        }
        extdata::pack(id, dir.path(), &declared, &stored().key)
            .unwrap()
            .blob
    }

    /// A wai gist as another computer left it: `items` are (file, content, changed_at).
    fn remote(gists: &FakeGists, items: &[(&str, &str, i64)]) {
        let mut files = BTreeMap::new();
        let mut manifest = Snapshot::new();
        for (name, content, at) in items {
            let item = match *name {
                "settings.toml" => SETTINGS.to_string(),
                "extensions.json" => EXTENSIONS.to_string(),
                ext => ext.trim_end_matches(".bin").to_string(),
            };
            manifest.insert(
                item,
                Stamp {
                    changed_at: *at,
                    hash: hash(content),
                },
            );
            files.insert(name.to_string(), content.to_string());
        }
        files.insert(MANIFEST.into(), manifest_text(&manifest));
        gists.with().gist = Some(Gist {
            id: "w1".into(),
            files,
        });
    }

    /// Far in the future: newer than any file here.
    const LATER: i64 = 9_000_000_000_000;

    #[test]
    fn engine_signed_out_makes_no_requests() {
        let s = Setup::new();
        s.write_settings("[appearance]\ntheme = \"dark\"\n");
        s.install("wai-notes", &["config.json"]);
        let mut engine = s.engine(None);
        engine.on_open(s.at(0));
        engine.on_local_change(s.at(1));
        engine.tick(s.at(60));
        engine.tick(s.at(3600));

        assert!(s.gists.calls().is_empty());
        assert!(s.server.calls().is_empty());
        assert_eq!(engine.due(), None);
        assert_eq!(engine.report().status, Status::Idle);
        assert!(!s.path().join("sync.json").exists());
    }

    #[test]
    fn first_sign_in_creates_gist_and_uploads() {
        let s = Setup::new();
        s.write_settings("[appearance]\ntheme = \"dark\"\n\n[terminal]\nshell = \"/bin/zsh\"\n");
        s.install("wai-notes", &[]);
        let mut engine = s.engine(Some(stored()));
        engine.on_open(s.at(0));

        assert_eq!(s.server.calls(), ["me wai-session-token-1"]);
        assert_eq!(s.gists.calls(), ["find", "create"]);
        // A secret gist, never a public one.
        assert_eq!(s.gists.with().created_public, [false]);
        assert_eq!(
            s.gists.file("settings.toml").as_deref(),
            Some("[appearance]\ntheme = \"dark\"\n\n[terminal]\n")
        );
        let list: Value = serde_json::from_str(&s.gists.file("extensions.json").unwrap()).unwrap();
        assert_eq!(
            list,
            serde_json::json!([{"id": "wai-notes", "version": "1.0.0"}])
        );
        let manifest = s.gists.manifest();
        assert_eq!(
            manifest.keys().collect::<Vec<_>>(),
            ["extensions", "settings"]
        );
        assert_eq!(
            manifest["settings"].hash,
            hash("[appearance]\ntheme = \"dark\"\n\n[terminal]\n")
        );
        assert_eq!(engine.report().status, Status::Synced);
        assert_eq!(engine.report().last_sync, Some(s.at(0).ms));

        // The next open finds that one gist and creates no other.
        let mut again = s.engine(Some(stored()));
        again.on_open(s.at(5));
        assert_eq!(s.gists.calls(), ["find", "create", "find"]);
    }

    #[test]
    fn sync_uploads_git_sources_without_credentials() {
        let s = Setup::new();
        for id in ["wai-a", "wai-b", "wai-c", "wai-d"] {
            s.install(id, &[]);
        }
        // Record git sources as an install from these URLs leaves them.
        let path = s.path().join("extensions.json");
        let mut records: Vec<Value> =
            serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
        let sources = [
            "https://x-access-token:ghp_secret1@github.com/o/a.git",
            "https://ghp_secret2@github.com/o/b",
            "https://github.com/o/c.git",
            "git@github.com:o/d.git",
        ];
        for (record, source) in records.iter_mut().zip(sources) {
            record["source"] = source.into();
        }
        std::fs::write(&path, serde_json::to_vec(&records).unwrap()).unwrap();

        let mut engine = s.engine(Some(stored()));
        engine.on_open(s.at(0));

        let uploaded = s.gists.file("extensions.json").unwrap();
        assert!(!uploaded.contains("ghp_secret"), "{uploaded}");
        assert!(!uploaded.contains("x-access-token"), "{uploaded}");
        let list: Value = serde_json::from_str(&uploaded).unwrap();
        assert_eq!(
            list,
            serde_json::json!([
                {"id": "wai-a", "version": "1.0.0", "source": "https://github.com/o/a.git"},
                {"id": "wai-b", "version": "1.0.0", "source": "https://github.com/o/b"},
                {"id": "wai-c", "version": "1.0.0", "source": "https://github.com/o/c.git"},
                {"id": "wai-d", "version": "1.0.0", "source": "git@github.com:o/d.git"},
            ])
        );
        // The local record keeps what the user installed from.
        assert!(
            std::fs::read_to_string(&path)
                .unwrap()
                .contains("ghp_secret1")
        );
    }

    #[test]
    fn file_over_512kb_named_in_sync_status() {
        let s = Setup::new();
        s.install("wai-notes", &["big.json", "edge.json"]);
        std::fs::create_dir_all(s.data("wai-notes")).unwrap();
        std::fs::write(
            s.data("wai-notes").join("big.json"),
            vec![b'a'; 512 * 1024 + 1],
        )
        .unwrap();
        std::fs::write(
            s.data("wai-notes").join("edge.json"),
            vec![b'b'; 512 * 1024],
        )
        .unwrap();
        let mut engine = s.engine(Some(stored()));
        engine.on_open(s.at(0));

        let note = "big.json of wai-notes ext is over 512 KB and was not synced.";
        assert_eq!(engine.report().notes, [note]);
        // Exactly 512 KB still syncs; the larger file is not in the blob.
        let blob = s.gists.file("ext.wai-notes.bin").unwrap();
        let other = tempfile::tempdir().unwrap();
        let declared = ["big.json".to_string(), "edge.json".to_string()];
        extdata::unpack(
            "wai-notes",
            "wai-notes ext",
            other.path(),
            &declared,
            &blob,
            &stored().key,
        )
        .unwrap();
        assert_eq!(
            std::fs::read(other.path().join("edge.json")).unwrap(),
            vec![b'b'; 512 * 1024]
        );
        assert!(!other.path().join("big.json").exists());

        // The Account section shows the note under the status.
        let state = crate::signin::State::SignedIn {
            login: "octocat".into(),
            avatar_url: "https://a/1".into(),
        };
        let view = crate::view::account_view(&state, Some(engine.report()), &|_| String::new());
        let last = view.lines.last().unwrap();
        assert_eq!(last.text, note);
        assert_eq!(last.tone, crate::view::Tone::Warning);
    }

    #[test]
    fn settings_change_uploads_after_debounce() {
        let s = Setup::new();
        s.write_settings("[appearance]\ntheme = \"dark\"\n");
        let mut engine = s.engine(Some(stored()));
        engine.on_open(s.at(0));
        assert_eq!(s.gists.calls(), ["find", "create"]);

        s.write_settings("[appearance]\ntheme = \"light\"\n");
        engine.on_local_change(s.at(100));
        // A second change restarts the wait.
        s.write_settings("[appearance]\ntheme = \"solarized\"\n");
        engine.on_local_change(s.at(105));
        assert_eq!(engine.due(), Some(s.at(115).at));
        engine.tick(s.at(114));
        assert_eq!(s.gists.calls().len(), 2, "nothing before 10 s");

        engine.tick(s.at(115));
        assert_eq!(s.gists.calls()[2], "update g1 manifest.json,settings.toml");
        assert_eq!(
            s.gists.file("settings.toml").as_deref(),
            Some("[appearance]\ntheme = \"solarized\"\n")
        );
        assert_eq!(
            s.gists.manifest()["settings"].hash,
            hash("[appearance]\ntheme = \"solarized\"\n")
        );
        assert_eq!(engine.report().last_sync, Some(s.at(115).ms));

        // A change event with nothing new uploads nothing.
        engine.on_local_change(s.at(200));
        engine.tick(s.at(210));
        assert_eq!(s.gists.calls().len(), 3);
    }

    #[test]
    fn open_applies_newer_items_then_synced() {
        let s = Setup::new();
        s.write_settings("[appearance]\ntheme = \"dark\"\n\n[terminal]\nshell = \"/bin/zsh\"\n");
        s.install("wai-notes", &["config.json"]);
        let blob = sealed("wai-notes", &[("config.json", b"{\"from\":\"A\"}")]);
        remote(
            &s.gists,
            &[
                ("settings.toml", "[appearance]\ntheme = \"light\"\n", LATER),
                ("ext.wai-notes.bin", &blob, LATER),
            ],
        );
        let mut engine = s.engine(Some(stored()));
        assert_eq!(engine.report().status, Status::Idle);
        engine.on_open(s.at(0));

        let settings: toml::Table = toml::from_str(&s.settings()).unwrap();
        assert_eq!(settings["appearance"]["theme"].as_str(), Some("light"));
        assert_eq!(settings["terminal"]["shell"].as_str(), Some("/bin/zsh"));
        assert_eq!(
            std::fs::read(s.data("wai-notes").join("config.json")).unwrap(),
            b"{\"from\":\"A\"}"
        );
        assert_eq!(engine.take_applied(), ["wai-notes"]);
        assert!(engine.take_applied().is_empty());
        assert_eq!(engine.report().status, Status::Synced);
        assert_eq!(engine.report().last_sync, Some(s.at(0).ms));
        assert!(engine.report().notes.is_empty());
        // Only the list was not in the gist: it goes up; the applied items do not.
        assert_eq!(
            s.gists.calls(),
            ["find", "update w1 extensions.json,manifest.json"]
        );

        // The applied download is not echoed back, now or on the next open.
        engine.on_local_change(s.at(20));
        engine.tick(s.at(30));
        let mut again = s.engine(Some(stored()));
        again.on_open(s.at(40));
        assert_eq!(s.gists.calls().len(), 3);
        assert_eq!(s.gists.calls()[2], "find");
        assert_eq!(
            s.gists.file("settings.toml").as_deref(),
            Some("[appearance]\ntheme = \"light\"\n")
        );
    }

    #[test]
    fn extension_install_uploads_list() {
        let s = Setup::new();
        let mut engine = s.engine(Some(stored()));
        engine.on_open(s.at(0));
        assert_eq!(s.gists.file("extensions.json").as_deref(), Some("[]"));

        s.install("wai-notes", &[]);
        engine.on_local_change(s.at(50));
        engine.tick(s.at(60));
        let list: Vec<Synced> =
            serde_json::from_str(&s.gists.file("extensions.json").unwrap()).unwrap();
        assert_eq!(
            list.iter().map(|e| e.id.as_str()).collect::<Vec<_>>(),
            ["wai-notes"]
        );
        assert_eq!(
            s.gists.calls()[2],
            "update g1 extensions.json,manifest.json"
        );

        uninstall(s.path(), "wai-notes");
        engine.on_local_change(s.at(70));
        engine.tick(s.at(80));
        assert_eq!(s.gists.file("extensions.json").as_deref(), Some("[]"));
        assert_eq!(s.gists.calls().len(), 4);
    }

    #[test]
    fn download_never_installs_or_uninstalls() {
        let s = Setup::new();
        s.install("mine", &[]);
        let theirs = r#"[{"id":"wai-notes","version":"1.0.0","source":"index"},{"id":"wai-todo","version":"2.0.0"}]"#;
        remote(&s.gists, &[("extensions.json", theirs, LATER)]);
        let extensions_dir: Vec<_> = std::fs::read_dir(s.path().join("extensions"))
            .unwrap()
            .map(|e| e.unwrap().file_name())
            .collect();
        let mut engine = s.engine(Some(stored()));
        engine.on_open(s.at(0));

        assert_eq!(s.installed(), ["mine"]);
        let after: Vec<_> = std::fs::read_dir(s.path().join("extensions"))
            .unwrap()
            .map(|e| e.unwrap().file_name())
            .collect();
        assert_eq!(after, extensions_dir);
        // What the other computer has is offered instead.
        let remote: Vec<_> = engine
            .remote_extensions()
            .iter()
            .map(|e| e.id.as_str())
            .collect();
        assert_eq!(remote, ["wai-notes", "wai-todo"]);
        assert_eq!(engine.report().status, Status::Synced);
        // The newer list from the gist is not overwritten by this computer's.
        assert_eq!(s.gists.file("extensions.json").as_deref(), Some(theirs));
    }

    #[test]
    fn data_for_missing_extension_applies_after_install() {
        let s = Setup::new();
        let blob = sealed("wai-notes", &[("config.json", b"{\"from\":\"A\"}")]);
        remote(&s.gists, &[("ext.wai-notes.bin", &blob, LATER)]);
        let mut engine = s.engine(Some(stored()));
        engine.on_open(s.at(0));
        assert!(!s.data("wai-notes").exists());
        // Kept in the gist.
        assert_eq!(
            s.gists.file("ext.wai-notes.bin").as_deref(),
            Some(blob.as_str())
        );

        s.install("wai-notes", &["config.json"]);
        engine.on_local_change(s.at(30));
        engine.tick(s.at(40));
        assert_eq!(
            std::fs::read(s.data("wai-notes").join("config.json")).unwrap(),
            b"{\"from\":\"A\"}"
        );
        // Only the list went up; the data stays as the gist had it.
        assert_eq!(
            s.gists.file("ext.wai-notes.bin").as_deref(),
            Some(blob.as_str())
        );
        assert_eq!(
            s.gists.calls().last().unwrap(),
            "update w1 extensions.json,manifest.json"
        );
    }

    #[test]
    fn server_unreachable_keeps_session_and_shows_offline() {
        let mut s = Setup::new();
        s.server.down = Some(0);
        s.write_settings("[appearance]\ntheme = \"dark\"\n");
        let mut engine = s.engine(Some(stored()));
        engine.on_open(s.at(0));

        assert!(engine.report().offline);
        assert_eq!(engine.report().status, Status::Synced);
        // Synced with the stored key anyway.
        assert_eq!(s.gists.calls(), ["find", "create"]);
        engine.on_local_change(s.at(10));
        assert_eq!(engine.due(), Some(s.at(20).at));
        assert_eq!(OFFLINE, "Can't reach the wai server");

        // A server that refuses the session ends it instead.
        let mut ended = Setup::new();
        ended.server.down = Some(401);
        let mut engine = ended.engine(Some(stored()));
        engine.on_open(ended.at(0));
        assert_eq!(engine.report().status, Status::SessionEnded);
        assert!(ended.gists.calls().is_empty());
    }

    #[test]
    fn gist_failure_keeps_pending_and_backs_off() {
        let s = Setup::new();
        s.write_settings("a = 1\n");
        let mut engine = s.engine(Some(stored()));
        engine.on_open(s.at(0));
        let retry = || gist::Error::Retry("GitHub answered HTTP 429".into());
        s.gists.with().errors = vec![retry(), retry(), retry(), retry(), retry(), retry()];

        s.write_settings("a = 2\n");
        engine.on_local_change(s.at(100));
        engine.tick(s.at(110));
        assert_eq!(engine.report().status, Status::Pending);
        assert_eq!(PENDING, "Sync pending");
        // 30 s, then doubling, up to every 5 minutes.
        let mut at = 110;
        for wait in [30, 60, 120, 240, 300] {
            assert_eq!(engine.due(), Some(s.at(at + wait).at), "after {at}");
            engine.tick(s.at(at + wait - 1));
            assert_eq!(engine.due(), Some(s.at(at + wait).at));
            at += wait;
            engine.tick(s.at(at));
            assert_eq!(engine.report().status, Status::Pending);
        }
        assert_eq!(engine.due(), Some(s.at(at + 300).at));
        // The change is still waiting: nothing reached the gist.
        assert_eq!(s.gists.file("settings.toml").as_deref(), Some("a = 1\n"));
    }

    #[test]
    fn pending_success_shows_synced() {
        let s = Setup::new();
        s.write_settings("a = 1\n");
        let mut engine = s.engine(Some(stored()));
        engine.on_open(s.at(0));
        s.gists.with().errors = vec![gist::Error::Retry("no answer".into())];

        s.write_settings("a = 2\n");
        engine.on_local_change(s.at(100));
        engine.tick(s.at(110));
        assert_eq!(engine.report().status, Status::Pending);
        assert_eq!(engine.report().last_sync, Some(s.at(0).ms));

        engine.tick(s.at(140));
        assert_eq!(engine.report().status, Status::Synced);
        assert_eq!(engine.report().last_sync, Some(s.at(140).ms));
        assert_eq!(s.gists.file("settings.toml").as_deref(), Some("a = 2\n"));
        assert_eq!(engine.due(), None);
        assert_eq!(SYNCED, "Synced");
    }

    #[test]
    fn gist_401_shows_revoked_and_stops() {
        let s = Setup::new();
        s.write_settings("a = 1\n");
        s.gists.with().errors = vec![gist::Error::Revoked];
        let mut engine = s.engine(Some(stored()));
        engine.on_open(s.at(0));
        assert_eq!(engine.report().status, Status::Revoked);
        assert_eq!(REVOKED, "GitHub access was revoked. Sign in again.");
        assert_eq!(engine.due(), None);

        // Nothing syncs any more.
        s.write_settings("a = 2\n");
        engine.on_local_change(s.at(10));
        engine.tick(s.at(30));
        engine.on_open(s.at(60));
        assert_eq!(s.gists.calls(), ["find"]);
        assert_eq!(engine.report().status, Status::Revoked);
    }

    #[test]
    fn deleted_gist_recreated_on_upload() {
        let s = Setup::new();
        s.write_settings("a = 1\n");
        let mut engine = s.engine(Some(stored()));
        engine.on_open(s.at(0));
        // The user deletes it on GitHub.
        s.gists.with().gist = None;

        s.write_settings("a = 2\n");
        engine.on_local_change(s.at(100));
        engine.tick(s.at(110));
        let calls = s.gists.calls();
        assert_eq!(calls[2], "update g1 manifest.json,settings.toml");
        assert_eq!(calls[3], "create");
        assert_eq!(s.gists.with().gist.as_ref().unwrap().id, "g2");
        assert_eq!(s.gists.file("settings.toml").as_deref(), Some("a = 2\n"));
        assert!(s.gists.file("extensions.json").is_some());
        assert_eq!(engine.report().status, Status::Synced);

        // Later uploads go to the new one.
        s.write_settings("a = 3\n");
        engine.on_local_change(s.at(200));
        engine.tick(s.at(210));
        assert_eq!(s.gists.calls()[4], "update g2 manifest.json,settings.toml");
    }
}
