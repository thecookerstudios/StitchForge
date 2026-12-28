//! Name drops: personalisation runs on multi-head machines.
//!
//! A drop file sews the logo on every head, then stops; each name follows on
//! its own stop so the operator runs it on one head at a time:
//!   logo · STOP · name 1 (head 1) · STOP · name 2 (head 2) · STOP · …
//! Names come from an Excel or CSV sheet; you pick the columns, the logo
//! layers, the name (template) layer, the head count and names per drop.

use crate::design::{BuildOptions, Design, build_with};
use crate::formats::{self, Format};
use crate::geom::BBox;
use crate::project::{Layer, Project, compose, text_shapes};
use crate::sheet;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

/// A spreadsheet as plain text cells (row 0 may be the header row).
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Table {
    pub source: String,
    pub raw: Vec<Vec<String>>,
}

impl Table {
    pub fn width(&self) -> usize {
        self.raw.iter().map(|r| r.len()).max().unwrap_or(0)
    }
    /// Column titles: the first row when it holds headers, else A, B, C…
    pub fn headers(&self, first_row_headers: bool) -> Vec<String> {
        (0..self.width())
            .map(|c| {
                let letter = col_letter(c);
                match self.raw.first().and_then(|r| r.get(c)).map(|v| v.trim()) {
                    Some(h) if first_row_headers && !h.is_empty() => format!("{h} ({letter})"),
                    _ => format!("Column {letter}"),
                }
            })
            .collect()
    }
    pub fn data_rows(&self, first_row_headers: bool) -> &[Vec<String>] {
        if first_row_headers && !self.raw.is_empty() {
            &self.raw[1..]
        } else {
            &self.raw[..]
        }
    }
}

pub fn col_letter(mut c: usize) -> String {
    let mut s = String::new();
    loop {
        s.insert(0, (b'A' + (c % 26) as u8) as char);
        if c < 26 {
            break;
        }
        c = c / 26 - 1;
    }
    s
}

/// Read .xlsx/.xlsm/.xls/.ods (first sheet with data) or .csv/.tsv/.txt.
pub fn read_table(path: &Path) -> Result<Table, String> {
    let ext = path
        .extension()
        .map(|e| e.to_string_lossy().to_ascii_lowercase())
        .unwrap_or_default();
    let source = path
        .file_name()
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_default();
    let raw = match ext.as_str() {
        "xlsx" | "xlsm" | "xlsb" | "xls" | "ods" => read_workbook(path)?,
        "csv" | "tsv" | "txt" => {
            let data = crate::vfs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
            let text = String::from_utf8_lossy(&data)
                .trim_start_matches('\u{feff}')
                .to_string();
            let delim = if ext == "tsv"
                || (text
                    .lines()
                    .next()
                    .map(|l| l.matches('\t').count() > l.matches(',').count())
                    .unwrap_or(false))
            {
                '\t'
            } else {
                ','
            };
            parse_csv(&text, delim)
        }
        _ => return Err(format!("{source}: use an Excel file (.xlsx) or a CSV")),
    };
    let raw: Vec<Vec<String>> = raw
        .into_iter()
        .filter(|r| r.iter().any(|c| !c.trim().is_empty()))
        .collect();
    if raw.is_empty() {
        return Err(format!("{source} has no data"));
    }
    Ok(Table { source, raw })
}

fn read_workbook(path: &Path) -> Result<Vec<Vec<String>>, String> {
    use calamine::{Data, Reader, open_workbook_auto_from_rs};
    let bytes = crate::vfs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let mut wb = open_workbook_auto_from_rs(std::io::Cursor::new(bytes))
        .map_err(|e| format!("{}: {e}", path.display()))?;
    for name in wb.sheet_names().to_owned() {
        let Ok(range) = wb.worksheet_range(&name) else {
            continue;
        };
        let rows: Vec<Vec<String>> = range
            .rows()
            .map(|r| {
                r.iter()
                    .map(|c| match c {
                        Data::Empty => String::new(),
                        Data::String(s) => s.clone(),
                        Data::Float(f) if f.fract() == 0.0 && f.abs() < 1e15 => {
                            format!("{}", *f as i64)
                        }
                        Data::Float(f) => format!("{f}"),
                        Data::Int(i) => i.to_string(),
                        Data::Bool(b) => b.to_string(),
                        other => other.to_string(),
                    })
                    .collect()
            })
            .collect();
        if rows.iter().any(|r| r.iter().any(|c| !c.trim().is_empty())) {
            return Ok(rows);
        }
    }
    Err(format!("{}: no sheet with data", path.display()))
}

/// CSV with quoted fields ("a, b" and "" escapes).
pub fn parse_csv(text: &str, delim: char) -> Vec<Vec<String>> {
    let mut rows = Vec::new();
    let mut row = Vec::new();
    let mut cell = String::new();
    let mut quoted = false;
    let mut chars = text.chars().peekable();
    while let Some(ch) = chars.next() {
        if quoted {
            if ch == '"' {
                if chars.peek() == Some(&'"') {
                    cell.push('"');
                    chars.next();
                } else {
                    quoted = false;
                }
            } else {
                cell.push(ch);
            }
        } else if ch == '"' {
            quoted = true;
        } else if ch == delim {
            row.push(std::mem::take(&mut cell));
        } else if ch == '\n' || ch == '\r' {
            if ch == '\r' && chars.peek() == Some(&'\n') {
                chars.next();
            }
            row.push(std::mem::take(&mut cell));
            rows.push(std::mem::take(&mut row));
        } else {
            cell.push(ch);
        }
    }
    if !cell.is_empty() || !row.is_empty() {
        row.push(cell);
        rows.push(row);
    }
    rows
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Join {
    #[default]
    Space,
    NewLine,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Case {
    #[default]
    AsTyped,
    Upper,
    Title,
}

/// What happens to a name wider than the limit.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Fit {
    /// Narrow the letters first (down to `min_condense`), then shrink the
    /// whole name: names keep their height as long as they can.
    #[default]
    Condense,
    /// Shrink the whole name, keeping its proportions.
    Shrink,
    /// Keep long names at full size and sew them in a run of their own
    /// (a bigger hoop, a different spot, or a second look before sewing).
    Separate,
}

/// The order names sew in.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Order {
    /// As they are in the sheet.
    #[default]
    AsListed,
    /// A→Z by the whole name.
    AToZ,
    /// A→Z by the last word (surname), then the rest.
    LastName,
}

