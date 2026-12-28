//! StitchForge — clean-room embroidery engine (v0.1, Phase 1 core).
//!
//! Built only from the StitchForge spec, public format documentation and
//! general embroidery practice. No competitor code, files or UI were used.

use clap::{Args, Parser, Subcommand};
use std::path::PathBuf;
use stitchforge::settings::Profile;
use stitchforge::{design, export, import, settings, sheet, thread};

#[derive(Parser)]
#[command(
    name = "stitchforge",
    version,
    about = "Vector art and any-font text to machine-ready embroidery, with operator spec sheets"
)]
struct Cli {
    #[command(subcommand)]
    cmd: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Catalogue a folder of stitch files (and subfolders): thumbnails,
    /// sizes, stitch counts and colours, a searchable HTML contact sheet and
    /// a CSV. Rescans only read changed files. EMB files are listed and
    /// matched to a stitch copy with the same name, but not read.
    Library {
        /// The folder holding the designs
        folder: PathBuf,
    },
    /// Convert artwork to stitches: SVG, PDF/AI, or a picture (PNG/JPG, auto-traced)
    Convert {
        /// Input file (SVG, PDF, AI, PNG, JPG…)
        input: PathBuf,
        #[command(flatten)]
        out: OutputArgs,
    },
    /// Trace a picture colour by colour, in the sew order and fidelity of a plan file
    Plan {
        /// Picture (PNG, JPG)
        input: PathBuf,
        /// Plan JSON: colours with name, rgb, order, stitch and fidelity
        #[arg(long)]
        plan: PathBuf,
        /// Width the picture will sew at, inches
        #[arg(long, default_value_t = 4.0)]
        width_in: f64,
        /// Output SVG (a preview PNG is written next to it)
        #[arg(short, long)]
        out: PathBuf,
    },
    /// Stitch a line of text in any installed font (or a .ttf/.otf file)
    Text {
        /// The words to stitch
        text: String,
        /// Font family name as installed, e.g. "Poppins"
        #[arg(long)]
        font: Option<String>,
        /// Use this .ttf or .otf file directly
        #[arg(long)]
        font_file: Option<String>,
        /// Thread color as hex, e.g. "#1d3a8a"
        #[arg(long, default_value = "#18243f")]
        color: String,
        #[command(flatten)]
        out: OutputArgs,
    },
    /// Write the Gate 1 calibration sampler (a test design to sew)
    Sampler {
        #[command(flatten)]
        out: OutputArgs,
    },
    /// Name drops: logo on every head, then one name per head, from a sheet
    Drops {
        /// StitchForge project (.sfg) with the logo and a text layer for the name
        project: PathBuf,
        /// Excel (.xlsx) or CSV with the names
        #[arg(long)]
        data: PathBuf,
        /// Name columns: letters (A,B) or header text (First,Last)
        #[arg(long, default_value = "A")]
        columns: String,
        /// Put each column on its own line instead of joining with spaces
        #[arg(long)]
        lines: bool,
        /// upper, title or as-is
        #[arg(long, default_value = "as-is")]
        case: String,
        /// Number of heads on the machine
        #[arg(long, default_value_t = 6)]
        heads: usize,
        /// Names per drop file (default = heads; up to 2x heads)
        #[arg(long)]
        per_drop: Option<usize>,
        /// Name of the text layer to use for names (default: first text layer)
        #[arg(long)]
        name_layer: Option<String>,
        /// Shrink names wider than this many inches
        #[arg(long)]
        max_width_in: Option<f64>,
        /// Quantity column (letter or header): a name with Qty 3 sews 3 times
        #[arg(long)]
        qty: Option<String>,
        /// Column that splits names into runs, e.g. garment colour (letter or header)
        #[arg(long)]
        group: Option<String>,
        /// Heads for a run that goes on another machine: "Light=4,Dark=6"
        #[arg(long)]
        run_heads: Option<String>,
        /// Names wider than the limit: narrow, shrink, or separate (full size, own run)
        #[arg(long, default_value = "narrow")]
        long: String,
        /// Machine formats, comma separated
        #[arg(long, default_value = "dst")]
        formats: String,
        #[arg(long, short, default_value = "out")]
        out_dir: PathBuf,
    },
    /// Auto-trace a picture (PNG/JPG, mockup photo, or PDF) into layered vector art (SVG)
    Trace {
        input: PathBuf,
        /// Width the logo will sew at, inches
        #[arg(long, default_value_t = 4.0)]
        width_in: f64,
        /// Most thread colours (0 = automatic)
        #[arg(long, default_value_t = 0)]
        colors: usize,
        /// clean, balanced or fine
        #[arg(long, default_value = "balanced")]
        detail: String,
        /// auto, logo or mockup
        #[arg(long, default_value = "auto")]
        source: String,
        /// Keep the background colour instead of removing it
        #[arg(long)]
        keep_background: bool,
        /// Colours closer than this ΔE (CIE76) are merged; lower keeps more colours
        #[arg(long)]
        merge_de: Option<f32>,
        /// Use these exact colours, e.g. "#38752e,#598733,#749438,#9b976a" (no colour finding)
        #[arg(long)]
        palette: Option<String>,
        /// Separate rings, borders and lines up to this wide (mm) from the solid
        /// shapes of the same colour they touch (bands satin, solids fill); 0 = off
        #[arg(long, default_value_t = 4.0)]
        bands: f64,
        /// Output SVG (a preview PNG is written next to it)
        #[arg(long, short)]
        out: PathBuf,
    },
    /// List installed font families
    Fonts,
    /// Read a stitch file (DST, PES, PEC, EXP, JEF, TAP) and report what is in it;
    /// for an EMB, list what its container holds
    Inspect { file: PathBuf },
    /// Compare StitchForge's translation of an artwork with a professionally
    /// digitized stitch file of the same art: coverage, stitch direction,
    /// stitches, trims and stops, with an overlay picture (HTML report)
    Compare {
        /// The artwork (SVG, PDF, image) — or a stitch file to compare as is
        art: PathBuf,
        /// The digitizer's stitch file (DST, PES, EXP, JEF…)
        pro: PathBuf,
        /// Fabric recipe for our translation
        #[arg(long, default_value = "pique")]
        fabric: String,
        /// Thread weight for our translation
        #[arg(long, default_value = "40")]
        weight: String,
        /// Output folder
        #[arg(long, short, default_value = "compare")]
        out_dir: PathBuf,
    },
}

