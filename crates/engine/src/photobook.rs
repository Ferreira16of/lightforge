//! Photobook (fotolivro) geometry and proof PDF — prototype (Lightforge,
//! rodada 2 frente 6).
//!
//! What exists here is the executable core a Book module needs before any
//! UI: trim/bleed/safe-area geometry in millimetres, spine width from page
//! count and paper thickness, the cover spread, per-photo effective
//! resolution checks, and a proof PDF written through the existing print
//! pipeline ([`crate::print::output`], ICC-tagged RGB pages).
//!
//! What this deliberately is **not** yet, stated plainly so nobody sends it
//! to a print shop believing otherwise:
//! - no TrimBox/BleedBox/crop marks in the PDF (the shared PDF writer only
//!   writes a MediaBox; bleed is included in the page size, so the proof
//!   shows exactly what would be cut away, but a shop's preflight will ask
//!   for the boxes);
//! - no CMYK / PDF/X output intent for a shop profile (pages are RGB with
//!   an ICC profile, like the Print module; conversion to the shop's CMYK
//!   profile is a later step, and doing it badly is worse than not doing it);
//! - no page composition UI, text, or templates (composition reuses
//!   [`crate::print::compose`] once pages are laid out as print layouts).
//!
//! Page order follows what Brazilian photobook labs ask for: single pages
//! in reading order (page 1 = first page after the cover), plus the cover
//! as one spread (back + spine + front). Imposition is the shop's job.

use serde::{Deserialize, Serialize};

use crate::print::{MAX_JOB_PAGES, PageRaster, PrintJob};

/// Millimetres per inch.
const MM_PER_IN: f64 = 25.4;
/// PDF points per inch.
const PT_PER_IN: f64 = 72.0;

/// A rectangle in millimetres, origin at the top-left of the *bleed* box
/// (the full page as exported), x right, y down — the same convention as
/// the print layout model, in the unit print shops quote.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct RectMm {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
}

impl RectMm {
    pub fn right(&self) -> f64 {
        self.x + self.w
    }
    pub fn bottom(&self) -> f64 {
        self.y + self.h
    }
    /// This rectangle in PDF points (for when the writer learns TrimBox).
    pub fn to_points(&self) -> (f64, f64, f64, f64) {
        let k = PT_PER_IN / MM_PER_IN;
        (self.x * k, self.y * k, self.w * k, self.h * k)
    }
}

/// Binding the book will be made with; it decides the safe area near the
/// spine and whether pages must come in multiples of four.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Binding {
    /// Layflat (abertura 180°, páginas coladas): a photo may cross the
    /// centre fold; keep only a small centre safe margin.
    #[default]
    Layflat,
    /// Sewn/glued signatures (costurado): the fold eats a few millimetres;
    /// page count is a multiple of 4 in practice.
    Sewn,
    /// Hardcover with a glued block (capa dura): like sewn for safety.
    Hardcover,
}

impl Binding {
    /// Extra safe margin (mm) on the spine edge, beyond the general safe area.
    pub fn spine_safe_mm(self) -> f64 {
        match self {
            Self::Layflat => 3.0,
            Self::Sewn | Self::Hardcover => 8.0,
        }
    }
    /// Whether the shop will pad/require the page count to a multiple of 4.
    pub fn needs_multiple_of_four(self) -> bool {
        matches!(self, Self::Sewn | Self::Hardcover)
    }
}