/// Everything about a name-drop run. Saved inside the project.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct DropSetup {
    pub table: Option<Table>,
    pub first_row_headers: bool,
    /// Columns that make up each name, in order (e.g. First, Last).
    pub columns: Vec<usize>,
    pub join: Join,
    pub case: Case,
    /// Optional column with how many of each name to sew.
    pub qty_column: Option<usize>,
    pub skip_blank: bool,
    /// Layers sewn on every head before the names.
    pub logo_layers: Vec<u64>,
    /// The text layer whose font, size, colour and position every name uses.
    pub name_layer: Option<u64>,
    pub heads: usize,
    pub per_drop: usize,
    pub logo_every_drop: bool,
    /// Shrink names wider than this (mm), keeping their proportions.
    pub max_width_mm: Option<f64>,
    /// Hand fixes to individual names, by position in the sheet order.
    pub edits: BTreeMap<usize, String>,
    pub fit: Fit,
    /// Narrowest a name's letters may be squeezed before it is shrunk (0–1).
    pub min_condense: f64,
    pub order: Order,
    /// Column that sorts names into groups (garment, size, team…): each
    /// group sews together.
    pub group_column: Option<usize>,
    /// Start every group on a fresh drop so a drop never mixes groups.
    pub group_new_drop: bool,
    /// Head count per run (keyed by the group value), for runs that go on a
    /// different machine than the default head count.
    pub run_heads: BTreeMap<String, usize>,
    /// Centre every name on the name layer's spot, across and up-down.
    pub center: bool,
    /// Natural width (mm) of each name at the name layer's size, measured
    /// by `measure`; used to separate long names. Not saved.
    #[serde(skip)]
    pub widths: BTreeMap<String, f64>,
}

impl Default for DropSetup {
    fn default() -> Self {
        DropSetup {
            table: None,
            first_row_headers: true,
            columns: vec![],
            join: Join::Space,
            case: Case::AsTyped,
            qty_column: None,
            skip_blank: true,
            logo_layers: vec![],
            name_layer: None,
            heads: 6,
            per_drop: 6,
            logo_every_drop: true,
            max_width_mm: None,
            edits: BTreeMap::new(),
            fit: Fit::Condense,
            min_condense: 0.8,
            order: Order::AsListed,
            group_column: None,
            group_new_drop: true,
            run_heads: BTreeMap::new(),
            center: true,
            widths: BTreeMap::new(),
        }
    }
}

/// One run: names that sew together on one garment and one machine.
#[derive(Clone, Debug, Serialize)]
pub struct RunInfo {
    pub name: String,
    pub group: String,
    pub long: bool,
    pub names: usize,
    pub heads: usize,
    pub first_drop: usize,
    pub last_drop: usize,
}

/// One name in the run and where it sews.
#[derive(Clone, Debug, Serialize)]
pub struct Slot {
    /// Position in the run (sewing order).
    pub index: usize,
    /// Position in the sheet order (what hand fixes are keyed by).
    pub key: usize,
    /// Position inside its drop.
    pub pos: usize,
    /// Group value (from the group column), if grouping.
    pub group: String,
    /// The same name appears on another row too.
    pub duplicate: bool,
    pub text: String,
    /// Spreadsheet row it came from (1-based, as Excel numbers rows).
    pub row: usize,
    pub drop: usize,
    pub head: usize,
    /// Pass 2 = the second round on the same heads (when names per drop
    /// is more than the head count).
    pub pass: usize,
    pub edited: bool,
    /// Wider than the limit and kept at full size in a run of its own.
    pub long: bool,
    /// The run it sews in: its group, plus " · long names" for separated
    /// long names. Empty when there is one run.
    pub run: String,
    /// Head count of its run.
    pub heads: usize,
}