#[derive(Args)]
struct OutputArgs {
    /// Sewing order: flat, cap, or both (exports two versions)
    #[arg(long, default_value = "flat")]
    profile: String,
    /// Fabric recipe: pique, tshirt, fleece, twill, cap, towel (default depends on profile)
    #[arg(long)]
    fabric: Option<String>,
    /// Thread weight: 12, 30, 40 (default) or 60
    #[arg(long, default_value = "40")]
    weight: String,
    /// Plan file: sets each colour's stitch type (see `plan`)
    #[arg(long)]
    plan: Option<PathBuf>,
    /// Stitch type per colour, e.g. "#354f23=run,#607434=fill,#9c936b=satin+run"
    /// (run, fill, satin, satin+run, triple-run). Matches shapes by their colour.
    #[arg(long)]
    stitch_map: Option<String>,
    /// Final design width in mm (keeps proportions)
    #[arg(long)]
    width_mm: Option<f64>,
    /// Final design height in mm (keeps proportions)
    #[arg(long)]
    height_mm: Option<f64>,
    /// Final width in inches (alternative to --width-mm)
    #[arg(long)]
    width_in: Option<f64>,
    /// Final height in inches (alternative to --height-mm)
    #[arg(long)]
    height_in: Option<f64>,
    /// Thread chart CSV (code,name,r,g,b); default is the built-in generic chart
    #[arg(long)]
    threads: Option<String>,
    /// Output folder
    #[arg(long, short, default_value = "out")]
    out_dir: PathBuf,
    /// Base file name (defaults to the input name)
    #[arg(long)]
    name: Option<String>,
    /// Machine formats to write, comma separated: dst, pes, exp, jef, vp3, xxx, u01, tap, pec
    #[arg(long, default_value = "dst")]
    formats: String,
    /// Print a JSON summary (for scripts and AI agents)
    #[arg(long)]
    json: bool,
    #[arg(long, default_value = "")]
    job: String,
    #[arg(long, default_value = "")]
    customer: String,
    #[arg(long, default_value = "")]
    due: String,
    #[arg(long, default_value = "")]
    qty: String,
    #[arg(long, default_value = "")]
    machine: String,
    #[arg(long, default_value = "")]
    placement: String,
    #[arg(long, default_value = "")]
    garment: String,
    /// Garment colour for the previews, e.g. "#111111" for a black cap
    #[arg(long)]
    garment_color: Option<String>,
    /// Twill / appliqué cut files: mirror them (for cutting adhesive side up)
    #[arg(long)]
    cut_mirror: bool,
    /// Twill / appliqué cut files: extra outward allowance for the laser or blade (mm)
    #[arg(long, default_value = "0")]
    cut_kerf: f64,
    #[arg(long, default_value = "")]
    notes: String,
}

