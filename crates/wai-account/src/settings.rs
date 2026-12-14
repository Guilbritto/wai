//! `settings.toml` as the gist holds it: without `terminal.shell`, which belongs to one computer
//! (a macOS shell path breaks Windows). The user's layout and comments are kept.

use std::path::Path;

use anyhow::anyhow;
use toml_edit::{DocumentMut, Item, Table};

pub const UNREADABLE: &str = "The synced settings could not be read.";

/// The local file to upload, without `terminal.shell`. A local file that does not parse is not
/// uploaded: its shell could not be taken out.
pub fn settings_for_upload(text: &str) -> anyhow::Result<String> {
    let mut doc: DocumentMut = text.parse()?;
    if let Some(terminal) = doc.get_mut("terminal").and_then(Item::as_table_like_mut) {
        terminal.remove("shell");
    }
    Ok(doc.to_string())
}

/// The downloaded file with this computer's `terminal.shell` (or none) in place of any in it.
/// A download that does not parse is refused with [`UNREADABLE`].
pub fn merge_downloaded(local: &str, remote: &str) -> anyhow::Result<String> {
    let mut doc: DocumentMut = remote.parse().map_err(|_| anyhow!(UNREADABLE))?;
    if let Some(terminal) = doc.get_mut("terminal").and_then(Item::as_table_like_mut) {
        terminal.remove("shell");
    }
    let shell = local
        .parse::<DocumentMut>()
        .ok()
        .and_then(|local| local.get("terminal")?.get("shell").cloned());
    if let Some(shell) = shell {
        let terminal = doc
            .entry("terminal")
            .or_insert_with(|| Item::Table(Table::new()));
        if let Some(terminal) = terminal.as_table_like_mut() {
            terminal.insert("shell", shell);
        }
    }
    Ok(doc.to_string())
}

/// Writes the download over `path` (temp file + rename), keeping its shell. On any error the
/// file is left as it was.
pub fn write_downloaded(path: &Path, remote: &str) -> anyhow::Result<()> {
    let local = match std::fs::read_to_string(path) {
        Ok(text) => text,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => String::new(),
        Err(e) => return Err(e.into()),
    };
    let merged = merge_downloaded(&local, remote)?;
    let tmp = path.with_extension("toml.sync-tmp");
    std::fs::write(&tmp, merged)?;
    std::fs::rename(&tmp, path)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn terminal_shell_neither_uploaded_nor_replaced() {
        let local = "# mine\n[appearance]\ntheme = \"dark\"\n\n[terminal]\nshell = \"/bin/zsh\"\nfont_size = 13\n";
        let uploaded = settings_for_upload(local).unwrap();
        assert_eq!(
            uploaded,
            "# mine\n[appearance]\ntheme = \"dark\"\n\n[terminal]\nfont_size = 13\n"
        );
        assert!(!uploaded.contains("shell"));

        // The other computer's file (even one carrying a shell) never replaces ours.
        let remote = "[appearance]\ntheme = \"light\" # from A\n\n[terminal]\nshell = \"C:\\\\Windows\\\\cmd.exe\"\nfont_size = 15\n";
        let merged = merge_downloaded(local, remote).unwrap();
        assert_eq!(
            merged,
            "[appearance]\ntheme = \"light\" # from A\n\n[terminal]\nfont_size = 15\nshell = \"/bin/zsh\"\n"
        );

        // A download without a [terminal] table still keeps the local shell.
        let merged = merge_downloaded(local, "[appearance]\ntheme = \"light\"\n").unwrap();
        let parsed: toml::Table = toml::from_str(&merged).unwrap();
        assert_eq!(parsed["appearance"]["theme"].as_str(), Some("light"));
        assert_eq!(parsed["terminal"]["shell"].as_str(), Some("/bin/zsh"));

        // No local shell: none comes in from the download.
        let merged = merge_downloaded("[appearance]\ntheme = \"dark\"\n", remote).unwrap();
        assert!(!merged.contains("shell"), "{merged}");
        assert!(merged.contains("theme = \"light\""));

        // Through the file: the written settings keep this computer's shell.
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("settings.toml");
        std::fs::write(&path, local).unwrap();
        write_downloaded(&path, remote).unwrap();
        let written: toml::Table =
            toml::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
        assert_eq!(written["terminal"]["shell"].as_str(), Some("/bin/zsh"));
        assert_eq!(written["terminal"]["font_size"].as_integer(), Some(15));
        assert_eq!(written["appearance"]["theme"].as_str(), Some("light"));
    }

    #[test]
    fn unparsable_download_keeps_local_with_message() {
        let local = "[appearance]\ntheme = \"dark\"\n[terminal]\nshell = \"/bin/zsh\"\n";
        let broken = "[appearance\ntheme = ";

        let refused = merge_downloaded(local, broken).unwrap_err();
        assert_eq!(
            refused.to_string(),
            "The synced settings could not be read."
        );

        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("settings.toml");
        std::fs::write(&path, local).unwrap();
        let refused = write_downloaded(&path, broken).unwrap_err();
        assert_eq!(
            refused.to_string(),
            "The synced settings could not be read."
        );
        assert_eq!(std::fs::read_to_string(&path).unwrap(), local);
        // Nothing left behind in the config folder.
        let names: Vec<_> = std::fs::read_dir(dir.path())
            .unwrap()
            .map(|e| e.unwrap().file_name())
            .collect();
        assert_eq!(names, ["settings.toml"]);
    }
}
