//! Design library: scan a folder (and its subfolders) of stitch files,
//! build a catalogue with thumbnails, size, stitch count and colours, and
//! keep it up to date incrementally. Built for shops moving thousands of
//! existing designs across.
//!
//! The catalogue lives in `<folder>/.stitchforge-library/`: `index.json`
//! plus one small PNG thumbnail per design. A rescan only reads files whose
//! size or modification time changed.
//!
//! Wilcom EMB files are listed but not read: StitchForge does not open EMB.
//! Each one is matched with a stitch file of the same name in the same
//! folder if there is one (for example from a batch export), so the shop can
//! see which designs still need converting.

use crate::design::Cmd;
use crate::formats::{self, Format};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::Mutex;

pub const DIR: &str = ".stitchforge-library";
const THUMB: u32 = 160;
const VERSION: u32 = 1;

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub enum Kind {
    /// A stitch file StitchForge reads (format name, e.g. "DST").
    Stitch(String),
    /// A Wilcom EMB design (listed, not read).
    Emb,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Entry {
    /// Path relative to the library folder, with `/` separators.
    pub rel: String,
    pub kind: Kind,
    pub bytes: u64,
    pub modified: u64,
    pub width_mm: f64,
    pub height_mm: f64,
    pub stitches: usize,
    pub stops: usize,
    pub trims: usize,
    /// Colours stored in the file (PES, VP3, JEF...), one per stop.
    pub colors: Vec<[u8; 3]>,
    /// Thumbnail file name inside the catalogue folder.
    pub thumb: Option<String>,
    /// For EMB: the stitch file with the same name in the same folder.
    pub twin: Option<String>,
    pub error: Option<String>,
}

impl Entry {
    pub fn name(&self) -> &str {
        let f = self.rel.rsplit('/').next().unwrap_or(&self.rel);
        f.rsplit_once('.').map(|(s, _)| s).unwrap_or(f)
    }
    pub fn format(&self) -> &str {
        match &self.kind {
            Kind::Stitch(f) => f,
            Kind::Emb => "EMB",
        }
    }
    pub fn folder(&self) -> &str {
        self.rel.rsplit_once('/').map(|(d, _)| d).unwrap_or("")
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, Default)]
pub struct Catalog {
    pub version: u32,
    pub root: PathBuf,
    pub entries: Vec<Entry>,
    /// When the last scan finished (seconds since 1970).
    pub scanned: u64,
}

#[derive(Clone, Debug, Default)]
pub struct Summary {
    pub stitch_files: usize,
    pub emb_files: usize,
    pub emb_with_twin: usize,
    pub unreadable: usize,
    pub by_format: Vec<(String, usize)>,
}

impl Catalog {
    pub fn dir(root: &Path) -> PathBuf {
        root.join(DIR)
    }

    /// The saved catalogue for a folder, if any.
    pub fn load(root: &Path) -> Option<Catalog> {
        let s = std::fs::read_to_string(Self::dir(root).join("index.json")).ok()?;
        let mut c: Catalog = serde_json::from_str(&s).ok()?;
        if c.version != VERSION {
            return None;
        }
        c.root = root.to_path_buf();
        Some(c)
    }

    pub fn save(&self) -> Result<(), String> {
        let d = Self::dir(&self.root);
        std::fs::create_dir_all(&d).map_err(|e| format!("{}: {e}", d.display()))?;
        let s = serde_json::to_string(self).map_err(|e| e.to_string())?;
        let tmp = d.join("index.json.tmp");
        std::fs::write(&tmp, s).map_err(|e| format!("{}: {e}", tmp.display()))?;
        std::fs::rename(&tmp, d.join("index.json")).map_err(|e| e.to_string())
    }

    pub fn path_of(&self, e: &Entry) -> PathBuf {
        self.root.join(e.rel.replace('/', std::path::MAIN_SEPARATOR_STR))
    }

    pub fn thumb_path(&self, e: &Entry) -> Option<PathBuf> {
        e.thumb.as_ref().map(|t| Self::dir(&self.root).join(t))
    }

    pub fn summary(&self) -> Summary {
        let mut s = Summary::default();
        let mut by: HashMap<String, usize> = HashMap::new();
        for e in &self.entries {
            match e.kind {
                Kind::Emb => {
                    s.emb_files += 1;
                    if e.twin.is_some() {
                        s.emb_with_twin += 1;
                    }
                }
                Kind::Stitch(_) => {
                    s.stitch_files += 1;
                    if e.error.is_some() {
                        s.unreadable += 1;
                    }
                }
            }
            *by.entry(e.format().to_string()).or_default() += 1;
        }
        let mut v: Vec<_> = by.into_iter().collect();
        v.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
        s.by_format = v;
        s
    }

    /// Entries matching a search (all words must appear in the name or
    /// folder, case ignored).
    pub fn search<'a>(&'a self, q: &str) -> Vec<usize> {
        let words: Vec<String> = q.split_whitespace().map(|w| w.to_lowercase()).collect();
        self.entries
            .iter()
            .enumerate()
            .filter(|(_, e)| {
                let hay = e.rel.to_lowercase();
                words.iter().all(|w| hay.contains(w.as_str()))
            })
            .map(|(i, _)| i)
            .collect()
    }
}