fn main() {
    let cli = Cli::parse();
    let result = match cli.cmd {
        Command::Library { folder } => library(&folder),
        Command::Convert { input, out } => {
            let name = out.name.clone().unwrap_or_else(|| stem(&input));
            let w = out.width_mm.or(out.width_in.map(|v| v * 25.4));
            import::load_file(&input.to_string_lossy(), w).and_then(|art| produce(art, &name, &out))
        }
        Command::Plan { input, plan, width_in, out } => run_plan(&input, &plan, width_in, &out),
        Command::Text {
            text,
            font,
            font_file,
            color,
            out,
        } => {
            let rgb = parse_hex(&color);
            let name = out.name.clone().unwrap_or_else(|| slug(&text));
            let out = OutputArgs {
                height_mm: out.height_mm.or(
                    if out.width_mm.is_none() && out.width_in.is_none() && out.height_in.is_none() {
                        Some(20.0)
                    } else {
                        None
                    },
                ),
                ..out
            };
            rgb.and_then(|rgb| import::load_text(&text, font.as_deref(), font_file.as_deref(), rgb))
                .and_then(|art| produce(art, &name, &out))
        }
        Command::Sampler { out } => {
            let name = out
                .name
                .clone()
                .unwrap_or_else(|| "calibration-sampler".into());
            let out = OutputArgs {
                notes: if out.notes.is_empty() {
                    stitchforge::sampler::NOTES.into()
                } else {
                    out.notes.clone()
                },
                ..out
            };
            import::font_options(None)
                .and_then(|(opt, _)| import::load_svg_str(&stitchforge::sampler::svg(), &opt))
                .and_then(|art| produce(art, &name, &out))
        }
        Command::Drops {
            project,
            data,
            columns,
            lines,
            case,
            heads,
            per_drop,
            name_layer,
            max_width_in,
            qty,
            group,
            run_heads,
            long,
            formats,
            out_dir,
        } => run_drops(
            &project,
            &data,
            &columns,
            lines,
            &case,
            heads,
            per_drop,
            name_layer,
            max_width_in,
            qty,
            (group, run_heads, &long),
            &formats,
            &out_dir,
        ),
        Command::Trace {
            input,
            width_in,
            colors,
            detail,
            source,
            keep_background,
            merge_de,
            palette,
            bands,
            out,
        } => run_trace(&input, width_in, colors, &detail, &source, keep_background, merge_de, palette, bands, &out),
        Command::Fonts => {
            for f in import::list_fonts() {
                println!("{f}");
            }
            Ok(())
        }
        Command::Inspect { file } => inspect(&file),
        Command::Compare { art, pro, fabric, weight, out_dir } => compare_cmd(&art, &pro, &fabric, &weight, &out_dir),
    };
    if let Err(e) = result {
        eprintln!("error: {e}");
        std::process::exit(1);
    }
}

/// "#rrggbb,#rrggbb" into colours; None or empty = automatic.
fn parse_palette(s: Option<&str>) -> Result<Vec<[u8; 3]>, String> {
    let Some(s) = s else { return Ok(Vec::new()) };
    s.split(',')
        .map(str::trim)
        .filter(|p| !p.is_empty())
        .map(|p| {
            let h = p.trim_start_matches('#');
            if h.len() != 6 {
                return Err(format!("palette colour '{p}' must be six hex digits"));
            }
            let c = |i: usize| u8::from_str_radix(&h[i..i + 2], 16).map_err(|e| e.to_string());
            Ok([c(0)?, c(2)?, c(4)?])
        })
        .collect()
}

/// Set each shape's stitch, underlay and small-piece rule from its colour in the plan.

fn run_plan(input: &std::path::Path, plan_path: &std::path::Path, width_in: f64, out: &std::path::Path) -> Result<(), String> {
    use stitchforge::colour_plan::{to_svg, trace_plan, Plan};
    let bytes = std::fs::read(input).map_err(|e| format!("cannot read {}: {e}", input.display()))?;
    let pic = stitchforge::trace::Raster::decode(&bytes)?;
    let plan = Plan::from_json(&std::fs::read_to_string(plan_path).map_err(|e| e.to_string())?)?;
    let t0 = std::time::Instant::now();
    let width_mm = width_in * 25.4;
    let mm_per_px = width_mm / pic.w as f64;
    let layers = trace_plan(&pic, &plan, width_mm)?;
    std::fs::write(out, to_svg(&layers, &pic, mm_per_px)).map_err(|e| e.to_string())?;
    println!("{}: {} colours in sew order · traced in {:.2}s", out.display(), layers.len(), t0.elapsed().as_secs_f64());
    for l in &layers {
        println!("  {} #{:02x}{:02x}{:02x} · order {} · {:?} · {} paths", l.name, l.rgb[0], l.rgb[1], l.rgb[2], l.order, l.stitch, l.paths.len());
    }
    Ok(())
}

