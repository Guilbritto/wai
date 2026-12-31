//! wai's own colors (the `"wai"` object of a theme): the Aurora palette the views paint with.
//! A key a theme leaves out is derived from the theme's base colors.

use gpui_kit::component::{ThemeColor, try_parse_color};
use gpui_kit::{App, Global, Hsla, hsla};
use serde_json::{Map, Value};

/// The keys of a theme's `"wai"` object.
pub(crate) const KEYS: &[&str] = &[
    "noite",
    "noite_2",
    "boreal",
    "ceu",
    "brasa",
    "ambar",
    "ambar_text",
    "ambar_fill",
    "erro",
    "tinta",
    "tinta_2",
    "nevoa",
    "nevoa_2",
    "ok",
    "vidro",
    "vidro_forte",
    "borda",
    "borda_forte",
    "glass",
    "shadow",
    "control.recessed",
    "control.glass",
    "control.glass_hover",
    "control.chosen",
    "control.dim",
    "on_boreal",
    "brasa_text",
    "tile.grey",
    "tile.purple",
    "tile.teal",
    "tile.pink",
    "tile.indigo",
    "plate.1",
    "plate.2",
    "plate.3",
    "plate.4",
    "plate.5",
    "plate.6",
    "plate.ink",
];

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Palette {
    pub noite: Hsla,
    pub noite_2: Hsla,
    pub boreal: Hsla,
    pub ceu: Hsla,
    pub brasa: Hsla,
    pub ambar: Hsla,
    /// A warning's words.
    pub ambar_text: Hsla,
    /// What a warning's words sit on: a banner, a badge, a table row.
    pub ambar_fill: Hsla,
    pub erro: Hsla,
    pub tinta: Hsla,
    pub tinta_2: Hsla,
    pub nevoa: Hsla,
    pub nevoa_2: Hsla,
    pub ok: Hsla,
    pub vidro: Hsla,
    pub vidro_forte: Hsla,
    pub borda: Hsla,
    pub borda_forte: Hsla,
    /// The window's frame, under the content's sheet.
    pub glass: Hsla,
    /// The ink of a panel's drop shadow.
    pub shadow: Hsla,
    pub control_recessed: Hsla,
    pub control_glass: Hsla,
    pub control_glass_hover: Hsla,
    /// The chosen side of a segmented control.
    pub control_chosen: Hsla,
    pub control_dim: Hsla,
    pub on_boreal: Hsla,
    pub brasa_text: Hsla,
    /// The colours of an extension's monogram.
    pub tile_grey: Hsla,
    pub tile_purple: Hsla,
    pub tile_teal: Hsla,
    pub tile_pink: Hsla,
    pub tile_indigo: Hsla,
    /// The pastel plates pixel art and map tiles are drawn in, and the ink on them.
    pub plate: [Hsla; 6],
    pub plate_ink: Hsla,
}

impl Global for Palette {}

impl Palette {
    pub fn global(cx: &App) -> &Self {
        cx.global::<Self>()
    }

