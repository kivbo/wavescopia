use lofty::prelude::*;
use std::path::Path;

/// Imagen de la carpeta y, si no hay, la incrustada en el archivo.
pub fn cover(track: &Path) -> Option<Vec<u8>> {
    let dir = track.parent()?;
    let folder = ["cover.jpg", "cover.png", "folder.jpg"]
        .iter()
        .find_map(|n| std::fs::read(dir.join(n)).ok());
    folder.or_else(|| {
        let file = lofty::read_from_path(track).ok()?;
        let tag = file.primary_tag().or_else(|| file.first_tag())?;
        Some(tag.pictures().first()?.data().to_vec())
    })
}

/// Formato y calidad, por ejemplo `FLAC 16/44.1`.
pub fn format_info(track: &Path) -> Option<String> {
    let kind = track.extension()?.to_str()?.to_uppercase();
    let file = lofty::read_from_path(track).ok()?;
    let p = file.properties();
    let khz = p.sample_rate()? as f32 / 1000.0;
    Some(match p.bit_depth() {
        Some(bits) => format!("{kind} {bits}/{khz}"),
        None => format!("{kind} {} kbps", p.audio_bitrate()?),
    })
}

/// Imagen de portada que está junto a la canción, si la hay.
pub fn folder_cover(track: &Path) -> Option<std::path::PathBuf> {
    let dir = track.parent()?;
    ["cover.jpg", "cover.png", "folder.jpg"]
        .iter()
        .map(|n| dir.join(n))
        .find(|p| p.is_file())
}