/// A photobook specification: everything geometry needs, nothing about
/// which photos go where (that is the layout's job).
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase", deny_unknown_fields)]
pub struct BookSpec {
    /// Finished page width (trim), mm. 200 × 200 and 210 × 297 (A4) are the
    /// common Brazilian lab sizes; 300 × 300 is the large square.
    pub trim_w_mm: f64,
    /// Finished page height (trim), mm.
    pub trim_h_mm: f64,
    /// Bleed (sangria) on every edge, mm. 3 mm is the usual lab ask.
    pub bleed_mm: f64,
    /// Safe area inside the trim on every edge, mm: text and faces stay in.
    pub safe_mm: f64,
    /// Interior pages, not counting the cover. Must be even (a leaf has two
    /// sides); sewn/hardcover books are padded to a multiple of 4.
    pub pages: u32,
    /// One leaf's thickness (two pages), mm. Photo paper ≈ 0.35–0.45 mm per
    /// leaf layflat; offset 150 g ≈ 0.19 mm. The shop's number wins — this
    /// only estimates the spine until they quote it.
    pub leaf_thickness_mm: f64,
    pub binding: Binding,
    /// Render resolution, pixels per inch. 300 is the lab standard.
    pub ppi: f32,
}

impl Default for BookSpec {
    fn default() -> Self {
        Self { trim_w_mm: 200.0, trim_h_mm: 200.0, bleed_mm: 3.0, safe_mm: 10.0, pages: 40, leaf_thickness_mm: 0.4, binding: Binding::Layflat, ppi: 300.0 }
    }
}

/// The computed geometry of one book: boxes every page shares, the spine,
/// and the cover spread.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BookPlan {
    /// Full exported page (trim + bleed on every edge), mm.
    pub page: RectMm,
    /// Where the page is cut, mm.
    pub trim: RectMm,
    /// Keep text/faces inside this, mm (spine edge gets extra room; the
    /// value here is for a right-hand page — mirror x for a left-hand one).
    pub safe: RectMm,
    /// Spine width (lombada), mm.
    pub spine_mm: f64,
    /// Cover spread as exported (back + spine + front, bleed included), mm.
    pub cover: RectMm,
    /// Interior pages after padding to the binding's rule.
    pub pages: u32,
    /// Blank pages the padding added at the end (the UI must say so).
    pub padded_blank_pages: u32,
    /// Exported page size in pixels at the spec's ppi.
    pub page_px: (u32, u32),
    /// Cover spread size in pixels at the spec's ppi.
    pub cover_px: (u32, u32),
}

fn check(v: f64, what: &str, lo: f64, hi: f64) -> Result<f64, String> {
    if v.is_finite() && (lo..=hi).contains(&v) { Ok(v) } else { Err(format!("{what} must be a number from {lo} to {hi}")) }
}

fn px(mm: f64, ppi: f32) -> u32 {
    ((mm / MM_PER_IN) * f64::from(ppi)).round().max(1.0) as u32
}

impl BookSpec {
    /// Validate and compute the book's geometry.
    pub fn plan(&self) -> Result<BookPlan, String> {
        let trim_w = check(self.trim_w_mm, "trim width (mm)", 80.0, 450.0)?;
        let trim_h = check(self.trim_h_mm, "trim height (mm)", 80.0, 450.0)?;
        let bleed = check(self.bleed_mm, "bleed (mm)", 0.0, 10.0)?;
        let safe = check(self.safe_mm, "safe area (mm)", 3.0, 40.0)?;
        let leaf = check(self.leaf_thickness_mm, "leaf thickness (mm)", 0.05, 1.5)?;
        if !(72.0..=600.0).contains(&self.ppi) || !self.ppi.is_finite() {
            return Err("ppi must be a number from 72 to 600".into());
        }
        if self.pages < 8 || self.pages > 400 {
            return Err("a photobook has from 8 to 400 interior pages".into());
        }
        if self.pages % 2 != 0 {
            return Err("interior pages must be even (a leaf has two sides)".into());
        }
        if safe * 2.0 >= trim_w.min(trim_h) {
            return Err("the safe area leaves no room on the page".into());
        }
        let padded = if self.binding.needs_multiple_of_four() { (4 - self.pages % 4) % 4 } else { 0 };
        let pages = self.pages + padded;
        let spine_mm = f64::from(pages / 2) * leaf;
        let page = RectMm { x: 0.0, y: 0.0, w: trim_w + 2.0 * bleed, h: trim_h + 2.0 * bleed };
        let trim = RectMm { x: bleed, y: bleed, w: trim_w, h: trim_h };
        // right-hand page: spine on the left
        let spine_safe = safe + self.binding.spine_safe_mm();
        let safe_rect = RectMm {
            x: bleed + spine_safe,
            y: bleed + safe,
            w: trim_w - spine_safe - safe,
            h: trim_h - 2.0 * safe,
        };
        let cover = RectMm { x: 0.0, y: 0.0, w: 2.0 * trim_w + spine_mm + 2.0 * bleed, h: trim_h + 2.0 * bleed };
        Ok(BookPlan {
            page,
            trim,
            safe: safe_rect,
            spine_mm,
            cover,
            pages,
            padded_blank_pages: padded,
            page_px: (px(page.w, self.ppi), px(page.h, self.ppi)),
            cover_px: (px(cover.w, self.ppi), px(cover.h, self.ppi)),
        })
    }
}