/// Stitch map string ("#rrggbb=run,...") from a plan file.
/// Apply a plan: each colour's stitch type, small-piece rule and its own
/// thread stop (the picked colour, added to the chart), then per-area overrides.
fn apply_plan(art: &mut import::Artwork, plan: &stitchforge::colour_plan::Plan, chart: &mut Vec<thread::Thread>) {
    use stitchforge::colour_plan::StitchKind;
    use import::{StitchChoice, Underlay};
    for c in plan.sorted() {
        let (stitch, under) = match c.stitch {
            StitchKind::Auto => (None, None),
            StitchKind::Fill => (Some(StitchChoice::Fill), None),
            StitchKind::Satin => (Some(StitchChoice::Satin), None),
            StitchKind::Run => (Some(StitchChoice::Run), None),
            StitchKind::TripleRun => (Some(StitchChoice::TripleRun), None),
            StitchKind::SatinRun => (Some(StitchChoice::Satin), Some(Underlay::CenterRun)),
        };
        chart.push(thread::Thread {
            brand: "Picked".into(),
            code: format!("P{}", c.order),
            name: c.name.clone(),
            rgb: c.rgb,
        });
        let idx = chart.len() - 1;
        let near = |a: [u8; 3]| (0..3).all(|i| (a[i] as i32 - c.rgb[i] as i32).abs() <= 6);
        for sh in art.shapes.iter_mut().filter(|sh| near(sh.rgb)) {
            if let Some(st) = stitch {
                sh.opts.stitch = st;
            }
            if let Some(u) = under {
                sh.opts.satin_underlay = u;
            }
            sh.opts.small_pieces = c.small;
            sh.opts.thread = Some(idx);
        }
    }
    for a in &plan.areas {
        for sh in art.shapes.iter_mut().filter(|sh| sh.label == a.id) {
            sh.opts.stitch = match a.stitch {
                StitchKind::Auto => sh.opts.stitch,
                StitchKind::Fill => StitchChoice::Fill,
                StitchKind::Satin | StitchKind::SatinRun => StitchChoice::Satin,
                StitchKind::Run => StitchChoice::Run,
                StitchKind::TripleRun => StitchChoice::TripleRun,
            };
            if let Some(sp) = a.small {
                sh.opts.small_pieces = sp;
            }
        }
    }
}

fn plan_stitch_map(plan_path: &std::path::Path) -> Result<String, String> {
    use stitchforge::colour_plan::{Plan, StitchKind};
    let plan = Plan::from_json(&std::fs::read_to_string(plan_path).map_err(|e| e.to_string())?)?;
    let mut parts = Vec::new();
    for c in plan.sorted() {
        let how = match c.stitch {
            StitchKind::Auto => continue,
            StitchKind::Fill => "fill",
            StitchKind::Satin => "satin",
            StitchKind::Run => "run",
            StitchKind::TripleRun => "triple-run",
            StitchKind::SatinRun => "satin+run",
        };
        parts.push(format!("#{:02x}{:02x}{:02x}={how}", c.rgb[0], c.rgb[1], c.rgb[2]));
    }
    Ok(parts.join(","))
}

fn run_trace(
    input: &std::path::Path,
    width_in: f64,
    colors: usize,
    detail: &str,
    source: &str,
    keep_background: bool,
    merge_de: Option<f32>,
    palette: Option<String>,
    bands: f64,
    out: &std::path::Path,
) -> Result<(), String> {
    use stitchforge::trace::{self, Detail, Source, TraceOptions};
    let bytes = std::fs::read(input).map_err(|e| format!("cannot read {}: {e}", input.display()))?;
    let lower = input.to_string_lossy().to_lowercase();
    let pic = if lower.ends_with(".pdf") || lower.ends_with(".ai") {
        stitchforge::pdf::read(&bytes)?
            .picture
            .ok_or("this PDF has vector art; open it directly instead of tracing")?
    } else {
        trace::Raster::decode(&bytes)?
    };
    let o = TraceOptions {
        width_mm: width_in * 25.4,
        max_colors: colors,
        detail: match detail {
            "clean" => Detail::Clean,
            "fine" => Detail::Fine,
            _ => Detail::Balanced,
        },
        source: match source {
            "logo" => Source::Logo,
            "mockup" => Source::Mockup,
            _ => Source::Auto,
        },
        remove_background: !keep_background,
        merge_de,
        fixed_palette: parse_palette(palette.as_deref())?,
        split_bands_mm: bands,
        ..Default::default()
    };
    let t0 = std::time::Instant::now();
    let t = trace::trace(&pic, &o)?;
    let svg = t.to_svg();
    std::fs::write(out, &svg).map_err(|e| e.to_string())?;
    println!(
        "{}: {:.2}\" × {:.2}\" · {} colors · traced in {:.2}s{}",
        out.display(),
        width_in,
        t.height_mm() / 25.4,
        t.layers.len(),
        t0.elapsed().as_secs_f64(),
        if t.mockup { " · mockup (garment removed)" } else { "" }
    );
    for l in &t.layers {
        let nodes: usize = l.paths.iter().map(|p| p.nodes.len()).sum();
        println!(
            "  {} #{:02x}{:02x}{:02x}{} · {} paths, {} points",
            l.name,
            l.rgb[0],
            l.rgb[1],
            l.rgb[2],
            if t.palette[l.color].like_background { " (same as background)" } else { "" },
            l.paths.len(),
            nodes
        );
    }
    for n in &t.notes {
        println!("  ! {n}");
    }
    // preview with the anchor points marked
    let mut marked = svg.trim_end().trim_end_matches("</svg>").to_string();
    for l in &t.layers {
        for p in &l.paths {
            for nd in &p.nodes {
                marked.push_str(&format!(
                    "<circle cx='{:.2}' cy='{:.2}' r='0.25' fill='{}'/>",
                    nd.p.x,
                    nd.p.y,
                    if nd.is_smooth() { "#00b050" } else { "#ff2080" }
                ));
            }
        }
    }
    marked.push_str("</svg>");
    let tree = usvg::Tree::from_str(&marked, &usvg::Options::default()).map_err(|e| e.to_string())?;
    let k = 8.0 * 25.4 / 96.0; // 8 px per mm
    let (pw, ph) = ((tree.size().width() * k).ceil() as u32, (tree.size().height() * k).ceil() as u32);
    let mut pix = resvg::tiny_skia::Pixmap::new(pw.max(1), ph.max(1)).ok_or("preview too large")?;
    pix.fill(resvg::tiny_skia::Color::from_rgba8(255, 255, 255, 255));
    resvg::render(&tree, resvg::tiny_skia::Transform::from_scale(k, k), &mut pix.as_mut());
    let png = out.with_extension("preview.png");
    pix.save_png(&png).map_err(|e| e.to_string())?;
    println!("  -> {}", png.display());
    Ok(())
}