    /// Each key from `wai`, else derived from `colors`; a value that does not parse is reported
    /// and derived too.
    pub fn from(wai: &Map<String, Value>, colors: &ThemeColor) -> (Self, Vec<String>) {
        let mut notices = Vec::new();
        let mut get = |key: &str, derived: Hsla| -> Hsla {
            match wai.get(key) {
                None => derived,
                Some(value) => parse(value)
                    .inspect_err(|reason| {
                        notices.push(format!("Ignored wai color \"{key}\": {reason}."))
                    })
                    .unwrap_or(derived),
            }
        };
        let c = colors;
        let (noite, glass) = (get("noite", c.background), get("glass", c.sidebar));
        let noite_2 = get("noite_2", c.popover);
        // What a theme's own colours are not made for: text on the sheet, the frame and a selected
        // row alike.
        let frame = noite.blend(glass);
        let grounds = [noite, frame, frame.blend(c.sidebar_accent)];
        let text = |color: Hsla| readable(noite.blend(color), c.foreground, &grounds);
        let ink = |alpha: f32| c.foreground.opacity(alpha);
        let on_all = |own: Hsla, alpha: f32| seen(own, ink(alpha), &[noite, noite_2, frame]);
        let ambar = get("ambar", c.warning);
        let shadow = hsla(0., 0., 0., if c.background.l > 0.5 { 0.12 } else { 0.45 });
        let palette = Palette {
            noite,
            noite_2,
            boreal: get("boreal", c.primary),
            ceu: get("ceu", text(c.info)),
            brasa: get("brasa", c.warning),
            ambar,
            ambar_text: get("ambar_text", text(c.warning)),
            ambar_fill: get("ambar_fill", ambar.opacity(0.16)),
            erro: get("erro", text(c.danger)),
            tinta: get("tinta", c.foreground),
            tinta_2: get("tinta_2", c.foreground.opacity(0.8)),
            nevoa: get("nevoa", text(c.muted_foreground)),
            nevoa_2: get("nevoa_2", text(c.muted_foreground.opacity(0.7))),
            ok: get("ok", text(c.success)),
            vidro: on_all(get("vidro", ink(0.055)), 0.055),
            vidro_forte: on_all(get("vidro_forte", ink(0.09)), 0.09),
            borda: on_all(get("borda", c.border), 0.1),
            borda_forte: on_all(get("borda_forte", c.border), 0.16),
            glass,
            shadow: get("shadow", shadow),
            control_recessed: get("control.recessed", ink(0.04)),
            control_glass: get("control.glass", ink(0.045)),
            control_glass_hover: get("control.glass_hover", ink(0.09)),
            control_chosen: get("control.chosen", ink(0.12)),
            control_dim: get("control.dim", text(c.muted_foreground)),
            on_boreal: get("on_boreal", c.primary_foreground),
            brasa_text: get("brasa_text", text(c.warning)),
            tile_grey: get("tile.grey", c.muted_foreground),
            // Never the tone colours: a tile means nothing.
            tile_purple: get("tile.purple", c.magenta.blend(c.blue.opacity(0.5))),
            tile_teal: get("tile.teal", c.cyan),
            tile_pink: get("tile.pink", c.magenta),
            tile_indigo: get("tile.indigo", c.blue),
            plate: [
                ("plate.1", c.info),
                ("plate.2", c.primary),
                ("plate.3", c.success),
                ("plate.4", c.danger),
                ("plate.5", c.info),
                ("plate.6", c.warning),
            ]
            .map(|(key, derived)| get(key, derived)),
            plate_ink: get("plate.ink", c.foreground),
        };
        (palette, notices)
    }

    /// What a fill or a hairline is drawn on: the sheet, a card and the frame.
    pub(crate) fn surfaces(&self) -> [Hsla; 3] {
        [self.noite, self.noite_2, self.noite.blend(self.glass)]
    }
}

/// The WCAG contrast of two opaque colours.
pub(crate) fn contrast(a: Hsla, b: Hsla) -> f32 {
    let luminance = |c: Hsla| {
        let c = c.to_rgb();
        let [r, g, b] = [c.r, c.g, c.b].map(|v| match v <= 0.03928 {
            true => v / 12.92,
            false => ((v + 0.055) / 1.055).powf(2.4),
        });
        0.2126 * r + 0.7152 * g + 0.0722 * b
    };
    let (a, b) = (luminance(a), luminance(b));
    (a.max(b) + 0.05) / (a.min(b) + 0.05)
}

/// The least contrast of text with what is under it (WCAG AA).
pub(crate) const READABLE: f32 = 4.5;

/// `color`, moved towards `ink` until it reads on every one of `grounds`.
pub(crate) fn readable(color: Hsla, ink: Hsla, grounds: &[Hsla]) -> Hsla {
    (0..20)
        .map(|step| color.blend(ink.alpha(step as f32 / 20.)))
        .find(|c| grounds.iter().all(|g| contrast(*c, *g) >= READABLE))
        .unwrap_or(ink)
}

/// The least contrast of a fill or a hairline with what it is drawn on: under it the two look alike.
const SEEN: f32 = 1.05;

/// `own`, or `ink` when `own` is lost on one of `grounds`: a theme made for other surfaces may give
/// a card the grey of the chips and the lines on it.
pub(crate) fn seen(own: Hsla, ink: Hsla, grounds: &[Hsla]) -> Hsla {
    match (grounds.iter()).all(|g| contrast(g.blend(own), *g) >= SEEN) {
        true => own,
        false => ink,
    }
}