/// Progress of a running scan, shared with the window that shows it.
#[derive(Default)]
pub struct Progress {
    pub found: AtomicUsize,
    pub done: AtomicUsize,
    pub cancel: AtomicBool,
    pub stage: Mutex<String>,
}

fn is_emb(p: &Path) -> bool {
    p.extension().map(|e| e.eq_ignore_ascii_case("emb")).unwrap_or(false)
}

fn stitch_format(p: &Path) -> Option<Format> {
    p.extension().and_then(|e| Format::from_ext(&e.to_string_lossy()))
}

/// Every stitch file and EMB under `root` (the catalogue folder and hidden
/// folders are skipped).
pub fn find_files(root: &Path, progress: &Progress) -> Vec<PathBuf> {
    let mut out = Vec::new();
    let mut stack = vec![root.to_path_buf()];
    while let Some(d) = stack.pop() {
        if progress.cancel.load(Ordering::Relaxed) {
            break;
        }
        let Ok(rd) = std::fs::read_dir(&d) else { continue };
        for ent in rd.flatten() {
            let p = ent.path();
            let name = ent.file_name().to_string_lossy().to_string();
            if name.starts_with('.') {
                continue;
            }
            let Ok(ft) = ent.file_type() else { continue };
            if ft.is_dir() {
                stack.push(p);
            } else if ft.is_file() && (is_emb(&p) || stitch_format(&p).is_some()) {
                out.push(p);
                progress.found.fetch_add(1, Ordering::Relaxed);
            }
        }
    }
    out.sort();
    out
}

fn rel_of(root: &Path, p: &Path) -> String {
    p.strip_prefix(root)
        .unwrap_or(p)
        .components()
        .map(|c| c.as_os_str().to_string_lossy().to_string())
        .collect::<Vec<_>>()
        .join("/")
}

fn stamp_of(p: &Path) -> (u64, u64) {
    let m = std::fs::metadata(p).ok();
    let bytes = m.as_ref().map(|m| m.len()).unwrap_or(0);
    let modified = m
        .and_then(|m| m.modified().ok())
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|d| d.as_secs())
        .unwrap_or(0);
    (bytes, modified)
}

/// Stable short name for a thumbnail (FNV-1a of the relative path).
fn thumb_name(rel: &str) -> String {
    let mut h: u64 = 0xcbf29ce484222325;
    for b in rel.bytes() {
        h ^= b as u64;
        h = h.wrapping_mul(0x100000001b3);
    }
    format!("t{h:016x}.png")
}

/// Distinct colours for stops in files that don't store any.
const STARTER: [[u8; 3]; 10] = [
    [30, 30, 32],
    [200, 30, 40],
    [30, 80, 180],
    [240, 180, 20],
    [30, 140, 70],
    [120, 60, 160],
    [230, 110, 30],
    [20, 150, 170],
    [150, 90, 50],
    [200, 80, 150],
];

