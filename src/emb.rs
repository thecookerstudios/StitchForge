//! EMB files, step 1 of the clean-room plan (docs/emb-clean-room.md): the
//! container only. An EMB is a Microsoft compound file (MS-CFB, publicly
//! documented by Microsoft). This module lists its streams, reads the
//! standard OLE summary properties (MS-OLEPS, also public) and picks out a
//! preview picture when one is stored in a standard image format.
//!
//! It does not decode Wilcom's own design data. Stitch data and objects
//! (steps 2 and 3) are only written from the format spec that comes out of
//! the researcher's study of owners' sample files, and only after a lawyer
//! has confirmed the approach.

use serde::Serialize;
use std::io::Read;
use std::path::Path;

#[derive(Clone, Debug, Serialize)]
pub struct Stream {
    /// Path inside the container, e.g. "/Contents".
    pub path: String,
    pub bytes: u64,
    /// Bits of entropy per byte (0–8): above ~7.5 means compressed or
    /// encrypted, which decides how step 2 can proceed.
    pub entropy: f64,
    /// What the first bytes look like ("png", "bmp", "zlib", "text"...).
    pub looks_like: String,
}

#[derive(Clone, Debug, Default, Serialize)]
pub struct EmbInfo {
    pub streams: Vec<Stream>,
    /// Standard summary properties (title, author, comments, application…).
    pub summary: Vec<(String, String)>,
    /// The preview picture, re-encoded as PNG, when one is stored in a
    /// standard image format.
    #[serde(skip)]
    pub preview_png: Option<Vec<u8>>,
    /// Which stream the preview came from.
    pub preview_from: Option<String>,
}

const MAX_STREAM: u64 = 64 << 20;

/// Open an EMB (or any compound file) and describe its container.
pub fn probe(path: &Path) -> Result<EmbInfo, String> {
    let file = std::fs::File::open(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let mut comp = cfb::CompoundFile::open(file).map_err(|e| format!("{}: not a compound file ({e})", path.display()))?;
    let paths: Vec<(String, u64)> = comp
        .walk()
        .filter(|e| e.is_stream())
        .map(|e| (e.path().to_string_lossy().replace('\\', "/"), e.len()))
        .collect();
    let mut info = EmbInfo::default();
    for (p, len) in paths {
        let mut data = Vec::new();
        if len <= MAX_STREAM {
            if let Ok(mut s) = comp.open_stream(&p) {
                let _ = s.read_to_end(&mut data);
            }
        }
        let leaf = p.rsplit('/').next().unwrap_or(&p).to_string();
        if leaf.trim_start_matches('\u{5}') == "SummaryInformation" {
            info.summary = summary_properties(&data);
        }
        if info.preview_png.is_none() {
            if let Some(png) = preview_from(&data) {
                info.preview_png = Some(png);
                info.preview_from = Some(p.clone());
            }
        }
        info.streams.push(Stream { path: p, bytes: len, entropy: entropy(&data), looks_like: sniff(&data).into() });
    }
    Ok(info)
}

fn entropy(d: &[u8]) -> f64 {
    if d.is_empty() {
        return 0.0;
    }
    let mut n = [0usize; 256];
    for b in d {
        n[*b as usize] += 1;
    }
    let len = d.len() as f64;
    n.iter().filter(|c| **c > 0).map(|c| {
        let p = *c as f64 / len;
        -p * p.log2()
    }).sum()
}

fn sniff(d: &[u8]) -> &'static str {
    match d {
        [0x89, b'P', b'N', b'G', ..] => "png",
        [0xFF, 0xD8, 0xFF, ..] => "jpeg",
        [b'B', b'M', ..] => "bmp",
        [b'G', b'I', b'F', ..] => "gif",
        [0x01, 0, 0, 0, ..] if d.len() > 44 && &d[40..44] == b" EMF" => "emf",
        [0xD7, 0xCD, 0xC6, 0x9A, ..] => "wmf",
        [0x78, 0x01 | 0x5E | 0x9C | 0xDA, ..] => "zlib",
        [0x1F, 0x8B, ..] => "gzip",
        [b'P', b'K', 3, 4, ..] => "zip",
        [0xFE, 0xFF, ..] => "property set",
        [] => "empty",
        _ if d.iter().take(64).all(|b| b.is_ascii_graphic() || b.is_ascii_whitespace()) => "text",
        _ => "binary",
    }
}

