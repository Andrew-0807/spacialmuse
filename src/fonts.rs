use crate::state::GenreFontMode;
use egui::{FontData, FontDefinitions, FontFamily};
use std::fs;
use std::process::Command;
use std::sync::Arc;

pub const FONT_DISPLAY_SANS: &str = "display_sans";
pub const FONT_EDITORIAL_SERIF: &str = "editorial_serif";
pub const FONT_IMPACT_CONDENSED: &str = "impact_condensed";
pub const FONT_TECH_MONO: &str = "tech_mono";
pub const FONT_CLOCK_THIN: &str = "clock_thin";

/// Resolves real system TTF/OTF fonts via fontconfig so each music genre gets its own typeface.
pub fn install_genre_fonts(ctx: &egui::Context) {
    let mut defs = FontDefinitions::default();

    // Upgrade default Proportional UI font to clean modern sans (Google Sans Flex / Adwaita Sans)
    for pat in &["Google Sans Flex:style=Regular", "Adwaita Sans:style=Regular"] {
        if let Some(bytes) = resolve_font_bytes(pat) {
            defs.font_data
                .insert("sys_ui_sans".into(), Arc::new(FontData::from_owned(bytes)));
            if let Some(prop) = defs.families.get_mut(&FontFamily::Proportional) {
                prop.insert(0, "sys_ui_sans".into());
            }
            break;
        }
    }

    load_family(
        &mut defs,
        FONT_CLOCK_THIN,
        &["Google Sans Flex:style=Thin", "Adwaita Sans:style=Thin", "Cantarell:style=Thin"],
    );
    load_family(
        &mut defs,
        FONT_DISPLAY_SANS,
        &["Google Sans Flex:bold", "Adwaita Sans:bold", "DejaVu Sans:bold"],
    );
    load_family(
        &mut defs,
        FONT_EDITORIAL_SERIF,
        &["C059:italic", "DejaVu Serif:italic", "Bitstream Vera Serif"],
    );
    load_family(
        &mut defs,
        FONT_IMPACT_CONDENSED,
        &["DejaVu Sans Condensed:bold", "Cantarell:bold", "DejaVu Sans:bold"],
    );
    load_family(
        &mut defs,
        FONT_TECH_MONO,
        &["JetBrains Mono:medium", "Fira Code:medium", "DejaVu Sans Mono"],
    );

    ctx.set_fonts(defs);
}

fn load_family(defs: &mut FontDefinitions, family_name: &str, patterns: &[&str]) {
    for pat in patterns {
        if let Some(bytes) = resolve_font_bytes(pat) {
            let key = format!("sys_{family_name}");
            defs.font_data
                .insert(key.clone(), Arc::new(FontData::from_owned(bytes)));
            let mut chain = vec![key];
            if let Some(prop) = defs.families.get(&FontFamily::Proportional) {
                chain.extend(prop.iter().cloned());
            }
            defs.families
                .insert(FontFamily::Name(family_name.into()), chain);
            return;
        }
    }
    // Fallback to default proportional if fc-match is unavailable
    let fallback = defs
        .families
        .get(&FontFamily::Proportional)
        .cloned()
        .unwrap_or_default();
    defs.families
        .insert(FontFamily::Name(family_name.into()), fallback);
}

fn resolve_font_bytes(pattern: &str) -> Option<Vec<u8>> {
    let out = Command::new("fc-match")
        .args(["-f", "%{file}", pattern])
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    let path = String::from_utf8(out.stdout).ok()?.trim().to_string();
    if path.is_empty() {
        return None;
    }
    // egui supports TTF/OTF cleanly; skip bitmap/pfb fonts
    let lower = path.to_lowercase();
    if !(lower.ends_with(".ttf") || lower.ends_with(".otf") || lower.ends_with(".ttc")) {
        return None;
    }
    fs::read(&path).ok()
}

pub fn font_family_for_genre(genre: &str, mode: GenreFontMode) -> FontFamily {
    let resolved = match mode {
        GenreFontMode::Auto => classify_genre(genre),
        other => other,
    };
    match resolved {
        GenreFontMode::EditorialSerif => FontFamily::Name(FONT_EDITORIAL_SERIF.into()),
        GenreFontMode::ImpactCondensed => FontFamily::Name(FONT_IMPACT_CONDENSED.into()),
        GenreFontMode::TechMono => FontFamily::Name(FONT_TECH_MONO.into()),
        GenreFontMode::DisplaySans | GenreFontMode::Auto => {
            FontFamily::Name(FONT_DISPLAY_SANS.into())
        }
    }
}

pub fn classify_genre(genre: &str) -> GenreFontMode {
    let g = genre.to_lowercase();
    if g.contains("jazz")
        || g.contains("classical")
        || g.contains("acoustic")
        || g.contains("folk")
        || g.contains("soul")
        || g.contains("r&b")
        || g.contains("rnb")
        || g.contains("indie")
        || g.contains("ballad")
    {
        GenreFontMode::EditorialSerif
    } else if g.contains("hip")
        || g.contains("rap")
        || g.contains("trap")
        || g.contains("rock")
        || g.contains("metal")
        || g.contains("punk")
        || g.contains("drill")
    {
        GenreFontMode::ImpactCondensed
    } else if g.contains("lo-fi")
        || g.contains("lofi")
        || g.contains("ambient")
        || g.contains("synth")
        || g.contains("techno")
        || g.contains("house")
        || g.contains("chill")
        || g.contains("electronic")
    {
        GenreFontMode::TechMono
    } else {
        GenreFontMode::DisplaySans
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn classifies_genres_to_distinct_typefaces() {
        assert_eq!(classify_genre("Neo Soul / Jazz"), GenreFontMode::EditorialSerif);
        assert_eq!(classify_genre("Hardcore Hip-Hop"), GenreFontMode::ImpactCondensed);
        assert_eq!(classify_genre("Lo-Fi Chill Beats"), GenreFontMode::TechMono);
        assert_eq!(classify_genre("Dance Pop"), GenreFontMode::DisplaySans);
    }
}