/// Read one stitch file: its numbers and a thumbnail.
fn read_one(path: &Path, rel: &str, fmt: Format, cat_dir: &Path) -> Entry {
    let (bytes, modified) = stamp_of(path);
    let mut e = Entry {
        rel: rel.to_string(),
        kind: Kind::Stitch(fmt.ext().to_ascii_uppercase()),
        bytes,
        modified,
        width_mm: 0.0,
        height_mm: 0.0,
        stitches: 0,
        stops: 0,
        trims: 0,
        colors: Vec::new(),
        thumb: None,
        twin: None,
        error: None,
    };
    let f = match formats::read_file(path) {
        Ok(f) => f,
        Err(err) => {
            e.error = Some(err);
            return e;
        }
    };
    let (mut x0, mut y0, mut x1, mut y1) = (f64::MAX, f64::MAX, f64::MIN, f64::MIN);
    let mut stops = 1;
    for c in &f.cmds {
        match c {
            Cmd::Stitch(p) => {
                e.stitches += 1;
                x0 = x0.min(p.x);
                y0 = y0.min(p.y);
                x1 = x1.max(p.x);
                y1 = y1.max(p.y);
            }
            Cmd::Trim => e.trims += 1,
            Cmd::Color(i) => stops = stops.max(i + 1),
            _ => {}
        }
    }
    e.stops = stops.max(f.stop_colors.len()).max(1);
    if e.stitches == 0 {
        e.error = Some("no stitches".into());
        return e;
    }
    e.width_mm = x1 - x0;
    e.height_mm = y1 - y0;
    e.colors = f.stop_colors.iter().flatten().copied().collect();
    let colors: Vec<[u8; 3]> = (0..e.stops)
        .map(|i| f.stop_colors.get(i).copied().flatten().unwrap_or(STARTER[i % STARTER.len()]))
        .collect();
    let png = thumbnail(&f.cmds, &colors, (x0, y0, x1, y1));
    let name = thumb_name(rel);
    if std::fs::write(cat_dir.join(&name), png).is_ok() {
        e.thumb = Some(name);
    }
    e
}

/// Draw the stitches into a small square PNG on a light background.
pub fn thumbnail(cmds: &[Cmd], colors: &[[u8; 3]], b: (f64, f64, f64, f64)) -> Vec<u8> {
    let s = THUMB as usize;
    let mut px = vec![245u8; s * s * 3];
    let (x0, y0, x1, y1) = b;
    let span = (x1 - x0).max(y1 - y0).max(1.0);
    let pad = 6.0;
    let k = (s as f64 - 2.0 * pad) / span;
    let ox = pad + ((s as f64 - 2.0 * pad) - (x1 - x0) * k) / 2.0;
    let oy = pad + ((s as f64 - 2.0 * pad) - (y1 - y0) * k) / 2.0;
    let map = |x: f64, y: f64| ((x - x0) * k + ox, (y - y0) * k + oy);
    let mut col = colors.first().copied().unwrap_or([30, 30, 32]);
    let mut last: Option<(f64, f64)> = None;
    let plot = |px: &mut Vec<u8>, x: i64, y: i64, c: [u8; 3]| {
        if x >= 0 && y >= 0 && (x as usize) < s && (y as usize) < s {
            let i = (y as usize * s + x as usize) * 3;
            px[i..i + 3].copy_from_slice(&c);
        }
    };
    for c in cmds {
        match c {
            Cmd::Color(i) => {
                col = colors.get(*i).copied().unwrap_or(STARTER[i % STARTER.len()]);
                last = None;
            }
            Cmd::Jump(_) | Cmd::Trim => last = None,
            Cmd::Stitch(p) => {
                let q = map(p.x, p.y);
                if let Some(a) = last {
                    let n = ((q.0 - a.0).abs().max((q.1 - a.1).abs()).ceil() as i64).max(1);
                    for t in 0..=n {
                        let f = t as f64 / n as f64;
                        let x = (a.0 + (q.0 - a.0) * f).round() as i64;
                        let y = (a.1 + (q.1 - a.1) * f).round() as i64;
                        plot(&mut px, x, y, col);
                    }
                } else {
                    plot(&mut px, q.0.round() as i64, q.1.round() as i64, col);
                }
                last = Some(q);
            }
            Cmd::End => {}
        }
    }
    let mut out = Vec::new();
    {
        let enc = image::codecs::png::PngEncoder::new(&mut out);
        let _ = image::ImageEncoder::write_image(enc, &px, THUMB, THUMB, image::ExtendedColorType::Rgb8);
    }
    out
}

