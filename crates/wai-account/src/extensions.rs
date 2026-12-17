//! The installed-extensions list as the gist holds it (`extensions.json`), and what a download
//! offers: the extensions installed on another computer and missing here. The sync never
//! installs or uninstalls; the user does, through the normal consent dialog.

use serde::{Deserialize, Serialize};
use wai_ext::index::Listing;

/// The Extensions page's section of offers, and what an offer that cannot be installed says.
pub const FROM_OTHER_COMPUTERS: &str = "From your other computers";
pub const NOT_LISTED: &str = "Not in your extension indexes";

/// One entry of the synced list.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Synced {
    pub id: String,
    pub version: String,
    /// A git URL, `index`, or none (see `wai_ext::ExtStore::source`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source: Option<String>,
}

/// A synced extension not installed here.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Offer {
    pub id: String,
    /// Found in one of this computer's indexes with a package for it, or installed from a git
    /// URL. Otherwise it reads "Not in your extension indexes".
    pub installable: bool,
}

/// `source` without the user name or password an https git URL may carry
/// (`https://user:token@host/…` → `https://host/…`); anything else as it is.
pub fn without_credentials(source: &str) -> String {
    let Some(rest) = source.strip_prefix("https://") else {
        return source.to_string();
    };
    let authority_end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
    match rest[..authority_end].rfind('@') {
        Some(at) => format!("https://{}", &rest[at + 1..]),
        None => source.to_string(),
    }
}

/// The synced extensions missing from `installed`, in the synced order.
pub fn missing(synced: &[Synced], installed: &[&str], indexes: &[Listing]) -> Vec<Offer> {
    (synced.iter())
        .filter(|s| !installed.contains(&s.id.as_str()))
        .map(|s| {
            let listed = (indexes.iter()).any(|l| l.id.as_str() == s.id && l.package().is_some());
            let git = (s.source.as_deref())
                .is_some_and(|url| wai_ext::check_git_source(url, None).is_ok());
            Offer {
                id: s.id.clone(),
                installable: listed || git,
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use wai_ext::ExtId;
    use wai_ext::index::Package;

    use super::*;

    fn synced(id: &str, source: Option<&str>) -> Synced {
        Synced {
            id: id.into(),
            version: "1.0.0".into(),
            source: source.map(Into::into),
        }
    }

    fn listing(id: &str) -> Listing {
        Listing {
            id: ExtId::new(id).unwrap(),
            name: id.into(),
            version: "1.0.0".into(),
            description: None,
            repository: None,
            icon: None,
            packages: BTreeMap::from([(
                "any".to_string(),
                Package {
                    url: format!("https://example.com/{id}.tar.gz"),
                    sha256: "0".repeat(64),
                },
            )]),
        }
    }

    #[test]
    fn missing_extensions_listed() {
        let list = [
            synced("wai-notes", Some("index")),
            synced("wai-todo", Some("index")),
            synced("wai-git", Some("https://github.com/o/wai-git.git")),
        ];
        let indexes = [listing("wai-notes"), listing("wai-todo")];

        let offers = missing(&list, &["wai-todo"], &indexes);
        assert_eq!(
            offers,
            [
                Offer {
                    id: "wai-notes".into(),
                    installable: true
                },
                Offer {
                    id: "wai-git".into(),
                    installable: true
                },
            ]
        );

        // All installed: nothing offered. Installed here but not synced: not touched either.
        assert!(
            missing(
                &list,
                &["wai-git", "wai-notes", "wai-todo", "mine"],
                &indexes
            )
            .is_empty()
        );
        assert!(missing(&[], &["mine"], &indexes).is_empty());
    }

    #[test]
    fn unknown_source_not_installable() {
        let list = [
            // Installed from a folder on the other computer.
            synced("from-folder", None),
            // From an index this computer does not have.
            synced("other-index", Some("index")),
            synced("odd", Some("/Users/me/ext")),
            synced("plain-http", Some("http://example.com/x.git")),
        ];
        let offers = missing(&list, &[], &[listing("wai-notes")]);
        assert_eq!(offers.len(), 4);
        for offer in &offers {
            assert!(!offer.installable, "{offer:?}");
        }

        // The same id found in an index here is installable, whatever its source.
        let offers = missing(&list[..1], &[], &[listing("from-folder")]);
        assert_eq!(
            offers,
            [Offer {
                id: "from-folder".into(),
                installable: true
            }]
        );

        // An index entry with no package for this computer cannot be installed from.
        let mut unbuilt = listing("other-index");
        unbuilt.packages.clear();
        assert!(!missing(&list[1..2], &[], &[unbuilt])[0].installable);
    }

    #[test]
    fn synced_list_reads_and_writes_the_gist_shape() {
        let text = r#"[{"id":"wai-notes","version":"1.2.0","source":"index"},{"id":"local","version":"0.1.0"}]"#;
        let list: Vec<Synced> = serde_json::from_str(text).unwrap();
        assert_eq!(
            list,
            [
                synced_v("wai-notes", "1.2.0", Some("index")),
                synced_v("local", "0.1.0", None)
            ]
        );
        assert_eq!(serde_json::to_string(&list).unwrap(), text);
    }

    fn synced_v(id: &str, version: &str, source: Option<&str>) -> Synced {
        Synced {
            version: version.into(),
            ..synced(id, source)
        }
    }
}