/// A gpui-kit color string (`#rrggbb`, `#rrggbbaa`, `white/5.5`) or `#rrggbb/<opacity percent>`.
pub(crate) fn parse(value: &Value) -> Result<Hsla, String> {
    let text = value.as_str().ok_or("not a string")?;
    match text.split_once('/').filter(|_| text.starts_with('#')) {
        Some((color, percent)) => {
            let percent: f32 = percent.parse().map_err(|_| "bad opacity".to_string())?;
            if !(0. ..=100.).contains(&percent) {
                return Err("opacity is not between 0 and 100".into());
            }
            let color = try_parse_color(color).map_err(|e| e.to_string())?;
            Ok(color.opacity(percent / 100.))
        }
        None => try_parse_color(text).map_err(|e| e.to_string()),
    }
}

#[cfg(test)]
mod tests {
    use gpui_kit::rgb;
    use serde_json::json;

    use super::*;
    use crate::appearance::catalog;

    const BUNDLED: &str = include_str!("../../assets/theme/aurora.json");

    /// The default themes' roles, dark then light, from `docs/design-system.md`.
    const PINNED: [(&str, u32, u32); 11] = [
        ("glass", 0x1a1d22, 0xe6eaef),
        ("noite", 0x22262c, 0xf8fafc),
        ("noite_2", 0x2c3138, 0xffffff),
        ("boreal", 0xcfdff2, 0x2a4763),
        ("ceu", 0xa8cbf5, 0x1f5c9c),
        ("brasa", 0xa8cbf5, 0x1f5c9c),
        ("erro", 0xf69e9b, 0xa12b28),
        ("ok", 0x7fcfa6, 0x17613f),
        ("tinta", 0xeef1f5, 0x18202a),
        ("nevoa", 0xb6c0ca, 0x4a5663),
        ("on_boreal", 0x15202e, 0xffffff),
    ];