/// Scan `root`, reusing what an earlier catalogue already knows about files
/// that haven't changed. Runs on several threads.
pub fn scan(root: &Path, progress: &Progress) -> Result<Catalog, String> {
    let cat_dir = Catalog::dir(root);
    std::fs::create_dir_all(&cat_dir).map_err(|e| format!("Cannot write the catalogue in {}: {e}", cat_dir.display()))?;
    *progress.stage.lock().unwrap() = "Finding designs".into();
    let files = find_files(root, progress);
    let old: HashMap<String, Entry> = Catalog::load(root)
        .map(|c| c.entries.into_iter().map(|e| (e.rel.clone(), e)).collect())
        .unwrap_or_default();
    *progress.stage.lock().unwrap() = "Reading designs".into();
    progress.done.store(0, Ordering::Relaxed);
    let next = AtomicUsize::new(0);
    let results: Mutex<Vec<(usize, Entry)>> = Mutex::new(Vec::with_capacity(files.len()));
    let workers = std::thread::available_parallelism().map(|n| n.get()).unwrap_or(4).clamp(1, 8);
    std::thread::scope(|sc| {
        for _ in 0..workers {
            sc.spawn(|| loop {
                if progress.cancel.load(Ordering::Relaxed) {
                    break;
                }
                let i = next.fetch_add(1, Ordering::Relaxed);
                let Some(p) = files.get(i) else { break };
                let rel = rel_of(root, p);
                let (bytes, modified) = stamp_of(p);
                let reuse = old.get(&rel).filter(|e| {
                    e.bytes == bytes
                        && e.modified == modified
                        && e.thumb.as_ref().map(|t| cat_dir.join(t).exists()).unwrap_or(true)
                });
                let e = if let Some(e) = reuse {
                    e.clone()
                } else if is_emb(p) {
                    // the container's own preview picture, when it has one
                    let thumb = crate::emb::probe(p).ok().and_then(|i| i.preview_png).and_then(|png| {
                        let name = thumb_name(&rel);
                        std::fs::write(cat_dir.join(&name), png).ok().map(|_| name)
                    });
                    Entry {
                        rel: rel.clone(),
                        kind: Kind::Emb,
                        bytes,
                        modified,
                        width_mm: 0.0,
                        height_mm: 0.0,
                        stitches: 0,
                        stops: 0,
                        trims: 0,
                        colors: Vec::new(),
                        thumb,
                        twin: None,
                        error: None,
                    }
                } else {
                    read_one(p, &rel, stitch_format(p).unwrap(), &cat_dir)
                };
                results.lock().unwrap().push((i, e));
                progress.done.fetch_add(1, Ordering::Relaxed);
            });
        }
    });
    let mut v = results.into_inner().unwrap();
    v.sort_by_key(|(i, _)| *i);
    let mut entries: Vec<Entry> = v.into_iter().map(|(_, e)| e).collect();
    // EMB twins: a stitch file with the same name in the same folder
    let mut by_stem: HashMap<(String, String), String> = HashMap::new();
    for e in &entries {
        if matches!(e.kind, Kind::Stitch(_)) && e.error.is_none() {
            let key = (e.folder().to_lowercase(), e.name().to_lowercase());
            // prefer formats that keep colours
            let better = |r: &str| r.to_lowercase().ends_with(".pes") || r.to_lowercase().ends_with(".vp3") || r.to_lowercase().ends_with(".jef");
            match by_stem.get(&key) {
                Some(cur) if better(cur) => {}
                _ => {
                    by_stem.insert(key, e.rel.clone());
                }
            }
        }
    }
    for e in entries.iter_mut() {
        if e.kind == Kind::Emb {
            e.twin = by_stem.get(&(e.folder().to_lowercase(), e.name().to_lowercase())).cloned();
        }
    }
    // remove thumbnails of files that are gone
    let keep: std::collections::HashSet<&str> = entries.iter().filter_map(|e| e.thumb.as_deref()).collect();
    if let Ok(rd) = std::fs::read_dir(&cat_dir) {
        for f in rd.flatten() {
            let n = f.file_name().to_string_lossy().to_string();
            if n.starts_with('t') && n.ends_with(".png") && !keep.contains(n.as_str()) {
                let _ = std::fs::remove_file(f.path());
            }
        }
    }
    let scanned = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let cat = Catalog { version: VERSION, root: root.to_path_buf(), entries, scanned };
    if !progress.cancel.load(Ordering::Relaxed) {
        cat.save()?;
    }
    Ok(cat)
}

