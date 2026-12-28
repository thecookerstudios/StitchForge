//! Side-by-side comparison of a StitchForge translation with a professionally
//! digitized file of the same artwork: where each one puts thread, which way
//! the stitches run, and the production numbers (stitches, trims, stops).

use crate::design::Cmd;
use crate::geom::{BBox, Pt};
use serde::Serialize;

/// Production numbers for one stitch file.
#[derive(Clone, Debug, Default, Serialize)]
pub struct Stats {
    pub width_mm: f64,
    pub height_mm: f64,
    pub stitches: usize,
    pub jumps: usize,
    pub trims: usize,
    pub stops: usize,
    /// Thread sewn, metres (top thread only, stitch lengths summed).
    pub thread_m: f64,
    pub mean_stitch_mm: f64,
    /// Share of stitches shorter than 1 mm / longer than 7 mm.
    pub short_pct: f64,
    pub long_pct: f64,
}

/// How the two translations agree.
#[derive(Clone, Debug, Default, Serialize)]
pub struct Report {
    pub ours: Stats,
    pub pro: Stats,
    /// Area covered by thread, mm².
    pub ours_area: f64,
    pub pro_area: f64,
    /// Covered by both, as a share of everything either covers (0–1).
    pub overlap: f64,
    /// Share of the pro file's covered area that ours leaves bare.
    pub missing: f64,
    /// Share of ours that the pro file leaves bare.
    pub extra: f64,
    /// Mean difference in stitch direction where both sew, degrees (0–90).
    pub angle_diff_deg: f64,
    /// Share of shared area whose direction is within 20°.
    pub angle_agree: f64,
    /// Scale applied to line ours up with the pro file (1.0 = same size).
    pub scale: f64,
}

pub fn stats(cmds: &[Cmd]) -> Stats {
    let mut s = Stats::default();
    let mut b = BBox::empty();
    let mut last: Option<Pt> = None;
    let mut lens: Vec<f64> = Vec::new();
    for c in cmds {
        match *c {
            Cmd::Stitch(p) => {
                s.stitches += 1;
                b.add(p);
                if let Some(l) = last {
                    lens.push(l.dist(p));
                }
                last = Some(p);
            }
            Cmd::Jump(p) => {
                s.jumps += 1;
                last = Some(p);
            }
            Cmd::Trim => {
                s.trims += 1;
                last = None;
            }
            Cmd::Color(_) => s.stops += 1,
            Cmd::End => {}
        }
    }
    s.stops = s.stops.max(1);
    if s.stitches > 0 {
        s.width_mm = b.width();
        s.height_mm = b.height();
    }
    let n = lens.len().max(1) as f64;
    let total: f64 = lens.iter().sum();
    s.thread_m = total / 1000.0;
    s.mean_stitch_mm = total / n;
    s.short_pct = lens.iter().filter(|l| **l < 1.0).count() as f64 * 100.0 / n;
    s.long_pct = lens.iter().filter(|l| **l > 7.0).count() as f64 * 100.0 / n;
    s
}

/// A coverage raster: which cells thread covers, and the summed stitch
/// direction there (as a doubled-angle vector, so 10° and 190° agree).
struct Raster {
    w: usize,
    h: usize,
    cover: Vec<bool>,
    dir: Vec<(f64, f64)>,
}

const CELL: f64 = 0.2; // mm

fn raster(cmds: &[Cmd], origin: Pt, scale: f64, w: usize, h: usize) -> Raster {
    let mut r = Raster { w, h, cover: vec![false; w * h], dir: vec![(0.0, 0.0); w * h] };
    let half = 0.2; // thread lies about 0.4 mm wide
    let map = |p: Pt| Pt::new((p.x - origin.x) * scale, (p.y - origin.y) * scale);
    let mut last: Option<Pt> = None;
    for c in cmds {
        match *c {
            Cmd::Stitch(p) => {
                let q = map(p);
                if let Some(a) = last {
                    let v = q.sub(a);
                    let len = v.len();
                    if len > 1e-6 && len < 15.0 {
                        let ang = v.y.atan2(v.x) * 2.0;
                        let (dx, dy) = (ang.cos(), ang.sin());
                        let steps = (len / (CELL * 0.5)).ceil() as usize;
                        let nrm = Pt::new(-v.y / len, v.x / len);
                        let k = (half / CELL).ceil() as i64;
                        for i in 0..=steps {
                            let c = a.add(v.mul(i as f64 / steps as f64));
                            for j in -k..=k {
                                let pp = c.add(nrm.mul(j as f64 * CELL));
                                let (x, y) = ((pp.x / CELL).floor(), (pp.y / CELL).floor());
                                if x >= 0.0 && y >= 0.0 && (x as usize) < w && (y as usize) < h {
                                    let idx = y as usize * w + x as usize;
                                    r.cover[idx] = true;
                                    r.dir[idx].0 += dx;
                                    r.dir[idx].1 += dy;
                                }
                            }
                        }
                    }
                }
                last = Some(q);
            }
            Cmd::Jump(p) => last = Some(map(p)),
            Cmd::Trim | Cmd::Color(_) | Cmd::End => last = None,
        }
    }
    r
}

