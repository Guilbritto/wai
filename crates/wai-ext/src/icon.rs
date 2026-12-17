//! Checks on an extension's icon and README, shared by the Extensions page and the index CI.

use std::path::Path;

use crate::Manifest;

/// The largest icon PNG wai draws or the index accepts.
pub const MAX_ICON_BYTES: usize = 256 * 1024;

const SIGNATURE: &[u8] = b"\x89PNG\r\n\x1a\n";

/// The pixel size of a PNG no larger than `MAX_ICON_BYTES`, read from its `IHDR`.
pub fn png_size(bytes: &[u8]) -> Option<(u32, u32)> {
    if bytes.len() > MAX_ICON_BYTES || bytes.len() < 24 {
        return None;
    }
    if !bytes.starts_with(SIGNATURE) || &bytes[12..16] != b"IHDR" {
        return None;
    }
    let be = |i: usize| u32::from_be_bytes(bytes[i..i + 4].try_into().unwrap());
    Some((be(16), be(20)))
}

/// Whether a README shows an image: an `<img` tag or a Markdown `![alt](src)` on one line.
pub fn readme_has_image(text: &str) -> bool {
    text.contains("<img")
        || text
            .lines()
            .any(|l| l.find("![").is_some_and(|i| l[i..].contains("](")))
}

/// What keeps an extension from meeting the icon and README standard, if anything.
pub fn docs_problem(dir: &Path, m: &Manifest) -> Option<String> {
    let Some(icon) = &m.icon else {
        return Some("its manifest has no icon".into());
    };
    let path = dir.join(icon);
    if !std::fs::symlink_metadata(&path).is_ok_and(|md| md.is_file()) {
        return Some(format!("its icon {icon} is missing"));
    }
    let square = std::fs::read(&path)
        .ok()
        .and_then(|b| png_size(&b))
        .is_some_and(|(w, h)| w == h && w >= 128);
    if !square {
        return Some(format!(
            "its icon {icon} is not a square PNG of 128 px or more, at most 256 KB"
        ));
    }
    match std::fs::read_to_string(dir.join("README.md")) {
        Err(_) => Some("it has no README.md".into()),
        Ok(t) if !readme_has_image(&t) => Some("its README.md has no image".into()),
        Ok(_) => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parse_manifest;

    fn png(w: u32, h: u32) -> Vec<u8> {
        let mut b = b"\x89PNG\r\n\x1a\n\0\0\0\x0dIHDR".to_vec();
        b.extend(w.to_be_bytes());
        b.extend(h.to_be_bytes());
        b.extend([8, 6, 0, 0, 0]);
        b
    }

    #[test]
    fn png_size_reads_ihdr() {
        assert_eq!(png_size(&png(256, 256)), Some((256, 256)));
        assert_eq!(png_size(b"<html>not found</html>"), None);
        assert_eq!(png_size(&png(256, 256)[..20]), None);
        let mut big = png(256, 256);
        big.resize(MAX_ICON_BYTES + 1, 0);
        assert_eq!(png_size(&big), None);
    }

    #[test]
    fn readme_has_image_cases() {
        assert!(readme_has_image("Intro\n![Panel](docs/panel.png)\n"));
        assert!(readme_has_image("<img src=\"icon.png\" width=\"32\">"));
        assert!(readme_has_image("```\n![x](y)\n```")); // ponytail: plain scan, code fences count
        assert!(!readme_has_image("# Title\nNo pictures [link](x)\n"));
        assert!(!readme_has_image("![alt] text\n(next line)"));
    }

    fn manifest(icon: Option<&str>) -> Manifest {
        let icon = icon
            .map(|i| format!("icon = \"{i}\"\n"))
            .unwrap_or_default();
        parse_manifest(
            &format!("id = \"demo\"\nname = \"Demo\"\nversion = \"1.0.0\"\napi = \"1.24\"\n{icon}"),
            Path::new("."),
        )
        .unwrap()
    }

    #[test]
    fn docs_problem_names_what_is_missing() {
        let dir = tempfile::tempdir().unwrap();
        let d = dir.path();
        let m = manifest(Some("icon.png"));
        let ok_readme = "# Demo\n![a](b)\n";
        let problem = |m: &Manifest| docs_problem(d, m);
        std::fs::write(d.join("icon.png"), png(256, 256)).unwrap();
        std::fs::write(d.join("README.md"), ok_readme).unwrap();
        assert_eq!(problem(&m), None);

        assert_eq!(
            problem(&manifest(None)).as_deref(),
            Some("its manifest has no icon")
        );
        let other = manifest(Some("other.png"));
        assert_eq!(
            problem(&other).as_deref(),
            Some("its icon other.png is missing")
        );

        let bad = "its icon icon.png is not a square PNG of 128 px or more, at most 256 KB";
        std::fs::write(d.join("icon.png"), png(64, 64)).unwrap();
        assert_eq!(problem(&m).as_deref(), Some(bad));
        std::fs::write(d.join("icon.png"), png(256, 128)).unwrap();
        assert_eq!(problem(&m).as_deref(), Some(bad));

        #[cfg(unix)]
        {
            std::fs::write(d.join("real.png"), png(256, 256)).unwrap();
            std::fs::remove_file(d.join("icon.png")).unwrap();
            std::os::unix::fs::symlink(d.join("real.png"), d.join("icon.png")).unwrap();
            assert_eq!(problem(&m).as_deref(), Some("its icon icon.png is missing"));
            std::fs::remove_file(d.join("icon.png")).unwrap();
        }
        std::fs::write(d.join("icon.png"), png(256, 256)).unwrap();
        assert_eq!(problem(&m), None);

        std::fs::write(d.join("README.md"), "# Demo\nno pictures\n").unwrap();
        assert_eq!(problem(&m).as_deref(), Some("its README.md has no image"));
        std::fs::remove_file(d.join("README.md")).unwrap();
        assert_eq!(problem(&m).as_deref(), Some("it has no README.md"));
    }
}