fn esc(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

/// A spreadsheet of the catalogue (one row per file).
pub fn to_csv(c: &Catalog) -> String {
    let mut s = String::from("file,format,width_mm,height_mm,width_in,height_in,stitches,stops,trims,colours,converted_copy,problem\n");
    let q = |v: &str| if v.contains([',', '"', '\n']) { format!("\"{}\"", v.replace('"', "\"\"")) } else { v.to_string() };
    for e in &c.entries {
        let cols: Vec<String> = e.colors.iter().map(|c| format!("#{:02x}{:02x}{:02x}", c[0], c[1], c[2])).collect();
        s += &format!(
            "{},{},{:.1},{:.1},{:.2},{:.2},{},{},{},{},{},{}\n",
            q(&e.rel),
            e.format(),
            e.width_mm,
            e.height_mm,
            e.width_mm / 25.4,
            e.height_mm / 25.4,
            e.stitches,
            e.stops,
            e.trims,
            q(&cols.join(" ")),
            q(e.twin.as_deref().unwrap_or("")),
            q(e.error.as_deref().unwrap_or(if e.kind == Kind::Emb && e.twin.is_none() { "EMB: export a stitch copy from the original software" } else { "" })),
        );
    }
    s
}

/// A browsable, searchable contact sheet of the whole library, saved next
/// to the index (open it in any browser).
pub fn to_html(c: &Catalog) -> String {
    let sum = c.summary();
    let mut cards = String::new();
    let thumb_of: HashMap<&str, &str> = c.entries.iter().filter_map(|e| e.thumb.as_deref().map(|t| (e.rel.as_str(), t))).collect();
    for e in &c.entries {
        let own = e.thumb.clone().or_else(|| e.twin.as_deref().and_then(|t| thumb_of.get(t)).map(|t| t.to_string()));
        let img = match &own {
            Some(t) => format!("<img loading=lazy src=\"{}\" alt=\"\">", esc(t)),
            None => format!("<div class=ph>{}</div>", esc(e.format())),
        };
        let meta = match (&e.kind, &e.error) {
            (Kind::Emb, _) => match &e.twin {
                Some(t) => format!("EMB · copy: {}", esc(t.rsplit('/').next().unwrap_or(t))),
                None => "EMB · needs a stitch copy".to_string(),
            },
            (_, Some(err)) => format!("{} · {}", esc(e.format()), esc(err)),
            _ => format!(
                "{} · {:.2}&times;{:.2} in · {} st · {} col",
                esc(e.format()),
                e.width_mm / 25.4,
                e.height_mm / 25.4,
                e.stitches,
                e.stops
            ),
        };
        let dots: String = e.colors.iter().take(12).map(|c| format!("<i style=\"background:#{:02x}{:02x}{:02x}\"></i>", c[0], c[1], c[2])).collect();
        let cls = if e.kind == Kind::Emb && e.twin.is_none() { " emb" } else { "" };
        cards += &format!(
            "<a class=\"card{cls}\" href=\"../{}\" data-k=\"{}\">{img}<b>{}</b><span>{}</span><em>{}</em><s>{dots}</s></a>\n",
            esc(&e.rel),
            esc(&e.rel.to_lowercase()),
            esc(e.name()),
            meta,
            esc(e.folder()),
        );
    }
    let fmts: String = sum.by_format.iter().map(|(f, n)| format!("{f} {n}")).collect::<Vec<_>>().join(" · ");
    format!(
        r#"<!doctype html><meta charset=utf-8><meta name=viewport content="width=device-width,initial-scale=1"><title>Design library</title>
<style>
:root{{--bg:#f4f3f0;--fg:#222;--weak:#777;--card:#fff;--line:#ddd;--acc:#c85c34}}
@media (prefers-color-scheme:dark){{:root{{--bg:#1e1f22;--fg:#eee;--weak:#999;--card:#2a2b2f;--line:#3a3b40}}}}
body{{margin:0;font:14px system-ui,sans-serif;background:var(--bg);color:var(--fg)}}
header{{position:sticky;top:0;background:var(--bg);padding:14px max(16px,env(safe-area-inset-left));border-bottom:1px solid var(--line);display:flex;gap:16px;flex-wrap:wrap;align-items:center}}
h1{{font-size:18px;margin:0}} input{{font:inherit;padding:6px 10px;border:1px solid var(--line);border-radius:6px;background:var(--card);color:var(--fg);min-width:240px}}
small{{color:var(--weak)}} main{{padding:12px max(12px,env(safe-area-inset-left))}}
.card{{display:inline-block;vertical-align:top;width:170px;margin:4px;box-sizing:border-box;background:var(--card);border:1px solid var(--line);border-radius:8px;padding:8px;color:inherit;text-decoration:none}}
.card>*{{display:block;margin-top:3px}} .card[hidden]{{display:none}}
.card img,.ph{{width:100%;height:150px;border-radius:4px;background:#f5f5f5;object-fit:contain}} .ph{{display:grid;place-items:center;color:#999;font-weight:600}}
.card b{{white-space:nowrap;overflow:hidden;text-overflow:ellipsis}} .card span,.card em{{font-size:12px;color:var(--weak);font-style:normal;overflow:hidden;text-overflow:ellipsis;white-space:nowrap}}
.card s{{text-decoration:none;height:10px}} .card i{{width:10px;height:10px;border-radius:2px;display:inline-block;margin-right:2px}}
.emb{{border-color:var(--acc)}} label{{display:flex;gap:6px;align-items:center}}
</style>
<header><h1>Design library</h1><input id=q placeholder="Search names and folders" autofocus>
<label><input type=checkbox id=e style="min-width:0"> Only EMB without a stitch copy</label>
<small id=n></small><small>{total} files · {fmts} · {emb_missing} EMB still need a stitch copy</small></header>
<main id=g>
{cards}</main>
<script>
const q=document.getElementById('q'),e=document.getElementById('e'),n=document.getElementById('n'),cs=[...document.querySelectorAll('.card')];
function f(){{const w=q.value.toLowerCase().split(/\s+/).filter(Boolean);let k=0;for(const c of cs){{const ok=w.every(x=>c.dataset.k.includes(x))&&(!e.checked||c.classList.contains('emb'));c.hidden=!ok;if(ok)k++}}n.textContent=k+' shown'}}
q.oninput=f;e.onchange=f;f();
</script>"#,
        total = c.entries.len(),
        fmts = esc(&fmts),
        emb_missing = sum.emb_files - sum.emb_with_twin,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scan_reads_stitch_files_and_matches_emb_twins() {
        let dir = std::env::temp_dir().join(format!("sf-lib-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("caps")).unwrap();
        // a small design written as DST and PES
        let svg = include_str!("../examples/left-chest-logo.svg");
        let (opt, _) = crate::import::font_options(None).unwrap();
        let mut art = crate::import::load_svg_str(svg, &opt).unwrap();
        crate::import::fit(&mut art, Some(60.0), None);
        let d = crate::design::build(
            "t",
            &art,
            &crate::thread::generic_chart(),
            &crate::settings::recipe("pique").unwrap(),
            crate::settings::Profile::Flat,
        )
        .unwrap();
        for (name, fmt) in [("logo.dst", Format::Dst), ("caps/logo.pes", Format::Pes)] {
            let bytes = formats::write(&d, fmt);
            std::fs::write(dir.join(name), bytes).unwrap();
        }
        std::fs::write(dir.join("logo.emb"), b"not read").unwrap();
        std::fs::write(dir.join("caps/other.emb"), b"not read").unwrap();
        std::fs::write(dir.join("notes.txt"), b"ignored").unwrap();
        let p = Progress::default();
        let c = scan(&dir, &p).unwrap();
        assert_eq!(c.entries.len(), 4);
        let s = c.summary();
        assert_eq!(s.stitch_files, 2);
        assert_eq!(s.emb_files, 2);
        assert_eq!(s.emb_with_twin, 1);
        let dst = c.entries.iter().find(|e| e.rel == "logo.dst").unwrap();
        assert!(dst.stitches > 100 && (dst.width_mm - 60.0).abs() < 3.0, "{dst:?}");
        assert!(c.thumb_path(dst).unwrap().exists());
        let pes = c.entries.iter().find(|e| e.rel == "caps/logo.pes").unwrap();
        assert!(!pes.colors.is_empty());
        assert_eq!(c.entries.iter().find(|e| e.rel == "logo.emb").unwrap().twin.as_deref(), Some("logo.dst"));
        // a rescan reuses unchanged entries and keeps the same result
        let c2 = scan(&dir, &Progress::default()).unwrap();
        assert_eq!(c2.entries.len(), 4);
        assert_eq!(c2.search("caps").len(), 2);
        assert!(to_html(&c2).contains("Design library"));
        assert!(to_csv(&c2).lines().count() == 5);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