/// Parse "#rrggbb=stitch[+underlay]" pairs and set each matching shape's stitch.
fn apply_stitch_map(art: &mut import::Artwork, map: &str) -> Result<(), String> {
    use stitchforge::import::{StitchChoice, Underlay};
    for pair in map.split(',').map(str::trim).filter(|p| !p.is_empty()) {
        let (hex, how) = pair.split_once('=').ok_or(format!("stitch map entry '{pair}' needs colour=stitch"))?;
        let hex = hex.trim().trim_start_matches('#');
        if hex.len() != 6 {
            return Err(format!("colour '{hex}' must be six hex digits"));
        }
        let c = |i: usize| u8::from_str_radix(&hex[i..i + 2], 16).map_err(|e| e.to_string());
        let rgb = [c(0)?, c(2)?, c(4)?];
        let (stitch, under) = match how.trim().to_lowercase().as_str() {
            "run" => (StitchChoice::Run, None),
            "fill" | "tatami" => (StitchChoice::Fill, None),
            "satin" => (StitchChoice::Satin, None),
            "satin+run" => (StitchChoice::Satin, Some(Underlay::CenterRun)),
            "triple-run" | "triple" => (StitchChoice::TripleRun, None),
            other => return Err(format!("unknown stitch '{other}' (run, fill, satin, satin+run, triple-run)")),
        };
        let near = |a: [u8; 3]| (0..3).all(|i| (a[i] as i32 - rgb[i] as i32).abs() <= 6);
        let mut hit = 0;
        for sh in art.shapes.iter_mut().filter(|sh| near(sh.rgb)) {
            sh.opts.stitch = stitch;
            if let Some(u) = under {
                sh.opts.satin_underlay = u;
            }
            hit += 1;
        }
        if hit == 0 {
            return Err(format!("no shape has colour #{hex}; check the colours in the traced SVG"));
        }
    }
    Ok(())
}

fn produce(mut art: import::Artwork, name: &str, o: &OutputArgs) -> Result<(), String> {
    let w = o.width_mm.or(o.width_in.map(|v| v * 25.4));
    let h = o.height_mm.or(o.height_in.map(|v| v * 25.4));
    import::fit(&mut art, w, h);
    if let Some(map) = &o.stitch_map {
        apply_stitch_map(&mut art, map)?;
    }
    let mut chart = match &o.threads {
        Some(p) => thread::load_chart_csv(p)?,
        None => thread::generic_chart(),
    };
    if let Some(p) = &o.plan {
        let plan = stitchforge::colour_plan::Plan::from_json(&std::fs::read_to_string(p).map_err(|e| e.to_string())?)?;
        apply_plan(&mut art, &plan, &mut chart);
    }
    let profiles: Vec<Profile> = match o.profile.as_str() {
        "both" => vec![Profile::Flat, Profile::Cap],
        p => vec![
            Profile::parse(p).ok_or(format!("unknown profile '{p}' (use flat, cap or both)"))?,
        ],
    };
    std::fs::create_dir_all(&o.out_dir).map_err(|e| e.to_string())?;
    let generated = chrono::Local::now().format("%Y-%m-%d %H:%M").to_string();
    let mut summaries = Vec::new();
    for profile in profiles {
        let fabric = o
            .fabric
            .clone()
            .unwrap_or_else(|| profile.default_recipe().into());
        let mut recipe = settings::recipe(&fabric).ok_or(format!(
            "unknown fabric '{fabric}' (use {})",
            settings::RECIPES.join(", ")
        ))?;
        recipe.weight = stitchforge::thread::ThreadWeight::parse(&o.weight)
            .ok_or(format!("unknown thread weight '{}' (use 12, 30, 40 or 60)", o.weight))?;
        let base = if o.profile == "both" {
            format!(
                "{name}-{}",
                if profile == Profile::Cap {
                    "cap"
                } else {
                    "flat"
                }
            )
        } else {
            name.to_string()
        };
        let d = design::build(&base, &art, &chart, &recipe, profile)?;
        let job = sheet::JobInfo {
            job: o.job.clone(),
            customer: o.customer.clone(),
            due: o.due.clone(),
            quantity: o.qty.clone(),
            machine: o.machine.clone(),
            placement: o.placement.clone(),
            garment: if o.garment.is_empty() && profile == Profile::Cap {
                "Cap".into()
            } else {
                o.garment.clone()
            },
            notes: o.notes.clone(),
            garment_rgb: match &o.garment_color {
                Some(c) => Some(parse_hex(c)?),
                None => None,
            },
            sequence_page: true,
            cut: stitchforge::applique::CutFiles {
                mirror: o.cut_mirror,
                kerf: o.cut_kerf,
                ..Default::default()
            },
        };
        let fmts: Vec<stitchforge::formats::Format> = o
            .formats
            .split(',')
            .map(|f| {
                stitchforge::formats::Format::from_ext(f.trim())
                    .ok_or(format!("unknown format '{f}' (use dst, pes, exp, jef, vp3, xxx, u01, tap, pec)"))
            })
            .collect::<Result<_, _>>()?;
        let summary = export::write_formats(&d, &job, &o.out_dir, &generated, &fmts)?.summary;
        if !o.json {
            print_human(&d, &base, &o.out_dir);
        }
        summaries.push(summary);
    }
    if o.json {
        println!("{}", serde_json::to_string_pretty(&summaries).unwrap());
    }
    Ok(())
}