fn stitch_box(cmds: &[Cmd]) -> BBox {
    let mut b = BBox::empty();
    for c in cmds {
        if let Cmd::Stitch(p) = c {
            b.add(*p);
        }
    }
    b
}

/// Compare two stitch command lists. `ours` is scaled and centred onto the
/// pro file's box when `fit` is set (the usual case: same art, maybe sized a
/// little differently). Returns the report and an RGBA overlay image
/// (grey = both, same direction; red = both, different direction; blue =
/// pro only; orange = ours only) with its size.
pub fn compare(ours: &[Cmd], pro: &[Cmd], fit: bool) -> (Report, Vec<u8>, usize, usize) {
    let (bo, bp) = (stitch_box(ours), stitch_box(pro));
    let scale = if fit && bo.width() > 0.0 && bp.width() > 0.0 {
        ((bp.width() / bo.width()) + (bp.height() / bo.height().max(1e-9))) / 2.0
    } else {
        1.0
    };
    let pad = 2.0;
    let w = ((bp.width().max(bo.width() * scale) + 2.0 * pad) / CELL).ceil() as usize + 1;
    let h = ((bp.height().max(bo.height() * scale) + 2.0 * pad) / CELL).ceil() as usize + 1;
    let (w, h) = (w.min(4000), h.min(4000));
    // both centred in the same frame
    let frame_c = Pt::new(w as f64 * CELL / 2.0, h as f64 * CELL / 2.0);
    let po = bp.center().sub(frame_c);
    let oo = Pt::new(bo.center().x - frame_c.x / scale, bo.center().y - frame_c.y / scale);
    let rp = raster(pro, po, 1.0, w, h);
    let ro = raster(ours, oo, scale, w, h);

    // stitch direction compared over 1 mm blocks (single cells are noisy:
    // underlay, travel runs and the needle points themselves)
    const B: usize = 5;
    let (bw, bh) = (w.div_ceil(B), h.div_ceil(B));
    let mut bo_dir = vec![(0.0, 0.0); bw * bh];
    let mut bp_dir = vec![(0.0, 0.0); bw * bh];
    for y in 0..h {
        for x in 0..w {
            let i = y * w + x;
            if ro.cover[i] && rp.cover[i] {
                let bi = (y / B) * bw + x / B;
                bo_dir[bi].0 += ro.dir[i].0;
                bo_dir[bi].1 += ro.dir[i].1;
                bp_dir[bi].0 += rp.dir[i].0;
                bp_dir[bi].1 += rp.dir[i].1;
            }
        }
    }
    let block_diff: Vec<Option<f64>> = (0..bw * bh)
        .map(|bi| {
            let (u, v) = (bo_dir[bi], bp_dir[bi]);
            let (lu, lv) = ((u.0 * u.0 + u.1 * u.1).sqrt(), (v.0 * v.0 + v.1 * v.1).sqrt());
            (lu > 1e-6 && lv > 1e-6).then(|| {
                let cos = ((u.0 * v.0 + u.1 * v.1) / (lu * lv)).clamp(-1.0, 1.0);
                cos.acos().to_degrees() / 2.0 // back from doubled angles
            })
        })
        .collect();

    let (mut both, mut only_p, mut only_o) = (0usize, 0usize, 0usize);
    let (mut adiff, mut agree, mut nd) = (0.0, 0usize, 0usize);
    let mut img = vec![0u8; w * h * 4];
    for i in 0..w * h {
        let (a, b) = (ro.cover[i], rp.cover[i]);
        let px = match (a, b) {
            (true, true) => {
                both += 1;
                let mut px = [170, 170, 170, 255];
                if let Some(d) = block_diff[((i / w) / B) * bw + (i % w) / B] {
                    adiff += d;
                    nd += 1;
                    if d <= 20.0 {
                        agree += 1;
                    } else {
                        // stitches run a different way here: red, stronger the further off
                        let k = ((d - 20.0) / 50.0).clamp(0.0, 1.0);
                        px = [(200.0 + 30.0 * k) as u8, (150.0 - 110.0 * k) as u8, (150.0 - 110.0 * k) as u8, 255];
                    }
                }
                px
            }
            (false, true) => {
                only_p += 1;
                [40, 110, 230, 255]
            }
            (true, false) => {
                only_o += 1;
                [240, 140, 30, 255]
            }
            _ => [255, 255, 255, 255],
        };
        img[i * 4..i * 4 + 4].copy_from_slice(&px);
    }
    let cell = CELL * CELL;
    let pro_n = (both + only_p).max(1) as f64;
    let ours_n = (both + only_o).max(1) as f64;
    let rep = Report {
        ours: stats(ours),
        pro: stats(pro),
        ours_area: (both + only_o) as f64 * cell,
        pro_area: (both + only_p) as f64 * cell,
        overlap: both as f64 / (both + only_p + only_o).max(1) as f64,
        missing: only_p as f64 / pro_n,
        extra: only_o as f64 / ours_n,
        angle_diff_deg: if nd > 0 { adiff / nd as f64 } else { 0.0 },
        angle_agree: if nd > 0 { agree as f64 / nd as f64 } else { 0.0 },
        scale,
    };
    (rep, img, w, h)
}