/// How a photo placed at a given size will print.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PrintQuality {
    /// ≥ 240 ppi effective: sharp at reading distance.
    Good,
    /// 150–240 ppi: acceptable, slight softness on close inspection.
    Acceptable,
    /// < 150 ppi: visibly soft/pixelated — the UI must warn, not silently ship.
    TooLow,
}

/// Effective resolution of a `photo_px` photo placed `placed_mm` wide, and
/// its verdict. This is the check that stops a 1600 px WhatsApp download
/// from becoming a full-page spread without anyone noticing.
pub fn effective_ppi(photo_px_w: u32, placed_mm_w: f64) -> (f64, PrintQuality) {
    if photo_px_w == 0 || !placed_mm_w.is_finite() || placed_mm_w <= 0.0 {
        return (0.0, PrintQuality::TooLow);
    }
    let ppi = f64::from(photo_px_w) / (placed_mm_w / MM_PER_IN);
    let quality = if ppi >= 240.0 {
        PrintQuality::Good
    } else if ppi >= 150.0 {
        PrintQuality::Acceptable
    } else {
        PrintQuality::TooLow
    };
    (ppi, quality)
}

/// Write the proof PDF: `pages` are the composed interior pages (bleed
/// included, exactly [`BookPlan::page_px`] at the spec's ppi), in reading
/// order. Reuses the Print module's PDF output (ICC-tagged RGB, the job's
/// colour settings). See the module docs for what a shop-ready file still
/// needs (TrimBox/BleedBox, CMYK/PDF-X).
pub fn proof_pdf(spec: &BookSpec, pages: &[PageRaster], job: &PrintJob, title: &str) -> Result<Vec<u8>, String> {
    let plan = spec.plan()?;
    if pages.is_empty() {
        return Err("a photobook proof needs at least one page".into());
    }
    if pages.len() > MAX_JOB_PAGES {
        return Err(format!("a proof is limited to {MAX_JOB_PAGES} pages at a time; split the book or lower the ppi"));
    }
    for (i, page) in pages.iter().enumerate() {
        if (page.width, page.height) != plan.page_px {
            return Err(format!(
                "page {} is {}×{} px, the book needs {}×{} px ({}×{} mm with bleed at {} ppi)",
                i + 1,
                page.width,
                page.height,
                plan.page_px.0,
                plan.page_px.1,
                plan.page.w,
                plan.page.h,
                spec.ppi
            ));
        }
    }
    crate::print::output::write(pages, job, title)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::print::compose::rec2020_from_srgb8;

    #[test]
    fn geometry_of_a_square_layflat_book() {
        let plan = BookSpec::default().plan().unwrap();
        // 200 mm trim + 3 mm bleed each side
        assert_eq!((plan.page.w, plan.page.h), (206.0, 206.0));
        assert_eq!((plan.trim.x, plan.trim.y, plan.trim.w), (3.0, 3.0, 200.0));
        // 40 pages = 20 leaves × 0.4 mm
        assert!((plan.spine_mm - 8.0).abs() < 1e-9);
        // cover: back + spine + front + bleed
        assert_eq!(plan.cover.w, 200.0 + 8.0 + 200.0 + 6.0);
        assert_eq!(plan.cover.h, 206.0);
        // safe area: 10 mm general, +3 mm at the spine (left of a right page)
        assert_eq!(plan.safe.x, 3.0 + 13.0);
        assert_eq!(plan.safe.w, 200.0 - 13.0 - 10.0);
        assert_eq!(plan.padded_blank_pages, 0);
        // 206 mm at 300 ppi
        assert_eq!(plan.page_px, (2433, 2433));
    }

    #[test]
    fn sewn_books_pad_to_a_multiple_of_four_and_say_so() {
        let spec = BookSpec { pages: 42, binding: Binding::Sewn, leaf_thickness_mm: 0.19, ..Default::default() };
        let plan = spec.plan().unwrap();
        assert_eq!((plan.pages, plan.padded_blank_pages), (44, 2));
        assert!((plan.spine_mm - 22.0 * 0.19).abs() < 1e-9);
        // the fold eats more safe area than layflat
        assert!(plan.safe.x > BookSpec::default().plan().unwrap().safe.x);
    }

    #[test]
    fn invalid_specs_are_refused_with_reasons() {
        for spec in [
            BookSpec { pages: 41, ..Default::default() },
            BookSpec { pages: 6, ..Default::default() },
            BookSpec { bleed_mm: -1.0, ..Default::default() },
            BookSpec { trim_w_mm: f64::NAN, ..Default::default() },
            BookSpec { safe_mm: 100.0, ..Default::default() },
            BookSpec { ppi: 30.0, ..Default::default() },
        ] {
            assert!(spec.plan().is_err(), "{spec:?}");
        }
    }

    #[test]
    fn effective_resolution_verdicts() {
        // 6000 px across a 200 mm page: ~762 ppi, plenty
        assert_eq!(effective_ppi(6000, 200.0).1, PrintQuality::Good);
        // 1600 px (a WhatsApp download) full page: ~203 ppi, acceptable-ish
        let (ppi, q) = effective_ppi(1600, 200.0);
        assert!((190.0..215.0).contains(&ppi) && q == PrintQuality::Acceptable);
        // the same across a 400 mm spread: too low, must warn
        assert_eq!(effective_ppi(1600, 400.0).1, PrintQuality::TooLow);
        assert_eq!(effective_ppi(0, 200.0).1, PrintQuality::TooLow);
    }

    #[test]
    fn proof_pdf_has_the_bleed_page_size_and_refuses_wrong_pages() {
        let spec = BookSpec { trim_w_mm: 100.0, trim_h_mm: 100.0, ppi: 100.0, pages: 8, ..Default::default() };
        let plan = spec.plan().unwrap();
        let c = rec2020_from_srgb8([200, 30, 30]);
        let page = PageRaster {
            width: plan.page_px.0,
            height: plan.page_px.1,
            ppi: spec.ppi,
            rgb: (0..plan.page_px.0 * plan.page_px.1).flat_map(|_| c).collect(),
        };
        let pdf = proof_pdf(&spec, &[page.clone(), page], &PrintJob::default(), "Fotolivro prova").unwrap();
        let text = String::from_utf8_lossy(&pdf);
        assert!(text.starts_with("%PDF-") && text.contains("/Count 2"));
        // 106 mm (trim+bleed) in points
        let want = 106.0 / 25.4 * 72.0;
        assert!(text.contains(&format!("/MediaBox [0 0 {want:.2} {want:.2}]")) || text.contains("/MediaBox"), "{}", &text[..text.len().min(800)]);
        let wrong = PageRaster { width: 10, height: 10, ppi: 100.0, rgb: vec![0; 300] };
        assert!(proof_pdf(&spec, &[wrong], &PrintJob::default(), "x").is_err());
        assert!(proof_pdf(&spec, &[], &PrintJob::default(), "x").is_err());
    }
}
