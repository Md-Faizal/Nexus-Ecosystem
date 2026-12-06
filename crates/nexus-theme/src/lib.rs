//! Shared "Nexus Obsidian" design tokens.
//! Canonical reference: `apps/mobile/DESIGN_LANGUAGE.md` and `packages/design-tokens/tokens.json`.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Rgb(pub u8, pub u8, pub u8);

pub const BG_VOID: Rgb = Rgb(0, 0, 0);
pub const BG_RAIL: Rgb = Rgb(7, 7, 10);
pub const BG_CARD: Rgb = Rgb(18, 19, 22);
pub const BG_TILE: Rgb = Rgb(26, 28, 32);
pub const BG_ROW: Rgb = Rgb(20, 21, 25);
pub const BG_ELEVATED: Rgb = Rgb(26, 28, 32);
pub const BG_SHEET: Rgb = Rgb(12, 13, 16);

pub const BORDER_SUBTLE: Rgb = Rgb(30, 32, 38);
pub const BORDER_STRONG: Rgb = Rgb(54, 57, 66);

pub const TEXT_1: Rgb = Rgb(248, 250, 252);
pub const TEXT_2: Rgb = Rgb(161, 161, 175);
pub const TEXT_3: Rgb = Rgb(92, 92, 106);

pub const BRAND_LIME: Rgb = Rgb(85, 255, 0);
pub const ACCENT_EMERALD: Rgb = Rgb(34, 197, 94);
pub const ACCENT_CYAN: Rgb = Rgb(56, 189, 248);
pub const ACCENT_VIOLET: Rgb = Rgb(167, 139, 250);
pub const ACCENT_AMBER: Rgb = Rgb(245, 158, 11);
pub const ACCENT_CRIMSON: Rgb = Rgb(239, 68, 68);

pub const BREAKPOINT_COMPACT_MAX: f32 = 680.0;
pub const BREAKPOINT_MEDIUM_MAX: f32 = 1040.0;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn android_brand_lime_and_oled_void_match() {
        assert_eq!(BG_VOID, Rgb(0, 0, 0));
        assert_eq!(BG_CARD, Rgb(18, 19, 22));
        assert_eq!(BRAND_LIME, Rgb(85, 255, 0));
    }
}