/// A preview picture: a standard image at the start of the stream, or a
/// bare Windows DIB (BITMAPINFOHEADER without the "BM" file header).
fn preview_from(d: &[u8]) -> Option<Vec<u8>> {
    let png = |img: image::DynamicImage| {
        let mut out = std::io::Cursor::new(Vec::new());
        img.write_to(&mut out, image::ImageFormat::Png).ok()?;
        Some(out.into_inner())
    };
    match sniff(d) {
        "png" | "jpeg" | "bmp" | "gif" => return image::load_from_memory(d).ok().and_then(png),
        _ => {}
    }
    // bare DIB: header size 40, sane width/height, 1–32 bpp
    if d.len() > 40 && u32::from_le_bytes(d[0..4].try_into().ok()?) == 40 {
        let w = i32::from_le_bytes(d[4..8].try_into().ok()?);
        let h = i32::from_le_bytes(d[8..12].try_into().ok()?);
        let bpp = u16::from_le_bytes(d[14..16].try_into().ok()?);
        if (1..=4096).contains(&w) && h != 0 && h.abs() <= 8192 && [1, 4, 8, 16, 24, 32].contains(&bpp) {
            let colors = u32::from_le_bytes(d[32..36].try_into().ok()?);
            let pal = if bpp <= 8 { if colors == 0 { 1u32 << bpp } else { colors } } else { 0 };
            let off = 14 + 40 + pal * 4;
            let mut bmp = Vec::with_capacity(d.len() + 14);
            bmp.extend_from_slice(b"BM");
            bmp.extend_from_slice(&((d.len() + 14) as u32).to_le_bytes());
            bmp.extend_from_slice(&[0; 4]);
            bmp.extend_from_slice(&off.to_le_bytes());
            bmp.extend_from_slice(d);
            return image::load_from_memory_with_format(&bmp, image::ImageFormat::Bmp).ok().and_then(png);
        }
    }
    None
}

/// Strings from an OLE SummaryInformation property set (MS-OLEPS).
fn summary_properties(d: &[u8]) -> Vec<(String, String)> {
    let u16_at = |o: usize| d.get(o..o + 2).map(|b| u16::from_le_bytes([b[0], b[1]]));
    let u32_at = |o: usize| d.get(o..o + 4).map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]));
    let mut out = Vec::new();
    if u16_at(0) != Some(0xFFFE) {
        return out;
    }
    // first property set: FMTID (16 bytes) then offset, at 28
    let Some(set) = u32_at(28 + 16).map(|v| v as usize) else { return out };
    let Some(count) = u32_at(set + 4) else { return out };
    let mut codepage = 1252u16;
    let mut props = Vec::new();
    for i in 0..count.min(256) as usize {
        let (Some(id), Some(off)) = (u32_at(set + 8 + i * 8), u32_at(set + 12 + i * 8)) else { break };
        props.push((id, set + off as usize));
    }
    for &(id, at) in &props {
        if id == 1 && u32_at(at) == Some(2) {
            codepage = u16_at(at + 4).unwrap_or(1252);
        }
    }
    let name = |id: u32| match id {
        2 => "Title",
        3 => "Subject",
        4 => "Author",
        5 => "Keywords",
        6 => "Comments",
        8 => "Last saved by",
        9 => "Revision",
        18 => "Application",
        _ => "",
    };
    for (id, at) in props {
        let label = name(id);
        if label.is_empty() || u32_at(at) != Some(30) {
            continue; // only VT_LPSTR strings
        }
        let Some(len) = u32_at(at + 4).map(|v| v as usize) else { continue };
        let Some(raw) = d.get(at + 8..at + 8 + len.min(4096)) else { continue };
        let raw: Vec<u8> = raw.iter().copied().take_while(|b| *b != 0).collect();
        let text = if codepage == 65001 {
            String::from_utf8_lossy(&raw).to_string()
        } else {
            raw.iter().map(|b| *b as char).collect() // Latin-1 / 1252 near enough for names
        };
        if !text.trim().is_empty() {
            out.push((label.to_string(), text.trim().to_string()));
        }
    }
    out
}

impl EmbInfo {
    pub fn lines(&self) -> Vec<String> {
        let mut v = Vec::new();
        for (k, val) in &self.summary {
            v.push(format!("{k}: {val}"));
        }
        match &self.preview_from {
            Some(s) => v.push(format!("Preview picture: from {s}")),
            None => v.push("Preview picture: none in a standard image format".into()),
        }
        v.push(format!("{} streams:", self.streams.len()));
        for s in &self.streams {
            let note = if s.entropy > 7.5 { "  (compressed or encrypted)" } else { "" };
            v.push(format!("  {:<40} {:>9} bytes  entropy {:.2}  {}{}", s.path, s.bytes, s.entropy, s.looks_like, note));
        }
        v
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    #[test]
    fn reads_streams_and_preview_from_a_compound_file() {
        // A compound file we make ourselves, laid out like the public
        // description of EMB: a preview stream and a data stream.
        let dir = std::env::temp_dir().join(format!("sf-emb-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let p = dir.join("test.emb");
        let mut img = image::RgbImage::new(8, 6);
        img.put_pixel(1, 1, image::Rgb([200, 20, 20]));
        let mut png = std::io::Cursor::new(Vec::new());
        image::DynamicImage::ImageRgb8(img).write_to(&mut png, image::ImageFormat::Png).unwrap();
        {
            let mut c = cfb::create(&p).unwrap();
            c.create_stream("/Preview").unwrap().write_all(png.get_ref()).unwrap();
            c.create_stream("/Data").unwrap().write_all(&[7u8; 300]).unwrap();
            c.flush().unwrap();
        }
        let info = probe(&p).unwrap();
        assert_eq!(info.streams.len(), 2);
        assert_eq!(info.preview_from.as_deref(), Some("/Preview"));
        let back = image::load_from_memory(info.preview_png.as_ref().unwrap()).unwrap();
        assert_eq!((back.width(), back.height()), (8, 6));
        let data = info.streams.iter().find(|s| s.path == "/Data").unwrap();
        assert!(data.entropy < 0.1);
        assert!(probe(&dir.join("missing.emb")).is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