fn print_human(d: &design::Design, base: &str, dir: &std::path::Path) {
    let s = &d.stats;
    println!(
        "{base}: {:.2}\" x {:.2}\" ({:.1} x {:.1} mm) · {} stitches · {} colors · {} trims · ~{:.1} min · {}",
        s.width_mm / 25.4,
        s.height_mm / 25.4,
        s.width_mm,
        s.height_mm,
        s.stitches,
        d.stops.len(),
        s.trims,
        s.run_minutes,
        d.profile.label()
    );
    for (i, st) in d.stops.iter().enumerate() {
        println!(
            "  stop {} · needle {} · {} {} · {} · {} stitches · ~{:.0} m thread",
            i + 1,
            st.needle,
            st.thread.code,
            st.thread.name,
            st.weight.label(),
            st.stitches,
            st.top_m
        );
    }
    for w in &d.warnings {
        println!("  ! {w}");
    }
    println!(
        "  -> {}/{base}.dst, .sheet.html, .stops.csv, .preview.png",
        dir.display()
    );
}

fn inspect(file: &PathBuf) -> Result<(), String> {
    use stitchforge::design::Cmd;
    if file.extension().is_some_and(|e| e.eq_ignore_ascii_case("emb")) {
        let info = stitchforge::emb::probe(file)?;
        println!("{} (EMB container; stitch data is not read yet)", file.display());
        for l in info.lines() {
            println!("{l}");
        }
        return Ok(());
    }
    let f = stitchforge::formats::read_file(file)?;
    let (mut st, mut jumps, mut trims) = (0, 0, 0);
    let (mut minx, mut maxx, mut miny, mut maxy) = (f64::MAX, f64::MIN, f64::MAX, f64::MIN);
    for c in &f.cmds {
        match c {
            Cmd::Stitch(p) => {
                st += 1;
                minx = minx.min(p.x);
                maxx = maxx.max(p.x);
                miny = miny.min(p.y);
                maxy = maxy.max(p.y);
            }
            Cmd::Jump(_) => jumps += 1,
            Cmd::Trim => trims += 1,
            _ => {}
        }
    }
    println!(
        "{} ({}): label '{}' · {} stitches · {} jumps · {} trims · {} color stops · size {:.1} x {:.1} mm",
        file.display(),
        f.format,
        f.label,
        st,
        jumps,
        trims,
        f.stop_colors.len(),
        maxx - minx,
        maxy - miny
    );
    Ok(())
}