    fn control_fields(p: &Palette) -> [(&'static str, Hsla); 5] {
        [
            ("control.recessed", p.control_recessed),
            ("control.glass", p.control_glass),
            ("control.glass_hover", p.control_glass_hover),
            ("control.chosen", p.control_chosen),
            ("control.dim", p.control_dim),
        ]
    }

    fn fields(p: &Palette) -> Vec<(&'static str, Hsla)> {
        vec![
            ("noite", p.noite),
            ("noite_2", p.noite_2),
            ("boreal", p.boreal),
            ("ceu", p.ceu),
            ("brasa", p.brasa),
            ("ambar", p.ambar),
            ("ambar_text", p.ambar_text),
            ("ambar_fill", p.ambar_fill),
            ("erro", p.erro),
            ("tinta", p.tinta),
            ("tinta_2", p.tinta_2),
            ("nevoa", p.nevoa),
            ("nevoa_2", p.nevoa_2),
            ("ok", p.ok),
            ("vidro", p.vidro),
            ("vidro_forte", p.vidro_forte),
            ("borda", p.borda),
            ("borda_forte", p.borda_forte),
            ("on_boreal", p.on_boreal),
            ("brasa_text", p.brasa_text),
        ]
    }

    fn bundled(name: &str, mode: gpui_kit::component::ThemeMode) -> Map<String, Value> {
        let (catalog, notices) = catalog::load(BUNDLED, None, &[]);
        assert!(notices.is_empty(), "{notices:?}");
        catalog.find(name, mode).unwrap().wai.clone()
    }

    /// The two default themes' palettes, dark first.
    fn titanium() -> [Palette; 2] {
        use gpui_kit::component::ThemeMode::{Dark, Light};
        [("wai Titanium", Dark), ("wai Titanium Light", Light)].map(|(name, mode)| {
            let (palette, notices) = Palette::from(&bundled(name, mode), &ThemeColor::default());
            assert!(notices.is_empty(), "{notices:?}");
            palette
        })
    }

    /// No bundled theme writes a `wai` key the app does not read, nor a colour it cannot.
    #[test]
    fn bundled_wai_keys_are_known() {
        use gpui_kit::component::ThemeMode::{Dark, Light};
        for (name, mode) in [
            ("wai Titanium", Dark),
            ("wai Titanium Light", Light),
            ("wai Aurora", Dark),
            ("wai Aurora Light", Light),
        ] {
            let wai = bundled(name, mode);
            let unknown: Vec<_> = wai.keys().filter(|k| !KEYS.contains(&k.as_str())).collect();
            assert!(unknown.is_empty(), "{name}: {unknown:?}");
            let missing: Vec<_> = KEYS.iter().filter(|k| !wai.contains_key(**k)).collect();
            assert!(missing.is_empty(), "{name}: {missing:?}");
            let (_, notices) = Palette::from(&wai, &ThemeColor::default());
            assert!(notices.is_empty(), "{name}: {notices:?}");
        }
    }

    /// The colours a default theme writes down, wherever they are, each with its path.
    fn written(theme: &str) -> Vec<(String, Hsla)> {
        fn walk(value: &Value, path: &str, out: &mut Vec<(String, Hsla)>) {
            match value {
                Value::Object(map) => {
                    for (key, value) in map {
                        walk(value, &format!("{path}/{key}"), out);
                    }
                }
                Value::String(text) if text.starts_with('#') => {
                    out.push((path.into(), parse(value).unwrap()));
                }
                _ => {}
            }
        }
        let all: Value = serde_json::from_str(BUNDLED).unwrap();
        let themes = all["themes"].as_array().unwrap();
        let one = themes.iter().find(|t| t["name"] == theme).unwrap();
        let mut out = Vec::new();
        walk(one, "", &mut out);
        out
    }

    #[test]
    fn titanium_keys_follow_the_design_doc() {
        let [dark, light] = titanium().map(|p| {
            let mut all = fields(&p);
            all.extend([("glass", p.glass), ("on_boreal", p.on_boreal)]);
            all
        });
        for (key, d, l) in PINNED {
            for (all, want) in [(&dark, d), (&light, l)] {
                let (_, have) = all.iter().find(|(k, _)| *k == key).unwrap();
                assert_eq!(*have, Hsla::from(rgb(want)), "{key}");
            }
        }
    }

    #[test]
    fn titanium_text_is_readable() {
        for (p, name) in titanium()
            .into_iter()
            .zip(["wai Titanium", "wai Titanium Light"])
        {
            let base = written(name);
            let color = |key: &str| base.iter().find(|(k, _)| k == key).unwrap().1;
            let selected = color("/colors/sidebar.accent.background");
            let inks = [
                p.tinta,
                p.tinta_2,
                p.nevoa,
                p.nevoa_2,
                p.ceu,
                p.brasa_text,
                p.ambar_text,
                p.erro,
                p.ok,
            ];
            for ground in [p.glass, p.noite, p.noite_2] {
                for under in [ground, ground.blend(p.vidro), ground.blend(selected)] {
                    for ink in inks {
                        let ratio = contrast(ink, under);
                        assert!(ratio >= 4.5, "{ink:?} on {under:?}: {ratio}");
                    }
                }
            }
            // The chosen side of a segmented control, on its track.
            for ground in [p.glass, p.noite] {
                let under = ground.blend(p.vidro).blend(p.control_chosen);
                let ratio = contrast(p.tinta, under);
                assert!(ratio >= 4.5, "the chosen side on {under:?}: {ratio}");
            }
            let pressed =
                ["hover", "active"].map(|k| color(&format!("/colors/primary.{k}.background")));
            for fill in [p.boreal, p.brasa, p.ok, p.erro].into_iter().chain(pressed) {
                let ratio = contrast(p.on_boreal, fill);
                assert!(ratio >= 4.5, "text on {fill:?}: {ratio}");
            }
        }
    }

    /// No orange, and no warm black or white, in the views' colours, the controls', the code's
    /// or the terminal's: a colour in the orange band is close to a grey.
    #[test]
    fn titanium_has_no_orange() {
        for name in ["wai Titanium", "wai Titanium Light"] {
            let all = written(name);
            assert!(all.len() > 100, "{name}: {}", all.len());
            for (path, c) in all.iter().filter(|(_, c)| c.a > 0.) {
                // A warm black or white has hardly any saturation: #1c1a18 has 0.08.
                let orange = (10. / 360. ..52. / 360.).contains(&c.h) && c.s > 0.02;
                assert!(!orange, "{name}{path}: {c:?}");
            }
        }
    }

    #[test]
    fn missing_wai_keys_derive_from_base_colors() {
        let colors = ThemeColor::dark();
        let (p, notices) = Palette::from(&Map::new(), &colors);
        assert!(notices.is_empty());
        let expected = [
            ("noite", colors.background),
            ("noite_2", colors.popover),
            ("boreal", colors.primary),
            ("brasa", colors.warning),
            ("ambar", colors.warning),
            ("ambar_fill", colors.warning.opacity(0.16)),
            ("tinta", colors.foreground),
            ("tinta_2", colors.foreground.opacity(0.8)),
            ("vidro", colors.foreground.opacity(0.055)),
            ("vidro_forte", colors.foreground.opacity(0.09)),
            ("borda", colors.border),
            ("borda_forte", colors.border),
            ("control.recessed", colors.foreground.opacity(0.04)),
            ("control.glass", colors.foreground.opacity(0.045)),
            ("control.glass_hover", colors.foreground.opacity(0.09)),
            ("control.chosen", colors.foreground.opacity(0.12)),
            ("on_boreal", colors.primary_foreground),
        ];
        let got: Vec<_> = fields(&p).into_iter().chain(control_fields(&p)).collect();
        for (key, want) in expected {
            let (_, have) = got.iter().find(|(k, _)| *k == key).unwrap();
            assert_eq!(*have, want, "{key}");
        }
    }

    /// The text roles of a theme with no `wai` keys (an imported one) read on the sheet, the frame
    /// and a selected row, whatever its colours; one that already does is left alone.
    #[test]
    fn derived_text_is_readable() {
        // A light theme with mid-tone signals, as Zed's One Light has.
        let mut pale = *ThemeColor::light();
        let light = [
            (&mut pale.background, 0xfafafa),
            (&mut pale.sidebar, 0xebebec),
            (&mut pale.sidebar_accent, 0xcacaca),
            (&mut pale.foreground, 0x242529),
            (&mut pale.muted_foreground, 0x58585a),
            (&mut pale.info, 0x5c78e2),
            (&mut pale.success, 0x669f59),
            (&mut pale.warning, 0xdec184),
            (&mut pale.danger, 0xd36151),
        ];
        for (slot, value) in light {
            *slot = rgb(value).into();
        }
        for colors in [pale, *ThemeColor::light(), *ThemeColor::dark()] {
            let (p, _) = Palette::from(&Map::new(), &colors);
            let frame = p.noite.blend(p.glass);
            for ground in [p.noite, frame, frame.blend(colors.sidebar_accent)] {
                for (name, ink) in [
                    ("ceu", p.ceu),
                    ("ambar_text", p.ambar_text),
                    ("brasa_text", p.brasa_text),
                    ("erro", p.erro),
                    ("ok", p.ok),
                    ("nevoa", p.nevoa),
                    ("nevoa_2", p.nevoa_2),
                    ("control.dim", p.control_dim),
                ] {
                    let ratio = contrast(ink, ground);
                    assert!(ratio >= READABLE, "{name} {ink:?} on {ground:?}: {ratio}");
                }
            }
        }
        let mut strong = pale;
        strong.success = rgb(0x17613f).into();
        let (p, _) = Palette::from(&Map::new(), &strong);
        assert_eq!(p.ok, strong.success, "it reads already");
        assert_ne!(p.tile_pink, p.erro, "a tile is no failure");
    }

    #[test]
    fn bad_value_notifies_and_derives() {
        let colors = ThemeColor::dark();
        let wai = json!({"boreal": "nonsense", "ok": "#00ff00/150", "ceu": 5});
        let (p, notices) = Palette::from(wai.as_object().unwrap(), &colors);
        let (derived, _) = Palette::from(&Map::new(), &colors);
        assert_eq!(p.boreal, colors.primary);
        assert_eq!(p.ok, derived.ok);
        assert_eq!(p.ceu, derived.ceu);
        assert_eq!(notices.len(), 3, "{notices:?}");
        assert!(notices[0].starts_with("Ignored wai color \"boreal\": "));
    }
}
