use std::path::Path;

use serde::Deserialize;

use crate::read_config;

/// The project's `[worktree]` table in `<root>/.wai/settings.toml`.
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct WorktreeConfig {
    pub copy: Vec<String>,
    pub setup: Option<String>,
    pub on_archive: Option<String>,
    pub remove_on_archive: bool,
    pub remove_merged_after_days: Option<u32>,
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct File {
    worktree: WorktreeConfig,
}

/// A missing file or table is the default; a file that does not parse is its error.
pub fn read(root: &Path) -> Result<WorktreeConfig, String> {
    let path = root.join(".wai/settings.toml");
    let text = match read_config(&path) {
        Ok(Some(t)) => t,
        Ok(None) => return Ok(WorktreeConfig::default()),
        Err(e) => return Err(format!("{}: {e}", path.display())),
    };
    toml::from_str::<File>(&text)
        .map(|f| f.worktree)
        .map_err(|e| format!("{}: {e}", path.display()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn project(text: Option<&str>) -> tempfile::TempDir {
        let d = tempfile::tempdir().unwrap();
        if let Some(text) = text {
            std::fs::create_dir_all(d.path().join(".wai")).unwrap();
            std::fs::write(d.path().join(".wai/settings.toml"), text).unwrap();
        }
        d
    }

    #[test]
    fn wt_reads_the_worktree_table() {
        let d = project(Some(
            "[worktree]\ncopy = [\".env\", \".env.local\"]\nsetup = \"pnpm install\"\non_archive = \"rm -rf dist\"\nremove_on_archive = true\nremove_merged_after_days = 7\n",
        ));
        assert_eq!(
            read(d.path()).unwrap(),
            WorktreeConfig {
                copy: vec![".env".into(), ".env.local".into()],
                setup: Some("pnpm install".into()),
                on_archive: Some("rm -rf dist".into()),
                remove_on_archive: true,
                remove_merged_after_days: Some(7),
            }
        );
    }

    #[test]
    fn wt_missing_file_or_table_is_the_default() {
        assert_eq!(
            read(project(None).path()).unwrap(),
            WorktreeConfig::default()
        );
        let d = project(Some("default_agent = \"codex\"\n"));
        assert_eq!(read(d.path()).unwrap(), WorktreeConfig::default());
    }

    #[test]
    fn wt_bad_toml_is_an_error() {
        let d = project(Some("[worktree\ncopy = ["));
        assert!(read(d.path()).is_err());
    }
}