#[allow(clippy::too_many_arguments)]
fn run_drops(
    project: &std::path::Path,
    data: &std::path::Path,
    columns: &str,
    lines: bool,
    case: &str,
    heads: usize,
    per_drop: Option<usize>,
    name_layer: Option<String>,
    max_width_in: Option<f64>,
    qty: Option<String>,
    (group, run_heads, long): (Option<String>, Option<String>, &str),
    formats: &str,
    out_dir: &std::path::Path,
) -> Result<(), String> {
    use stitchforge::drops::{self, Case, Join};
    let mut p = stitchforge::project::Project::load(project)?;
    let table = drops::read_table(data)?;
    let headers = table.headers(true);
    let find_col = |c: &str| -> Result<usize, String> {
        let by_letter = (0..table.width()).find(|i| drops::col_letter(*i).eq_ignore_ascii_case(c));
        let by_name = headers.iter().position(|h| {
            h.to_lowercase()
                .starts_with(&format!("{} (", c.to_lowercase()))
        });
        by_letter.or(by_name).ok_or(format!(
            "no column '{c}' in {} (columns: {})",
            table.source,
            headers.join(", ")
        ))
    };
    let mut cols = Vec::new();
    for c in columns.split(',').map(|c| c.trim()) {
        cols.push(find_col(c)?);
    }
    let qty_col = qty.as_deref().map(|q| find_col(q.trim())).transpose()?;
    let group_col = group.as_deref().map(|q| find_col(q.trim())).transpose()?;
    let first_row_headers = cols.iter().all(|c| {
        table.raw[0]
            .get(*c)
            .map(|v| v.parse::<f64>().is_err())
            .unwrap_or(true)
    }) && columns.split(',').any(|c| c.trim().len() > 2);
    let template = match &name_layer {
        Some(n) => p
            .layers
            .iter()
            .find(|l| l.name.eq_ignore_ascii_case(n) && l.text.is_some()),
        None => p.layers.iter().find(|l| l.text.is_some()),
    }
    .ok_or("the project needs a text layer for the names (add one in the app with Add text)")?
    .id;
    let s = &mut p.drops;
    s.table = Some(table);
    s.first_row_headers = first_row_headers;
    s.columns = cols;
    s.join = if lines { Join::NewLine } else { Join::Space };
    s.case = match case {
        "upper" => Case::Upper,
        "title" => Case::Title,
        _ => Case::AsTyped,
    };
    s.heads = heads.max(1);
    s.per_drop = per_drop.unwrap_or(heads).clamp(1, heads.max(1) * 2);
    s.name_layer = Some(template);
    s.logo_layers = p
        .layers
        .iter()
        .filter(|l| l.id != template && l.visible)
        .map(|l| l.id)
        .collect();
    s.max_width_mm = max_width_in.map(|w| w * 25.4);
    s.qty_column = qty_col;
    s.group_column = group_col;
    s.fit = match long {
        "shrink" => drops::Fit::Shrink,
        "separate" => drops::Fit::Separate,
        _ => drops::Fit::Condense,
    };
    for kv in run_heads.as_deref().unwrap_or("").split(',').filter(|k| !k.trim().is_empty()) {
        let (k, v) = kv.split_once('=').ok_or(format!("--run-heads: '{kv}' should be Name=heads"))?;
        let h: usize = v.trim().parse().map_err(|_| format!("--run-heads: '{v}' is not a number"))?;
        s.run_heads.insert(k.trim().to_string(), h.max(1));
    }
    let fmts: Vec<stitchforge::formats::Format> = formats
        .split(',')
        .map(|f| {
            stitchforge::formats::Format::from_ext(f.trim()).ok_or(format!("unknown format '{f}'"))
        })
        .collect::<Result<_, _>>()?;
    let (opt, _) = import::font_options(None)?;
    let generated = chrono::Local::now().format("%Y-%m-%d %H:%M").to_string();
    let ex = drops::export_drops(&p, &opt, out_dir, &fmts, &generated)?;
    p.drops.measure(&p.layers, &opt);
    for l in p.drops.summary(&p.drops.names()) {
        println!("{l}");
    }
    println!("-> {}", ex.sheet.display());
    Ok(())
}

fn parse_hex(s: &str) -> Result<[u8; 3], String> {
    let h = s.trim_start_matches('#');
    if h.len() != 6 {
        return Err(format!("color '{s}' must be 6-digit hex like #1d3a8a"));
    }
    let p = |i: usize| u8::from_str_radix(&h[i..i + 2], 16).map_err(|_| format!("bad color '{s}'"));
    Ok([p(0)?, p(2)?, p(4)?])
}

fn stem(p: &std::path::Path) -> String {
    p.file_stem()
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_else(|| "design".into())
}

fn slug(t: &str) -> String {
    let s: String = t
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() {
                c.to_ascii_lowercase()
            } else {
                '-'
            }
        })
        .collect();
    let s = s
        .split('-')
        .filter(|x| !x.is_empty())
        .collect::<Vec<_>>()
        .join("-");
    if s.is_empty() {
        "text".into()
    } else {
        s.chars().take(40).collect()
    }
}

fn library(folder: &std::path::Path) -> Result<(), String> {
    use stitchforge::catalog;
    use std::sync::atomic::Ordering;
    if !folder.is_dir() {
        return Err(format!("{} is not a folder", folder.display()));
    }
    let t = std::time::Instant::now();
    let progress = std::sync::Arc::new(catalog::Progress::default());
    let p2 = progress.clone();
    let done = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    let d2 = done.clone();
    let ticker = std::thread::spawn(move || {
        while !d2.load(Ordering::Relaxed) {
            std::thread::sleep(std::time::Duration::from_millis(500));
            eprint!("\r{} found, {} read   ", p2.found.load(Ordering::Relaxed), p2.done.load(Ordering::Relaxed));
        }
    });
    let cat = catalog::scan(folder, &progress);
    done.store(true, Ordering::Relaxed);
    let _ = ticker.join();
    eprintln!();
    let cat = cat?;
    let dir = catalog::Catalog::dir(folder);
    let html = dir.join("catalogue.html");
    std::fs::write(&html, catalog::to_html(&cat)).map_err(|e| e.to_string())?;
    let csv = dir.join("catalogue.csv");
    std::fs::write(&csv, catalog::to_csv(&cat)).map_err(|e| e.to_string())?;
    let s = cat.summary();
    println!("{} designs in {:.1}s", cat.entries.len(), t.elapsed().as_secs_f64());
    for (f, n) in &s.by_format {
        println!("  {f:<4} {n}");
    }
    if s.unreadable > 0 {
        println!("  {} stitch files could not be read (see the CSV)", s.unreadable);
    }
    if s.emb_files > 0 {
        println!(
            "  {} EMB files: {} have a stitch copy with the same name, {} still need one exported",
            s.emb_files,
            s.emb_with_twin,
            s.emb_files - s.emb_with_twin
        );
    }
    println!("Contact sheet: {}", html.display());
    println!("Spreadsheet:   {}", csv.display());
    Ok(())
}

