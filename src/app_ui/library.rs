//! The Design library window: catalogue a folder of thousands of stitch
//! files, search it, and open a design. Desktop only.

use eframe::egui::{self, Color32, RichText, Sense, Vec2};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;
use stitchforge::catalog::{self, Catalog, Kind, Progress};

#[derive(PartialEq, Clone, Copy)]
pub enum Show {
    All,
    Stitch,
    EmbNeedsCopy,
}

pub struct LibraryUi {
    pub open: bool,
    pub root: Option<PathBuf>,
    pub cat: Option<Arc<Catalog>>,
    scanning: Option<(Arc<Progress>, std::thread::JoinHandle<Result<Catalog, String>>)>,
    query: String,
    show: Show,
    hits: Vec<usize>,
    dirty_hits: bool,
    thumbs: HashMap<usize, egui::TextureHandle>,
    /// EMB entry → its stitch copy's entry (for the preview).
    twin_of: HashMap<usize, usize>,
    pub error: Option<String>,
    selected: Option<usize>,
}

/// What the window asks the app to do.
pub enum Action {
    Open(PathBuf),
    /// The folder changed (remember it).
    Folder,
}

impl LibraryUi {
    pub fn new(root: Option<PathBuf>) -> Self {
        let cat = root.as_ref().and_then(|r| Catalog::load(r)).map(Arc::new);
        LibraryUi {
            open: false,
            root,
            cat,
            scanning: None,
            query: String::new(),
            show: Show::All,
            hits: Vec::new(),
            dirty_hits: true,
            thumbs: HashMap::new(),
            twin_of: HashMap::new(),
            error: None,
            selected: None,
        }
    }

    pub fn start_scan(&mut self, root: PathBuf) {
        if self.scanning.is_some() {
            return;
        }
        let progress = Arc::new(Progress::default());
        let p = progress.clone();
        let r = root.clone();
        let h = std::thread::spawn(move || catalog::scan(&r, &p));
        self.root = Some(root);
        self.scanning = Some((progress, h));
        self.error = None;
    }

    fn poll(&mut self, ctx: &egui::Context) {
        let finished = self.scanning.as_ref().map(|(_, h)| h.is_finished()).unwrap_or(false);
        if finished {
            let (_, h) = self.scanning.take().unwrap();
            match h.join() {
                Ok(Ok(c)) => {
                    if let Some(root) = &self.root {
                        let _ = std::fs::write(Catalog::dir(root).join("catalogue.html"), catalog::to_html(&c));
                        let _ = std::fs::write(Catalog::dir(root).join("catalogue.csv"), catalog::to_csv(&c));
                    }
                    self.cat = Some(Arc::new(c));
                    self.thumbs.clear();
                    self.twin_of.clear();
                    self.dirty_hits = true;
                }
                Ok(Err(e)) => self.error = Some(e),
                Err(_) => self.error = Some("The scan stopped unexpectedly".into()),
            }
        } else if self.scanning.is_some() {
            ctx.request_repaint_after(std::time::Duration::from_millis(150));
        }
    }

    fn refresh_hits(&mut self) {
        let Some(c) = &self.cat else {
            self.hits.clear();
            return;
        };
        if self.twin_of.is_empty() {
            let by: HashMap<&str, usize> = c.entries.iter().enumerate().map(|(i, e)| (e.rel.as_str(), i)).collect();
            for (i, e) in c.entries.iter().enumerate() {
                if let Some(t) = e.twin.as_deref().and_then(|t| by.get(t)) {
                    self.twin_of.insert(i, *t);
                }
            }
        }
        self.hits = c
            .search(&self.query)
            .into_iter()
            .filter(|&i| {
                let e = &c.entries[i];
                match self.show {
                    Show::All => true,
                    Show::Stitch => matches!(e.kind, Kind::Stitch(_)),
                    Show::EmbNeedsCopy => e.kind == Kind::Emb && e.twin.is_none(),
                }
            })
            .collect();
        self.dirty_hits = false;
    }

    fn thumb(&mut self, ctx: &egui::Context, i: usize) -> Option<egui::TextureHandle> {
        if let Some(t) = self.thumbs.get(&i) {
            return Some(t.clone());
        }
        let c = self.cat.as_ref()?;
        let src = self.twin_of.get(&i).copied().unwrap_or(i);
        let path = c.thumb_path(&c.entries[src])?;
        let bytes = std::fs::read(path).ok()?;
        let img = image::load_from_memory(&bytes).ok()?.to_rgba8();
        let size = [img.width() as usize, img.height() as usize];
        let ci = egui::ColorImage::from_rgba_unmultiplied(size, img.as_raw());
        if self.thumbs.len() > 800 {
            self.thumbs.clear();
        }
        let t = ctx.load_texture(format!("lib{i}"), ci, egui::TextureOptions::LINEAR);
        self.thumbs.insert(i, t.clone());
        Some(t)
    }