impl Report {
    /// Plain-language summary lines.
    pub fn lines(&self) -> Vec<String> {
        let (o, p) = (&self.ours, &self.pro);
        let pct = |a: f64, b: f64| if b > 0.0 { (a - b) / b * 100.0 } else { 0.0 };
        vec![
            format!("Size: ours {:.1} x {:.1} mm, pro {:.1} x {:.1} mm (ours scaled x{:.3} to line up)", o.width_mm, o.height_mm, p.width_mm, p.height_mm, self.scale),
            format!("Stitches: ours {} vs pro {} ({:+.0}%)", o.stitches, p.stitches, pct(o.stitches as f64, p.stitches as f64)),
            format!("Trims: ours {} vs pro {} · stops: ours {} vs pro {} · jumps: ours {} vs pro {}", o.trims, p.trims, o.stops, p.stops, o.jumps, p.jumps),
            format!("Thread: ours {:.1} m vs pro {:.1} m · mean stitch {:.2} vs {:.2} mm", o.thread_m, p.thread_m, o.mean_stitch_mm, p.mean_stitch_mm),
            format!("Short (<1 mm): ours {:.1}% vs pro {:.1}% · long (>7 mm): ours {:.1}% vs pro {:.1}%", o.short_pct, p.short_pct, o.long_pct, p.long_pct),
            format!("Coverage: {:.0}% shared · {:.0}% of the pro area left bare by ours · {:.0}% of ours outside the pro area", self.overlap * 100.0, self.missing * 100.0, self.extra * 100.0),
            format!("Direction: {:.0}% of the shared area within 20° of the pro file (mean difference {:.0}°)", self.angle_agree * 100.0, self.angle_diff_deg),
        ]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rows(angle_vertical: bool, n: usize) -> Vec<Cmd> {
        let mut c = vec![Cmd::Color(0)];
        for i in 0..n {
            let t = i as f64 * 0.4;
            let (a, b) = if angle_vertical {
                (Pt::new(t, 0.0), Pt::new(t, 10.0))
            } else {
                (Pt::new(0.0, t), Pt::new(10.0, t))
            };
            if i % 2 == 0 {
                c.push(Cmd::Stitch(a));
                c.push(Cmd::Stitch(b));
            } else {
                c.push(Cmd::Stitch(b));
                c.push(Cmd::Stitch(a));
            }
        }
        c.push(Cmd::End);
        c
    }

    #[test]
    fn same_file_matches_itself() {
        let a = rows(false, 26);
        let (r, _, _, _) = compare(&a, &a, true);
        assert!(r.overlap > 0.97, "{}", r.overlap);
        assert!(r.angle_agree > 0.95);
    }

    #[test]
    fn crossed_directions_are_reported() {
        let (r, _, _, _) = compare(&rows(true, 26), &rows(false, 26), true);
        assert!(r.overlap > 0.8);
        assert!(r.angle_diff_deg > 60.0, "{}", r.angle_diff_deg);
    }
}