fn compare_cmd(art: &PathBuf, pro: &PathBuf, fabric: &str, weight: &str, out: &PathBuf) -> Result<(), String> {
    use stitchforge::{compare, formats};
    let chart = thread::generic_chart();
    let mut recipe = settings::recipe(fabric).ok_or(format!("unknown fabric '{fabric}'"))?;
    recipe.weight = thread::ThreadWeight::parse(weight).ok_or(format!("unknown thread weight '{weight}'"))?;
    let machine_design = |path: &PathBuf| -> Result<design::Design, String> {
        let f = formats::read_file(path)?;
        let threads: Vec<thread::Thread> = f
            .stop_colors
            .iter()
            .enumerate()
            .map(|(i, c)| match c {
                Some(rgb) => chart[thread::nearest(&chart, *rgb).0].clone(),
                None => chart[(i * 7 + 3) % chart.len()].clone(),
            })
            .collect();
        design::from_machine(&stem(path), f.cmds, &threads, Profile::Flat, &recipe)
    };
    let pro_d = machine_design(pro)?;
    let ext = art.extension().and_then(|e| e.to_str()).unwrap_or("").to_ascii_lowercase();
    let ours_d = if formats::READ_EXTS.contains(&ext.as_str()) {
        machine_design(art)?
    } else {
        // our translation, sized to the pro file's width
        let mut a = import::load_file(&art.to_string_lossy(), Some(pro_d.bbox.width()))?;
        import::fit(&mut a, Some(pro_d.bbox.width()), None);
        design::build(&stem(art), &a, &chart, &recipe, Profile::Flat)?
    };
    let (rep, img, w, h) = compare::compare(&ours_d.cmds, &pro_d.cmds, true);
    std::fs::create_dir_all(out).map_err(|e| e.to_string())?;
    let overlay = image::RgbaImage::from_raw(w as u32, h as u32, img).ok_or("overlay image")?;
    overlay.save(out.join("overlay.png")).map_err(|e| e.to_string())?;
    std::fs::write(out.join("ours.png"), sheet::preview_png(&ours_d, 8.0, &recipe.name)?).map_err(|e| e.to_string())?;
    std::fs::write(out.join("pro.png"), sheet::preview_png(&pro_d, 8.0, &recipe.name)?).map_err(|e| e.to_string())?;
    std::fs::write(out.join("report.json"), serde_json::to_string_pretty(&rep).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
    let esc = |t: &str| t.replace('&', "&amp;").replace('<', "&lt;");
    let lines: String = rep.lines().iter().map(|l| format!("<li>{}</li>", esc(l))).collect();
    let html = format!(
        "<!doctype html><meta charset=utf-8><title>Compare: {name}</title>\
<style>body{{font:14px system-ui,sans-serif;margin:24px;color:#222}}h1{{font-size:20px}}\
.row{{display:flex;gap:16px;flex-wrap:wrap}}figure{{margin:0;flex:1;min-width:260px}}\
img{{max-width:100%;border:1px solid #ddd;background:#fff}}figcaption{{color:#666;margin-top:4px}}\
.key span{{display:inline-block;width:12px;height:12px;margin:0 4px 0 12px;vertical-align:-1px}}</style>\
<h1>{name}: StitchForge vs digitized file</h1><ul>{lines}</ul>\
<div class=row><figure><img src=ours.png><figcaption>StitchForge ({ours})</figcaption></figure>\
<figure><img src=pro.png><figcaption>Digitized ({prof})</figcaption></figure>\
<figure><img src=overlay.png><figcaption class=key>Overlay:<span style=background:#aaaaaa></span>both, same direction<span style=background:#e62828></span>both, stitches run another way\
<span style=background:#286ee6></span>digitized only<span style=background:#f08c1e></span>StitchForge only</figcaption></figure></div>",
        name = esc(&stem(art)),
        ours = esc(&art.file_name().map(|f| f.to_string_lossy().to_string()).unwrap_or_default()),
        prof = esc(&pro.file_name().map(|f| f.to_string_lossy().to_string()).unwrap_or_default()),
    );
    std::fs::write(out.join("compare.html"), html).map_err(|e| e.to_string())?;
    for l in rep.lines() {
        println!("{l}");
    }
    println!("-> {}", out.join("compare.html").display());
    Ok(())
}