    pub fn window(&mut self, ctx: &egui::Context, accent: Color32) -> Option<Action> {
        if !self.open {
            return None;
        }
        self.poll(ctx);
        let mut act = None;
        let mut open = self.open;
        egui::Window::new("Design library")
            .open(&mut open)
            .default_size([980.0, 680.0])
            .resizable(true)
            .collapsible(false)
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    if ui.button("Choose folder…").on_hover_text("A folder of stitch files; subfolders are included").clicked() {
                        let mut dlg = rfd::FileDialog::new().set_title("Folder of designs");
                        if let Some(r) = &self.root {
                            dlg = dlg.set_directory(r);
                        }
                        if let Some(p) = dlg.pick_folder() {
                            self.cat = Catalog::load(&p).map(Arc::new);
                            self.thumbs.clear();
                            self.twin_of.clear();
                            self.dirty_hits = true;
                            act = Some(Action::Folder);
                            if self.cat.is_none() {
                                self.start_scan(p);
                            } else {
                                self.root = Some(p);
                            }
                        }
                    }
                    if let Some(r) = self.root.clone() {
                        ui.label(RichText::new(r.display().to_string()).weak());
                        if self.scanning.is_none() && ui.button("Rescan").on_hover_text("Only new and changed files are read again").clicked() {
                            self.start_scan(r);
                        }
                    }
                });
                if let Some((p, _)) = &self.scanning {
                    use std::sync::atomic::Ordering;
                    let found = p.found.load(Ordering::Relaxed);
                    let done = p.done.load(Ordering::Relaxed);
                    let stage = p.stage.lock().map(|s| s.clone()).unwrap_or_default();
                    ui.horizontal(|ui| {
                        ui.add(
                            egui::ProgressBar::new(if found > 0 { done as f32 / found as f32 } else { 0.0 })
                                .desired_width(320.0)
                                .text(format!("{stage}: {done} of {found}")),
                        );
                        if ui.button("Stop").clicked() {
                            p.cancel.store(true, Ordering::Relaxed);
                        }
                    });
                }
                if let Some(e) = &self.error {
                    ui.colored_label(Color32::from_rgb(220, 90, 70), e);
                }
                let Some(c) = self.cat.clone() else {
                    if self.scanning.is_none() {
                        ui.add_space(30.0);
                        ui.vertical_centered(|ui| {
                            ui.label(RichText::new("Point StitchForge at the folder where your designs live.").size(16.0));
                            ui.label(RichText::new("It reads DST, PES, EXP, JEF, VP3, XXX, U01, TAP and PEC, in every subfolder, and builds a searchable catalogue with previews.").weak());
                            ui.label(RichText::new("EMB files are listed and matched to a stitch copy with the same name. Export copies from the software that made them (its batch convert does a whole folder at once).").weak());
                        });
                    }
                    return;
                };
                let s = c.summary();
                ui.separator();
                ui.horizontal_wrapped(|ui| {
                    let r = ui.add(egui::TextEdit::singleline(&mut self.query).hint_text("Search names and folders").desired_width(260.0));
                    if r.changed() {
                        self.dirty_hits = true;
                    }
                    for (v, l) in [(Show::All, "All"), (Show::Stitch, "Stitch files"), (Show::EmbNeedsCopy, "EMB without a stitch copy")] {
                        if ui.selectable_label(self.show == v, l).clicked() {
                            self.show = v;
                            self.dirty_hits = true;
                        }
                    }
                    ui.label(
                        RichText::new(format!(
                            "{} designs · {} stitch files · {} EMB ({} with a stitch copy)",
                            c.entries.len(),
                            s.stitch_files,
                            s.emb_files,
                            s.emb_with_twin
                        ))
                        .weak(),
                    );
                });
                if self.dirty_hits {
                    self.refresh_hits();
                }
                ui.label(RichText::new(format!("{} shown · double-click to open · the catalogue and a printable contact sheet are saved in the folder's {} subfolder", self.hits.len(), catalog::DIR)).small().weak());
                ui.add_space(4.0);
                let cell = Vec2::new(150.0, 196.0);
                let cols = ((ui.available_width() / (cell.x + 8.0)).floor() as usize).max(1);
                let rows = self.hits.len().div_ceil(cols);
                let hits = self.hits.clone();
                egui::ScrollArea::vertical().auto_shrink([false, false]).show_rows(ui, cell.y + 8.0, rows, |ui, range| {
                    for row in range {
                        ui.horizontal(|ui| {
                            for col in 0..cols {
                                let Some(&i) = hits.get(row * cols + col) else { break };
                                let e = &c.entries[i];
                                let (rect, resp) = ui.allocate_exact_size(cell, Sense::click());
                                let sel = self.selected == Some(i);
                                let vis = ui.visuals().clone();
                                ui.painter().rect_filled(rect, 6.0, if sel { accent.gamma_multiply(0.35) } else if resp.hovered() { vis.widgets.hovered.bg_fill } else { vis.faint_bg_color });
                                let img_r = egui::Rect::from_min_size(rect.min + Vec2::new(11.0, 8.0), Vec2::splat(128.0));
                                ui.painter().rect_filled(img_r, 4.0, Color32::from_gray(245));
                                if let Some(t) = self.thumb(ui.ctx(), i) {
                                    ui.painter().image(t.id(), img_r, egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)), Color32::WHITE);
                                } else {
                                    let msg = if e.kind == Kind::Emb { if e.twin.is_some() { "EMB\n(copy found)" } else { "EMB\nneeds a copy" } } else { "can't read" };
                                    ui.painter().text(img_r.center(), egui::Align2::CENTER_CENTER, msg, egui::FontId::proportional(13.0), Color32::from_gray(120));
                                }
                                let name = e.name();
                                let short: String = if name.chars().count() > 20 { name.chars().take(19).collect::<String>() + "…" } else { name.to_string() };
                                ui.painter().text(rect.min + Vec2::new(8.0, 142.0), egui::Align2::LEFT_TOP, short, egui::FontId::proportional(12.5), vis.text_color());
                                let meta = match e.kind {
                                    Kind::Emb if e.twin.is_some() => "EMB · stitch copy found".to_string(),
                                    Kind::Emb => "EMB · needs a stitch copy".to_string(),
                                    _ if e.error.is_some() => format!("{} · unreadable", e.format()),
                                    _ => format!("{} · {:.2}×{:.2}\" · {}k", e.format(), e.width_mm / 25.4, e.height_mm / 25.4, (e.stitches as f64 / 1000.0).round()),
                                };
                                ui.painter().text(rect.min + Vec2::new(8.0, 160.0), egui::Align2::LEFT_TOP, meta, egui::FontId::proportional(11.0), vis.weak_text_color());
                                for (k, col) in e.colors.iter().take(10).enumerate() {
                                    let r = egui::Rect::from_min_size(rect.min + Vec2::new(8.0 + k as f32 * 12.0, 178.0), Vec2::splat(9.0));
                                    ui.painter().rect_filled(r, 2.0, Color32::from_rgb(col[0], col[1], col[2]));
                                }
                                let tip = format!("{}\n{} stitches · {} stops · {} trims", e.rel, e.stitches, e.stops, e.trims);
                                let resp = resp.on_hover_text(match (&e.kind, &e.twin, &e.error) {
                                    (Kind::Emb, Some(t), _) => format!("{}\nStitch copy: {t} (double-click opens it)", e.rel),
                                    (Kind::Emb, None, _) => format!("{}\nStitchForge doesn't open EMB. Export a DST or PES with the same name from the software that made it.", e.rel),
                                    (_, _, Some(err)) => format!("{}\n{err}", e.rel),
                                    _ => tip,
                                });
                                if resp.clicked() {
                                    self.selected = Some(i);
                                }
                                if resp.double_clicked() {
                                    match (&e.kind, &e.twin) {
                                        (Kind::Emb, Some(t)) => {
                                            act = Some(Action::Open(c.root.join(t.replace('/', std::path::MAIN_SEPARATOR_STR))));
                                        }
                                        (Kind::Emb, None) => {
                                            self.error = Some(format!("{} is an EMB file with no stitch copy yet. Export a DST or PES with the same name next to it, then Rescan.", e.name()));
                                        }
                                        _ if e.error.is_none() => act = Some(Action::Open(c.path_of(e))),
                                        _ => {}
                                    }
                                }
                            }
                        });
                    }
                });
            });
        self.open = open;
        act
    }
}
