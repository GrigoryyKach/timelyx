//! Interface icons from Lucide (https://lucide.dev, ISC license, see `assets/fonts/LUCIDE-LICENSE.txt`).
//!
//! The glyphs come from the official `lucide-static` 1.88.0 icon font, cut down to the icons used here
//! (`assets/fonts/Lucide-subset.ttf`). Nothing is loaded from the network. They are not drawn by hand: the
//! font outlines are the original SVG strokes (2 px on the 24 px grid), so every icon has the same line weight.

use eframe::egui::{self, Align2, Color32, FontData, FontFamily, FontId, Painter, Pos2};


/// The icons of the interface. The names follow Lucide's.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Icon {
    /// `clock`
    Today,
    /// `calendar`
    Calendar,
    /// `chart-column`
    Trends,
    /// `layout-grid`
    Apps,
    /// `tag`
    Tag,
    /// `hourglass`
    Limit,
    /// `settings`
    Gear,
    /// `chevron-left`
    Left,
    /// `chevron-right`
    Right,
    /// `x`
    Close,
    /// `trash-2`
    Trash,
    /// `pencil`
    Edit,
    /// `check`
    Check,
}

impl Icon {
    /// The code point in the Lucide font.
    pub fn glyph(self) -> char {
        let cp = match self {
            Icon::Today => 0xE087,
            Icon::Calendar => 0xE063,
            Icon::Trends => 0xE2A3,
            Icon::Apps => 0xE0FF,
            Icon::Tag => 0xE17F,
            Icon::Limit => 0xE296,
            Icon::Gear => 0xE154,
            Icon::Left => 0xE06E,
            Icon::Right => 0xE06F,
            Icon::Close => 0xE1B2,
            Icon::Trash => 0xE18E,
            Icon::Edit => 0xE1F9,
            Icon::Check => 0xE06C,
        };
        char::from_u32(cp).unwrap_or('?')
    }
}

fn family() -> FontFamily {
    FontFamily::Name("lucide".into())
}

/// Registers the icon font. Call once after the theme installed its fonts.
pub fn install(ctx: &egui::Context) {
    ctx.add_font(egui::epaint::text::FontInsert::new(
        "lucide",
        FontData::from_static(include_bytes!("../assets/fonts/Lucide-subset.ttf")),
        vec![egui::epaint::text::InsertFontFamily { family: family(), priority: egui::epaint::text::FontPriority::Highest }],
    ));
}

/// Paints an icon centred at `c`; `size` is the edge of its box in points (16 for buttons and lists, up to 20).
pub fn paint(p: &Painter, ic: Icon, c: Pos2, size: f32, col: Color32) {
    p.text(c, Align2::CENTER_CENTER, ic.glyph().to_string(), FontId::new(size, family()), col);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn glyphs_are_distinct_private_use_code_points() {
        let all = [
            Icon::Today,
            Icon::Calendar,
            Icon::Trends,
            Icon::Apps,
            Icon::Tag,
            Icon::Limit,
            Icon::Gear,
            Icon::Left,
            Icon::Right,
            Icon::Close,
            Icon::Trash,
            Icon::Edit,
            Icon::Check,
        ];
        let mut seen = std::collections::HashSet::new();
        for ic in all {
            assert!(('\u{E000}'..='\u{F8FF}').contains(&ic.glyph()), "{ic:?}");
            assert!(seen.insert(ic.glyph()), "{ic:?}");
        }
    }

    fn be16(b: &[u8], o: usize) -> i32 {
        i16::from_be_bytes([b[o], b[o + 1]]) as i32
    }
    fn be32(b: &[u8], o: usize) -> usize {
        u32::from_be_bytes([b[o], b[o + 1], b[o + 2], b[o + 3]]) as usize
    }

    /// A renderer places a glyph at its left side bearing, so `lsb` must equal the outline's `xMin`
    /// (`tools/subset_lucide.py` sets it), and the advance stays 1000 so the icon is centred.
    #[test]
    fn font_side_bearings_match_the_outlines() {
        let f: &[u8] = include_bytes!("../assets/fonts/Lucide-subset.ttf");
        let n = u16::from_be_bytes([f[4], f[5]]) as usize;
        let table = |tag: &[u8; 4]| -> usize {
            (0..n).map(|i| 12 + i * 16).find(|&o| &f[o..o + 4] == tag).map(|o| be32(f, o + 8)).unwrap()
        };
        let (head, hhea, hmtx, loca, glyf) = (table(b"head"), table(b"hhea"), table(b"hmtx"), table(b"loca"), table(b"glyf"));
        let long_loca = be16(f, head + 50) != 0;
        let metrics = be16(f, hhea + 34) as usize & 0xFFFF;
        let glyphs = be32(f, table(b"maxp") + 4) >> 16;
        let mut checked = 0;
        for g in 0..glyphs {
            let off = |i: usize| if long_loca { be32(f, loca + i * 4) } else { (be16(f, loca + i * 2) as usize & 0xFFFF) * 2 };
            if off(g) == off(g + 1) {
                continue; // empty glyph (.notdef)
            }
            let x_min = be16(f, glyf + off(g) + 2);
            // Glyphs past `metrics` share the last advance and keep only their lsb, in a plain array after the metrics.
            let (adv, lsb) = if g < metrics {
                (be16(f, hmtx + g * 4) & 0xFFFF, be16(f, hmtx + g * 4 + 2))
            } else {
                (be16(f, hmtx + (metrics - 1) * 4) & 0xFFFF, be16(f, hmtx + metrics * 4 + (g - metrics) * 2))
            };
            assert_eq!(lsb, x_min, "glyph {g}");
            assert_eq!(adv, 1000, "glyph {g}");
            checked += 1;
        }
        assert_eq!(checked, 13);
    }
}