fn title_case(s: &str) -> String {
    s.split(' ')
        .map(|w| {
            let mut c = w.chars();
            match c.next() {
                Some(f) => f.to_uppercase().collect::<String>() + &c.as_str().to_lowercase(),
                None => String::new(),
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

impl DropSetup {
    /// The name list after columns, joining, case, blanks, quantities,
    /// fixes, order and grouping, with each name's drop, head and pass.
    pub fn names(&self) -> Vec<Slot> {
        let Some(t) = &self.table else { return vec![] };
        let per = self.per_drop.max(1);
        let heads = self.heads.max(1);
        let skip = if self.first_row_headers { 2 } else { 1 };
        let mut out = Vec::new();
        for (ri, r) in t.data_rows(self.first_row_headers).iter().enumerate() {
            let parts: Vec<String> = self
                .columns
                .iter()
                .filter_map(|c| r.get(*c))
                .map(|v| v.split_whitespace().collect::<Vec<_>>().join(" "))
                .filter(|v| !v.is_empty())
                .collect();
            let joined = parts.join(match self.join {
                Join::Space => " ",
                Join::NewLine => "\n",
            });
            let text = match self.case {
                Case::AsTyped => joined,
                Case::Upper => joined.to_uppercase(),
                Case::Title => joined
                    .lines()
                    .map(title_case)
                    .collect::<Vec<_>>()
                    .join("\n"),
            };
            if text.is_empty() && self.skip_blank {
                continue;
            }
            let qty = self
                .qty_column
                .and_then(|c| r.get(c))
                .and_then(|v| v.trim().parse::<f64>().ok())
                .map(|q| q.max(0.0).round() as usize)
                .unwrap_or(1);
            let group = self
                .group_column
                .and_then(|c| r.get(c))
                .map(|v| v.trim().to_string())
                .unwrap_or_default();
            for _ in 0..qty {
                out.push(Slot {
                    index: 0,
                    key: 0,
                    pos: 0,
                    group: group.clone(),
                    duplicate: false,
                    text: text.clone(),
                    row: ri + skip,
                    drop: 0,
                    head: 0,
                    pass: 0,
                    edited: false,
                    long: false,
                    run: String::new(),
                    heads: 0,
                });
            }
        }
        for (k, s) in out.iter_mut().enumerate() {
            s.key = k;
            if let Some(e) = self.edits.get(&k) {
                s.text = e.clone();
                s.edited = true;
            }
        }
        // the same name from different rows (quantities don't count)
        let norm = |t: &str| t.split_whitespace().collect::<Vec<_>>().join(" ").to_lowercase();
        let mut rows_by_name: BTreeMap<String, std::collections::BTreeSet<usize>> = BTreeMap::new();
        for s in &out {
            rows_by_name.entry(norm(&s.text)).or_default().insert(s.row);
        }
        for s in &mut out {
            s.duplicate = !s.text.trim().is_empty() && rows_by_name[&norm(&s.text)].len() > 1;
        }
        // long names: kept full size in a run of their own
        if let (Fit::Separate, Some(max)) = (self.fit, self.max_width_mm) {
            for s in &mut out {
                s.long = self.widths.get(&s.text).is_some_and(|w| *w > max + 1e-6);
            }
        }
        for s in &mut out {
            s.run = match (s.group.is_empty() || self.group_column.is_none(), s.long) {
                (true, false) => String::new(),
                (true, true) => "Long names".into(),
                (false, false) => s.group.clone(),
                (false, true) => format!("{} · long names", s.group),
            };
            s.heads = self.heads_for(&s.group);
        }
        // order: groups together (in the order they first appear), long
        // names after the rest of their group, then the chosen order inside
        // each; ties keep the sheet order
        let mut first_seen: Vec<String> = Vec::new();
        for s in &out {
            if !first_seen.contains(&s.group) {
                first_seen.push(s.group.clone());
            }
        }
        let last_word = |t: &str| {
            let w: Vec<&str> = t.split_whitespace().collect();
            match w.split_last() {
                Some((l, rest)) => format!("{} {}", l.to_lowercase(), rest.join(" ").to_lowercase()),
                None => String::new(),
            }
        };
        out.sort_by(|a, b| {
            let ga = first_seen.iter().position(|g| *g == a.group);
            let gb = first_seen.iter().position(|g| *g == b.group);
            ga.cmp(&gb)
                .then(a.long.cmp(&b.long))
                .then_with(|| match self.order {
                    Order::AsListed => std::cmp::Ordering::Equal,
                    Order::AToZ => norm(&a.text).cmp(&norm(&b.text)),
                    Order::LastName => last_word(&a.text).cmp(&last_word(&b.text)),
                })
                .then(a.key.cmp(&b.key))
        });
        // passes per drop (names per drop ÷ heads), so a run on another
        // machine keeps the same number of rounds
        let passes = per.div_ceil(heads).max(1);
        let mut drop = 0;
        let mut pos = 0;
        let mut last_run: Option<String> = None;
        let mut last_group: Option<String> = None;
        for (k, s) in out.iter_mut().enumerate() {
            let h = s.heads.max(1);
            let run_per = if self.run_heads.contains_key(&s.group) { h * passes } else { per };
            let new_group = last_group.as_ref().is_some_and(|g| *g != s.group);
            let new_run = last_run.as_ref().is_some_and(|r| *r != s.run);
            let split = new_run && (s.long || last_run.as_ref().is_some_and(|r| r.ends_with("long names")) || (new_group && self.group_column.is_some() && self.group_new_drop));
            if pos > 0 && (pos >= run_per || split) {
                drop += 1;
                pos = 0;
            }
            last_run = Some(s.run.clone());
            last_group = Some(s.group.clone());
            s.index = k;
            s.pos = pos;
            s.drop = drop;
            s.head = pos % h + 1;
            s.pass = pos / h + 1;
            pos += 1;
        }
        out
    }

    /// Head count for a group's run.
    pub fn heads_for(&self, group: &str) -> usize {
        self.run_heads.get(group).copied().unwrap_or(self.heads).max(1)
    }

    /// Measure every name's natural width at the name layer's size, so long
    /// names can be told apart. Cheap to call again: known names are kept.
    pub fn measure(&mut self, layers: &[Layer], opt: &usvg::Options) {
        let Some(template) = self.name_layer.and_then(|id| layers.iter().find(|l| l.id == id)) else {
            return;
        };
        let Some(spec0) = template.text.clone() else { return };
        // a different font, size or spacing invalidates every width
        let sig = format!("\u{0}{}|{}|{}|{}|{}|{}", spec0.font, spec0.height_mm, spec0.letter_spacing, spec0.word_spacing, template.sx, template.sy);
        if !self.widths.contains_key(&sig) {
            self.widths.clear();
            self.widths.insert(sig, 0.0);
        }
        let texts: Vec<String> = {
            let saved = self.fit;
            self.fit = Fit::Condense; // plain list, no separation needed here
            let v = self.names().into_iter().map(|s| s.text).collect();
            self.fit = saved;
            v
        };
        for t in texts {
            if self.widths.contains_key(&t) {
                continue;
            }
            let mut l = template.clone();
            let mut spec = spec0.clone();
            spec.text = t.clone();
            if let Ok(shapes) = text_shapes(opt, &spec) {
                l.shapes = shapes;
                self.widths.insert(t, layer_width(&l));
            }
        }
    }

    /// The runs in sewing order, with their size.
    pub fn runs(&self, slots: &[Slot]) -> Vec<RunInfo> {
        let mut out: Vec<RunInfo> = Vec::new();
        for s in slots {
            match out.last_mut() {
                Some(r) if r.name == s.run => {
                    r.names += 1;
                    r.last_drop = s.drop;
                }
                _ => out.push(RunInfo {
                    name: s.run.clone(),
                    group: s.group.clone(),
                    long: s.long,
                    names: 1,
                    heads: s.heads,
                    first_drop: s.drop,
                    last_drop: s.drop,
                }),
            }
        }
        out
    }

    /// The run in plain words, for the panel and the run sheet.
    pub fn summary(&self, slots: &[Slot]) -> Vec<String> {
        let runs = self.runs(slots);
        let mut v = Vec::new();
        if slots.is_empty() {
            return v;
        }
        let drops = slots.last().map(|s| s.drop + 1).unwrap_or(0);
        v.push(format!(
            "{} name{} · {} run{} · {} drop file{}",
            slots.len(),
            if slots.len() == 1 { "" } else { "s" },
            runs.len(),
            if runs.len() == 1 { "" } else { "s" },
            drops,
            if drops == 1 { "" } else { "s" }
        ));
        for r in &runs {
            let n = r.last_drop - r.first_drop + 1;
            v.push(format!(
                "{}: {} name{} on a {}-head machine → {} drop{}",
                if r.name.is_empty() { "All names".to_string() } else { r.name.clone() },
                r.names,
                if r.names == 1 { "" } else { "s" },
                r.heads,
                n,
                if n == 1 { "" } else { "s" }
            ));
        }
        let long: Vec<&RunInfo> = runs.iter().filter(|r| r.long).collect();
        if !long.is_empty() {
            let n: usize = long.iter().map(|r| r.names).sum();
            let max = self.max_width_mm.unwrap_or(0.0) / 25.4;
            if long.len() > 1 {
                let groups: Vec<String> = long.iter().map(|r| if r.group.is_empty() { "(blank)".into() } else { r.group.clone() }).collect();
                v.push(format!(
                    "{n} long names (wider than {max:.2} in) are on different garments ({}), so they need {} separate runs: they can't share one machine run.",
                    groups.join(", "),
                    long.len()
                ));
            } else {
                v.push(format!(
                    "{n} long name{} (wider than {max:.2} in) kept full size in {} run of {}.",
                    if n == 1 { "" } else { "s" },
                    if n == 1 { "a" } else { "one" },
                    if n == 1 { "its own" } else { "their own" }
                ));
            }
        }
        v
    }

    pub fn drop_count(&self) -> usize {
        // (with long names separated, call `measure` first)
        self.names().last().map(|s| s.drop + 1).unwrap_or(0)
    }

    /// What's missing before drops can be made, in plain words.
    pub fn problem(&self, layers: &[Layer]) -> Option<String> {
        if self.table.is_none() {
            return Some("Load an Excel or CSV file with the names".into());
        }
        if self.columns.is_empty() {
            return Some("Pick the column(s) that hold the names".into());
        }
        match self
            .name_layer
            .and_then(|id| layers.iter().find(|l| l.id == id))
        {
            None => {
                return Some("Pick the name layer (a text layer; add one with Add text)".into());
            }
            Some(l) if l.text.is_none() => {
                return Some("The name layer must be a text layer".into());
            }
            _ => {}
        }
        if self.names().is_empty() {
            return Some("No names found in the chosen columns".into());
        }
        None
    }
}

/// Layers for one drop: logo layers, then each name on its own stop.
/// Returns the layers and how many of them are logo layers.
pub fn drop_layers(
    project: &Project,
    opt: &usvg::Options,
    drop: usize,
) -> Result<(Vec<Layer>, usize, Vec<Slot>), String> {
    let mut measured = project.drops.clone();
    measured.measure(&project.layers, opt);
    let s = &measured;
    if let Some(p) = s.problem(&project.layers) {
        return Err(p);
    }
    let slots: Vec<Slot> = s.names().into_iter().filter(|n| n.drop == drop).collect();
    if slots.is_empty() {
        return Err(format!("There is no drop {}", drop + 1));
    }
    let template = project
        .layers
        .iter()
        .find(|l| Some(l.id) == s.name_layer)
        .unwrap();
    let mut layers: Vec<Layer> = Vec::new();
    if drop == 0 || s.logo_every_drop {
        for l in &project.layers {
            if s.logo_layers.contains(&l.id) && l.id != template.id {
                let mut l = l.clone();
                l.visible = true;
                layers.push(l);
            }
        }
    }
    let n_logo = layers.len();
    let mut next_id = project.layers.iter().map(|l| l.id).max().unwrap_or(0) + 1;
    for slot in &slots {
        let mut l = template.clone();
        l.id = next_id;
        next_id += 1;
        l.link = None;
        l.visible = true;
        let mut spec = l.text.clone().unwrap();
        spec.text = slot.text.clone();
        l.shapes = text_shapes(opt, &spec)?;
        l.text = Some(spec);
        l.opts.stop = Some(true); // every name gets its own stop
        l.opts.overlay = true; // names never cut holes in the logo or each other
        if !slot.long {
            fit_name(&mut l, s);
        }
        if s.center {
            center_on(&mut l, template);
        }
        let pass = if slot.pass > 1 {
            format!(", pass {}", slot.pass)
        } else {
            String::new()
        };
        l.name = format!(
            "Name {}: {} · head {}{}",
            slot.index + 1,
            slot.text.replace('\n', " / "),
            slot.head,
            pass
        );
        layers.push(l);
    }
    Ok((layers, n_logo, slots))
}

/// Move a name so its middle sits on the middle of the name layer's spot.
pub fn center_on(l: &mut Layer, template: &Layer) {
    let (a, b) = (l.bbox(), template.bbox());
    if a.is_valid() && b.is_valid() {
        let d = b.center().sub(a.center());
        l.offset = l.offset.add(d);
    }
}

/// How a name came out after fitting it to the width limit.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize)]
pub struct FitInfo {
    pub width_mm: f64,
    /// Capital-letter height after fitting (mm).
    pub height_mm: f64,
    /// Letter width and height as a share of the template's (1 = untouched).
    pub sx: f64,
    pub sy: f64,
}

/// Fit a laid-out name layer into the width limit; returns what was done.
pub fn fit_name(l: &mut Layer, s: &DropSetup) -> FitInfo {
    let cap = l.text.as_ref().map(|t| t.height_mm).unwrap_or(0.0);
    let (sx0, sy0) = (l.sx, l.sy);
    if let Some(max) = s.max_width_mm {
        let w = layer_width(l);
        if w > max && w > 0.0 {
            let k = max / w;
            match s.fit {
                Fit::Shrink | Fit::Separate => {
                    l.sx *= k;
                    l.sy *= k;
                }
                Fit::Condense => {
                    let floor = s.min_condense.clamp(0.5, 1.0);
                    if k >= floor {
                        l.sx *= k;
                    } else {
                        l.sx *= floor;
                        let rest = k / floor;
                        l.sx *= rest;
                        l.sy *= rest;
                    }
                }
            }
        }
    }
    FitInfo {
        width_mm: layer_width(l),
        height_mm: cap * l.sy.abs(),
        sx: if sx0 != 0.0 { l.sx / sx0 } else { 1.0 },
        sy: if sy0 != 0.0 { l.sy / sy0 } else { 1.0 },
    }
}

/// Fit report for every name (sheet order kept in `Slot::index`), so the
/// list can flag names that get narrowed, shrunk or end up too small.
pub fn fit_report(project: &Project, opt: &usvg::Options) -> Vec<(usize, FitInfo)> {
    let mut measured = project.drops.clone();
    measured.measure(&project.layers, opt);
    let s = &measured;
    let Some(template) = s.name_layer.and_then(|id| project.layers.iter().find(|l| l.id == id)) else {
        return vec![];
    };
    let Some(spec0) = template.text.clone() else { return vec![] };
    let mut cache: BTreeMap<String, FitInfo> = BTreeMap::new();
    let mut out = Vec::new();
    for slot in s.names() {
        let info = match cache.get(&slot.text) {
            Some(i) if !slot.long => *i,
            _ => {
                let mut l = template.clone();
                let mut spec = spec0.clone();
                spec.text = slot.text.clone();
                let Ok(shapes) = text_shapes(opt, &spec) else { continue };
                l.shapes = shapes;
                l.text = Some(spec);
                if slot.long {
                    FitInfo { width_mm: layer_width(&l), height_mm: spec0.height_mm * l.sy.abs(), sx: 1.0, sy: 1.0 }
                } else {
                    let i = fit_name(&mut l, s);
                    cache.insert(slot.text.clone(), i);
                    i
                }
            }
        };
        out.push((slot.index, info));
    }
    out
}

/// Build one drop's design.
pub fn build_drop(
    project: &Project,
    opt: &usvg::Options,
    drop: usize,
) -> Result<(Design, usize, Vec<Slot>), String> {
    let (layers, n_logo, slots) = drop_layers(project, opt, drop)?;
    let (art, chart) = compose(&layers, &project.chart);
    let name = format!("{}-drop{}", project.name, drop + 1);
    let mut d = build_with(
        &name,
        &art,
        &chart,
        &project.recipe,
        project.profile,
        BuildOptions {
            keep_order: true,
            auto_stops: project.auto_stops,
        },
    )?;
    d.warnings = merge_name_warnings(std::mem::take(&mut d.warnings));
    Ok((d, n_logo, slots))
}

/// Every name in a drop usually trips the same thin-stroke check: say it
/// once for all of them, with the thinnest stroke.
fn merge_name_warnings(w: Vec<String>) -> Vec<String> {
    let key = "strokes as thin as ";
    let thin: Vec<(f64, String)> = w
        .iter()
        .filter(|m| m.starts_with("Name ") && m.contains(key))
        .filter_map(|m| {
            let rest = &m[m.find(key)? + key.len()..];
            let v: f64 = rest.split_whitespace().next()?.parse().ok()?;
            Some((v, rest.to_string()))
        })
        .collect();
    if thin.len() < 2 {
        return w;
    }
    let (_, worst) = thin.iter().cloned().fold((f64::MAX, String::new()), |a, b| if b.0 < a.0 { b } else { a });
    let mut out: Vec<String> = w
        .into_iter()
        .filter(|m| !(m.starts_with("Name ") && m.contains(key)))
        .collect();
    out.insert(0, format!("{} names have strokes as thin as {worst}", thin.len()));
    out
}

/// Stop-by-stop instructions for the operator: what sews and which heads run.
pub fn stop_plan(
    d: &Design,
    n_logo: usize,
    slots: &[Slot],
) -> Vec<(usize, String, String, String)> {
    let mut rows = Vec::new();
    for (si, st) in d.stops.iter().enumerate() {
        let layers: Vec<usize> = d
            .objects
            .iter()
            .filter(|o| o.stop == si)
            .map(|o| o.layer)
            .collect();
        let what;
        let heads;
        if layers.iter().all(|l| *l < n_logo) {
            what = "Logo".to_string();
            heads = "All heads".to_string();
        } else if let Some(l) = layers.iter().find(|l| **l >= n_logo) {
            let slot = &slots[*l - n_logo];
            what = format!(
                "Name {}: {}",
                slot.index + 1,
                slot.text.replace('\n', " / ")
            );
            heads = if slot.pass > 1 {
                format!("Head {} only (pass {})", slot.head, slot.pass)
            } else {
                format!("Head {} only", slot.head)
            };
        } else {
            what = "—".into();
            heads = "—".into();
        }
        rows.push((
            si + 1,
            format!("{} {}", st.thread.code, st.thread.name),
            what,
            heads,
        ));
    }
    rows
}

pub struct DropExport {
    pub files: Vec<PathBuf>,
    pub sheet: PathBuf,
}

/// Write every drop: machine files, an operator sheet per drop, and one
/// printable run sheet (plus CSV) listing every stop, head and name.
pub fn export_drops(
    project: &Project,
    opt: &usvg::Options,
    dir: &Path,
    fmts: &[Format],
    generated: &str,
) -> Result<DropExport, String> {
    crate::vfs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    let mut setup = project.drops.clone();
    setup.measure(&project.layers, opt);
    let all = setup.names();
    let runs = setup.runs(&all);
    let n = all.last().map(|s| s.drop + 1).unwrap_or(0);
    let mut files = Vec::new();
    let mut last_run: Option<String> = None;
    let mut html_drops = String::new();
    let mut csv = String::from("drop,file,stop,thread,sews,heads,spreadsheet_row\n");
    for drop in 0..n {
        let (mut d, n_logo, slots) = build_drop(project, opt, drop)?;
        let run = slots.first().map(|s| s.run.clone()).unwrap_or_default();
        let info = runs.iter().find(|r| r.name == run && (r.first_drop..=r.last_drop).contains(&drop));
        let (k, of) = info.map(|r| (drop - r.first_drop + 1, r.last_drop - r.first_drop + 1)).unwrap_or((drop + 1, n));
        if runs.len() > 1 {
            d.name = format!("{}-{}-drop{k}", project.name, slug(&run));
        }
        let base = &d.name.clone();
        if last_run.as_ref() != Some(&run) {
            if let Some(r) = info {
                html_drops.push_str(&format!(
                    "<h2 class='run'>{} <span>{} names · {}-head machine · {} drop{}</span></h2>",
                    esc(if r.name.is_empty() { "All names" } else { &r.name }),
                    r.names,
                    r.heads,
                    of,
                    if of == 1 { "" } else { "s" }
                ));
            }
            last_run = Some(run.clone());
        }
        for f in fmts {
            let p = dir.join(format!("{base}.{}", f.ext()));
            crate::vfs::write(&p, formats::write(&d, *f))
                .map_err(|e| format!("{}: {e}", p.display()))?;
            files.push(p);
        }
        let mut job = project.job.clone();
        let names: Vec<String> = slots
            .iter()
            .map(|s| format!("{} → head {}", s.text.replace('\n', " / "), s.head))
            .collect();
        job.notes = format!("Name drop {} of {}. {}", drop + 1, n, names.join("; "));
        let sheet_path = dir.join(format!("{base}.sheet.html"));
        crate::vfs::write(&sheet_path, sheet::operator_sheet(&d, &job, generated))
            .map_err(|e| format!("{}: {e}", sheet_path.display()))?;
        let pdf = crate::pdfsheet::operator_sheet_pdf(&d, &job, generated, job.sequence_page)?;
        let pdf_path = dir.join(format!("{base}.sheet.pdf"));
        crate::vfs::write(&pdf_path, &pdf.bytes).map_err(|e| format!("{}: {e}", pdf_path.display()))?;
        let file = format!("{base}.{}", fmts.first().map(|f| f.ext()).unwrap_or("dst"));
        let plan = stop_plan(&d, n_logo, &slots);
        let mut rows = String::new();
        for (stop, thread, what, heads) in &plan {
            let row = slots
                .iter()
                .find(|s| what.starts_with(&format!("Name {}:", s.index + 1)))
                .map(|s| s.row.to_string())
                .unwrap_or_default();
            rows.push_str(&format!(
                "<tr><td class='n'>{stop}</td><td>{}</td><td><b>{}</b></td><td>{}</td><td class='n'>{row}</td></tr>",
                esc(thread), esc(what), esc(heads)
            ));
            csv.push_str(&format!(
                "{},{},{},{},{},{},{}\n",
                drop + 1,
                file,
                stop,
                csv_cell(thread),
                csv_cell(what),
                csv_cell(heads),
                row
            ));
        }
        let label = if run.is_empty() { String::new() } else { format!(" · {}", esc(&run)) };
        html_drops.push_str(&format!(
            "<section><h2>Drop {k} of {of}{label} <span>{} · {} names · {} stitches · ~{:.0} min</span></h2>\
             <table><thead><tr><th class='n'>Stop</th><th>Thread</th><th>Sews</th><th>Heads running</th><th class='n'>Sheet row</th></tr></thead><tbody>{rows}</tbody></table></section>",
            esc(&file), slots.len(), d.stats.stitches, d.stats.run_minutes
        ));
    }
    let summary: String = setup.summary(&all).iter().map(|l| format!("<li>{}</li>", esc(l))).collect();
    let job = &project.job;
    let title = if job.job.is_empty() {
        project.name.clone()
    } else {
        format!("Job {} · {}", job.job, project.name)
    };
    let src = project
        .drops
        .table
        .as_ref()
        .map(|t| t.source.clone())
        .unwrap_or_default();
    let html = format!(
        "<!doctype html><html><head><meta charset='utf-8'><meta name='viewport' content='width=device-width, initial-scale=1'><title>{} · Name drops</title>{DROP_CSS}</head><body><main>\
         <header><div><p class='eyebrow'>Name drop run sheet</p><h1>{}</h1></div><button onclick='window.print()'>Print</button></header>\
         <p class='meta'>{} names from {} · {} drop file(s){}</p>\
         <ul class='sum'>{summary}</ul>\
         <p class='how'>At each <b>name</b> stop, turn on <b>only</b> the head listed, then start. Logo stops run on all heads.</p>\
         {html_drops}<footer>Generated {generated} by StitchForge</footer></main></body></html>",
        esc(&title),
        esc(&title),
        all.len(),
        esc(&src),
        n,
        if project.drops.logo_every_drop {
            " · logo in every drop"
        } else {
            " · logo in drop 1 only"
        }
    );
    let sheet = dir.join(format!("{}-name-drops.html", project.name));
    crate::vfs::write(&sheet, html).map_err(|e| format!("{}: {e}", sheet.display()))?;
    let csv_path = dir.join(format!("{}-name-drops.csv", project.name));
    crate::vfs::write(&csv_path, csv).map_err(|e| format!("{}: {e}", csv_path.display()))?;
    Ok(DropExport { files, sheet })
}

/// A run name as part of a file name.
fn slug(s: &str) -> String {
    let t: String = s
        .to_lowercase()
        .chars()
        .map(|c| if c.is_alphanumeric() { c } else { '-' })
        .collect();
    let t = t.split('-').filter(|p| !p.is_empty()).collect::<Vec<_>>().join("-");
    if t.is_empty() { "names".into() } else { t }
}

fn esc(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

fn csv_cell(s: &str) -> String {
    if s.contains(',') || s.contains('"') {
        format!("\"{}\"", s.replace('"', "\"\""))
    } else {
        s.to_string()
    }
}

/// Width (mm) of a laid-out layer, for "this name will be shrunk" warnings.
pub fn layer_width(l: &Layer) -> f64 {
    let b: BBox = l.bbox();
    if b.is_valid() { b.width() } else { 0.0 }
}

const DROP_CSS: &str = r#"<style>
*{box-sizing:border-box}body{margin:0;background:#efede8;color:#1d1d1b;font:14px/1.45 -apple-system,"Segoe UI",Roboto,Helvetica,Arial,sans-serif}
main{max-width:860px;margin:24px auto;background:#fff;padding:28px 32px;border-radius:10px}
header{display:flex;justify-content:space-between;align-items:flex-start;border-bottom:2px solid #1d1d1b;padding-bottom:10px}
.eyebrow{margin:0;font-size:11px;letter-spacing:.08em;text-transform:uppercase;color:#6b6a65}h1{margin:2px 0 0;font-size:22px}
button{font:inherit;padding:8px 16px;border:1px solid #1d1d1b;background:#1d1d1b;color:#fff;border-radius:6px;cursor:pointer}
.meta{color:#6b6a65;margin:12px 0 4px}.how{background:#fff6e5;border-left:4px solid #9a5b00;padding:8px 12px;border-radius:4px}
h2{font-size:16px;margin:22px 0 8px}h2.run{font-size:20px;margin-top:30px;padding-top:12px;border-top:2px solid #1d1d1b}.sum{margin:6px 0 10px;padding-left:20px}.sum li{margin:2px 0}h2 span{font-weight:400;color:#6b6a65;font-size:13px;margin-left:8px}
table{width:100%;border-collapse:collapse}th{font-size:11px;text-align:left;color:#6b6a65;border-bottom:1.5px solid #1d1d1b;padding:6px 8px}
td{padding:6px 8px;border-bottom:1px solid #d9d6cf}.n{text-align:right;font-variant-numeric:tabular-nums}
section{break-inside:avoid}footer{margin-top:22px;font-size:11px;color:#6b6a65;border-top:1px solid #d9d6cf;padding-top:8px}
@media (max-width:640px){main{margin:0;padding:16px;border-radius:0}}
@media print{body{background:#fff}main{margin:0;max-width:none;padding:0}button{display:none}}
</style>"#;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::project::TextSpec;

    fn setup_with(names: &[&str], heads: usize, per: usize) -> DropSetup {
        let mut raw = vec![vec![
            "First".to_string(),
            "Last".to_string(),
            "Qty".to_string(),
        ]];
        for n in names {
            let mut p = n.split(' ');
            raw.push(vec![
                p.next().unwrap_or("").into(),
                p.next().unwrap_or("").into(),
                "1".into(),
            ]);
        }
        DropSetup {
            table: Some(Table {
                source: "t.csv".into(),
                raw,
            }),
            columns: vec![0, 1],
            heads,
            per_drop: per,
            ..Default::default()
        }
    }

    #[test]
    fn csv_quotes_and_commas() {
        let rows = parse_csv(
            "Name,Note\n\"Smith, Jr\",\"said \"\"hi\"\"\"\r\nLee,x\n",
            ',',
        );
        assert_eq!(rows[1], vec!["Smith, Jr", "said \"hi\""]);
        assert_eq!(rows[2], vec!["Lee", "x"]);
    }

    #[test]
    fn heads_and_passes() {
        let s = setup_with(
            &[
                "A a", "B b", "C c", "D d", "E e", "F f", "G g", "H h", "I i",
            ],
            4,
            8,
        );
        let n = s.names();
        assert_eq!(n.len(), 9);
        assert_eq!((n[0].drop, n[0].head, n[0].pass), (0, 1, 1));
        assert_eq!((n[5].drop, n[5].head, n[5].pass), (0, 2, 2)); // 6th name: 2nd pass on head 2
        assert_eq!((n[8].drop, n[8].head, n[8].pass), (1, 1, 1));
        assert_eq!(n[0].row, 2);
        assert_eq!(s.drop_count(), 2);
    }

    #[test]
    fn case_quantity_blank_and_edits() {
        let mut s = setup_with(&["ann lee", "", "bo diaz"], 6, 6);
        s.case = Case::Upper;
        s.qty_column = Some(2);
        if let Some(t) = &mut s.table {
            t.raw[3][2] = "2".into();
        }
        s.edits.insert(0, "ANNE LEE".into());
        let n: Vec<String> = s.names().into_iter().map(|x| x.text).collect();
        assert_eq!(n, vec!["ANNE LEE", "BO DIAZ", "BO DIAZ"]);
    }

    #[test]
    fn drop_has_logo_then_a_stop_per_name() {
        let (opt, _) = crate::import::font_options(None).unwrap();
        let logo_art =
            crate::import::load_svg_str(include_str!("../examples/left-chest-logo.svg"), &opt)
                .unwrap();
        let logo = Layer::new(
            1,
            "Logo".into(),
            logo_art
                .shapes
                .into_iter()
                .filter(|s| s.group <= 2)
                .collect(),
            false,
        );
        let spec = TextSpec {
            text: "Name".into(),
            font: "DejaVu Sans".into(),
            height_mm: 8.0,
            rgb: [20, 20, 20],
            ..Default::default()
        };
        let mut name = Layer::new(2, "Name".into(), text_shapes(&opt, &spec).unwrap(), false);
        name.origin = crate::geom::Pt::new(0.0, 0.0);
        name.offset = crate::geom::Pt::new(40.0, 120.0);
        name.text = Some(spec);
        let mut p = Project::new("team", vec![logo, name]);
        p.drops = setup_with(&["Ann Lee", "Bo Diaz", "Cy Ng"], 2, 4);
        p.drops.logo_layers = vec![1];
        p.drops.name_layer = Some(2);
        p.drops.case = Case::Upper;
        let (d, n_logo, slots) = build_drop(&p, &opt, 0).unwrap();
        assert_eq!(n_logo, 1);
        assert_eq!(slots.len(), 3);
        let plan = stop_plan(&d, n_logo, &slots);
        let names: Vec<&(usize, String, String, String)> =
            plan.iter().filter(|r| r.2.starts_with("Name")).collect();
        assert_eq!(names.len(), 3, "{plan:?}");
        assert_eq!(names[2].3, "Head 1 only (pass 2)");
        assert!(plan[0].3 == "All heads");
        // same capital height for every name (no descenders in upper case)
        let (layers, _, _) = drop_layers(&p, &opt, 0).unwrap();
        let hs: Vec<f64> = layers[1..].iter().map(|l| l.bbox().height()).collect();
        assert!(hs.iter().all(|h| (*h - 8.0).abs() < 0.6), "{hs:?}");
    }

    #[test]
    fn order_groups_and_duplicates() {
        let mut s = setup_with(&["Cy Ng", "Ann Zed", "Bo Diaz", "Ann Zed", "Di Ames"], 2, 4);
        s.order = Order::LastName;
        let t: Vec<String> = s.names().into_iter().map(|x| x.text).collect();
        assert_eq!(t, vec!["Di Ames", "Bo Diaz", "Cy Ng", "Ann Zed", "Ann Zed"]);
        assert!(s.names().iter().filter(|x| x.duplicate).count() == 2);
        // group by a column: each group starts a new drop
        if let Some(tb) = &mut s.table {
            tb.raw[0].push("Size".into());
            for (i, sz) in ["S", "L", "S", "L", "S"].iter().enumerate() {
                tb.raw[i + 1].push(sz.to_string());
            }
        }
        s.order = Order::AsListed;
        s.group_column = Some(3);
        let n = s.names();
        let g: Vec<(&str, usize, usize)> = n.iter().map(|x| (x.group.as_str(), x.drop, x.head)).collect();
        assert_eq!(g, vec![("S", 0, 1), ("S", 0, 2), ("S", 0, 1), ("L", 1, 1), ("L", 1, 2)]);
        assert_eq!(s.drop_count(), 2);
        // a fix follows its name even when the order changes
        s.edits.insert(1, "ANN ZED".into());
        s.order = Order::AToZ;
        assert!(s.names().iter().any(|x| x.text == "ANN ZED" && x.key == 1));
    }

    #[test]
    fn long_names_condense_before_shrinking() {
        let (opt, _) = crate::import::font_options(None).unwrap();
        let spec = TextSpec { text: "Name".into(), font: "DejaVu Sans".into(), height_mm: 8.0, rgb: [0, 0, 0], ..Default::default() };
        let mut name = Layer::new(2, "Name".into(), text_shapes(&opt, &spec).unwrap(), false);
        name.text = Some(spec);
        let mut p = Project::new("team", vec![name]);
        p.drops = setup_with(&["Al Bo", "Maximiliana Featherstonehaugh"], 2, 2);
        p.drops.name_layer = Some(2);
        let w_short = {
            let r = fit_report(&p, &opt);
            r[0].1.width_mm
        };
        p.drops.max_width_mm = Some(w_short * 2.0);
        let r = fit_report(&p, &opt);
        assert_eq!(r[0].1.sx, 1.0, "short name untouched");
        let long = r[1].1;
        assert!((long.width_mm - w_short * 2.0).abs() < 0.5, "{long:?}");
        assert!((long.sx / long.sy - 0.8).abs() < 1e-6, "{long:?}");
        assert!(long.sy < 1.0, "very long: narrowed to 80% then shrunk");
        p.drops.fit = Fit::Shrink;
        let r = fit_report(&p, &opt);
        assert!((r[1].1.sx - r[1].1.sy).abs() < 1e-9);
    }

    #[test]
    fn runs_by_garment_with_their_own_heads_and_long_names_apart() {
        let (opt, _) = crate::import::font_options(None).unwrap();
        let spec = TextSpec { text: "Name".into(), font: "DejaVu Sans".into(), height_mm: 8.0, rgb: [0, 0, 0], ..Default::default() };
        let mut name = Layer::new(2, "Name".into(), text_shapes(&opt, &spec).unwrap(), false);
        name.text = Some(spec);
        let mut p = Project::new("team", vec![name]);
        // 7 dark (one long), 5 light (one long)
        let mut raw = vec![vec!["Name".to_string(), "Garment".to_string()]];
        for n in ["Al", "Bo", "Cy", "Di", "Ed", "Flo", "Maximiliana Featherstonehaugh"] {
            raw.push(vec![n.into(), "Dark".into()]);
        }
        for n in ["Gus", "Hal", "Bartholomew Wolfeschlegelstein", "Ivy", "Jo"] {
            raw.push(vec![n.into(), "Light".into()]);
        }
        p.drops = DropSetup {
            table: Some(Table { source: "t.csv".into(), raw }),
            columns: vec![0],
            group_column: Some(1),
            heads: 6,
            per_drop: 6,
            name_layer: Some(2),
            max_width_mm: Some(40.0),
            fit: Fit::Separate,
            ..Default::default()
        };
        p.drops.run_heads.insert("Light".into(), 4);
        p.drops.measure(&p.layers, &opt);
        let slots = p.drops.names();
        let runs = p.drops.runs(&slots);
        let names: Vec<(&str, usize, usize)> = runs.iter().map(|r| (r.name.as_str(), r.names, r.heads)).collect();
        assert_eq!(names, vec![("Dark", 6, 6), ("Dark · long names", 1, 6), ("Light", 4, 4), ("Light · long names", 1, 4)]);
        // each run starts its own drop; the light run uses 4 heads
        assert_eq!(slots.iter().map(|s| s.drop).max(), Some(3));
        assert!(slots.iter().filter(|s| s.run == "Light").all(|s| s.head <= 4));
        let sum = p.drops.summary(&slots).join("\n");
        assert!(sum.contains("2 separate runs"), "{sum}");
        // long names keep full size; others are fitted
        let r = fit_report(&p, &opt);
        let long = slots.iter().find(|s| s.long).unwrap().index;
        assert_eq!(r.iter().find(|x| x.0 == long).unwrap().1.sx, 1.0);
        // names are centred on the name layer's spot
        let (layers, n_logo, _) = drop_layers(&p, &opt, 0).unwrap();
        let c0 = p.layers[0].bbox().center();
        for l in &layers[n_logo..] {
            let c = l.bbox().center();
            assert!((c.x - c0.x).abs() < 0.01 && (c.y - c0.y).abs() < 0.01, "{} off centre", l.name);
        }
    }

    #[test]
    fn identical_names_sew_identically() {
        // Names share one spot; none may cut holes in another.
        let (opt, _) = crate::import::font_options(None).unwrap();
        let spec = TextSpec {
            text: "Name".into(),
            font: "DejaVu Sans".into(),
            height_mm: 8.0,
            rgb: [20, 20, 20],
            ..Default::default()
        };
        let mut name = Layer::new(2, "Name".into(), text_shapes(&opt, &spec).unwrap(), false);
        name.origin = crate::geom::Pt::new(0.0, 0.0);
        name.text = Some(spec);
        let mut p = Project::new("team", vec![name]);
        p.drops = setup_with(&["SAM LEE", "SAM LEE", "SAM LEE"], 3, 3);
        p.drops.name_layer = Some(2);
        let (d, _, _) = build_drop(&p, &opt, 0).unwrap();
        let per_layer: Vec<usize> = (0..3)
            .map(|l| {
                d.objects
                    .iter()
                    .filter(|o| o.layer == l)
                    .map(|o| o.stitches)
                    .sum()
            })
            .collect();
        assert!(
            per_layer
                .iter()
                .all(|c| (*c as i64 - per_layer[2] as i64).abs() < 20),
            "{per_layer:?}"
        );
    }
}
