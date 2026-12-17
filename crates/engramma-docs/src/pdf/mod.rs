// SPDX-License-Identifier: Apache-2.0

//! PDF text reader backed by `hayro-interpret` (isolated behind this module).
//!
//! Ported from the `v077a` benchmark (`spikes/prova-letture/src/pdf/hayro_be.rs`):
//! implements [`hayro_interpret::Device`] to capture each glyph's rendered
//! top-left coordinates, advance width, font height, and Unicode mapping, then
//! reconstructs reading-order lines and blocks via [`lines`]. Pages with no
//! text glyphs are recorded in [`ReadDocument::pages_without_text`] and emit no
//! blocks.

mod lines;

use std::path::Path;
use std::sync::Arc;

use hayro_interpret::font::{Glyph as HayroGlyph, GlyphRun};
use hayro_interpret::hayro_cmap::BfString;
use hayro_interpret::hayro_syntax::Pdf;
use hayro_interpret::kurbo::{Affine, BezPath, Point, Rect};
use hayro_interpret::{
    BlendMode, ClipPath, Context as InterpretContext, Device, DrawMode, DrawProps, Image,
    ImageDrawProps, InterpreterCache, InterpreterSettings, SoftMask, interpret_page,
};

use crate::{Anchor, Block, PageKind, ReadDocument, ReadError};
use lines::{FontStyle, Glyph, Line, group_lines_into_blocks, lines_from_glyphs};

const READER_ID: &str = "pdf-text@5";

struct GlyphExtractor {
    page_transform: Affine,
    glyphs: Vec<Glyph>,
    clips: Vec<Option<Rect>>,
    bounds: Rect,
    graphic: bool,
    // Coarse union avoids double counting overlapping images and supports tiled scans.
    raster: [u16; 16],
}

impl Device<'_> for GlyphExtractor {
    fn draw_path(&mut self, _: &BezPath, _: DrawProps<'_>, _: &DrawMode) {
        self.graphic = true;
    }
    fn push_clip_path(&mut self, _: &ClipPath) {
        self.clips.push(self.clips.last().copied().flatten());
    }

    fn push_clip_rect(&mut self, rect: &Rect) {
        let bounds = self.page_transform.transform_rect_bbox(*rect);
        let clipped = self
            .clips
            .last()
            .copied()
            .flatten()
            .map_or(bounds, |outer| outer.intersect(bounds));
        self.clips.push(Some(clipped));
    }
    fn push_transparency_group(
        &mut self,
        _: f32,
        _: Option<SoftMask<'_>>,
        _: BlendMode,
        _: bool,
        _: bool,
    ) {
    }
    fn pop_clip(&mut self) {
        self.clips.pop();
    }
    fn pop_transparency_group(&mut self) {}
    fn draw_image(&mut self, image: Image<'_, '_>, props: ImageDrawProps<'_>) {
        self.graphic = true;
        let Image::Raster(img) = image else {
            return;
        };
        if img.width() < 16 || img.height() < 16 {
            return;
        }
        let transform = self.page_transform
            * props.transform
            * Affine::scale_non_uniform(img.width().into(), img.height().into());
        let area = transform
            .transform_rect_bbox(Rect::new(0., 0., 1., 1.))
            .intersect(self.clips.last().copied().flatten().unwrap_or(self.bounds));
        let dx = self.bounds.width() / 16.;
        let dy = self.bounds.height() / 16.;
        if area.width() < dx || area.height() < dy {
            return;
        }
        let inverse = transform.inverse();
        for (row, bits) in self.raster.iter_mut().enumerate() {
            for col in 0..16 {
                let p = Point::new((f64::from(col) + 0.5) * dx, (row as f64 + 0.5) * dy);
                if area.contains(p) && Rect::new(0., 0., 1., 1.).contains(inverse * p) {
                    *bits |= 1 << col;
                }
            }
        }
    }

    fn draw_glyph_run(
        &mut self,
        glyph_run: &GlyphRun<'_, '_>,
        props: DrawProps<'_>,
        draw_mode: &DrawMode,
    ) {
        let stroked = matches!(
            draw_mode,
            DrawMode::Stroke(_) | DrawMode::FillAndStroke(_, _)
        );
        for glyph in glyph_run.glyphs() {
            let transform = self.page_transform * props.transform * glyph.transform();
            let pos = transform * Point::ZERO;
            let coeffs = transform.as_coeffs();
            let scale_x = coeffs[0].hypot(coeffs[1]);
            let scale_y = coeffs[2].hypot(coeffs[3]);
            // `glyph.transform()` already scales by `1 / UNITS_PER_EM` (1/1000),
            // while `advance_width()` is in 1000-EM units: in points it is `adv * scale_x`.
            let (adv, font_key) = match &**glyph {
                HayroGlyph::Outline(o) => (
                    f64::from(o.advance_width().unwrap_or(500.0)),
                    o.identifier().font_key(),
                ),
                HayroGlyph::Type3(t3) => (f64::from(t3.advance_width().unwrap_or(500.0)), 0),
            };
            let font_style = FontStyle { font_key, stroked };
            let height = (scale_y * 1000.0).max(1.0);
            let adv_pt = adv * scale_x;
            // Many forms draw overflow text outside the visible cell.
            // Test the centre of the glyph before merging nearby baselines.
            let centre = transform * Point::new(adv * 0.5, 300.0);
            let clip = self.clips.last().copied().flatten();
            if clip.is_some_and(|r| !r.contains(centre)) {
                continue;
            }
            let (chars, mapped): (Vec<char>, bool) = match glyph.as_unicode() {
                Some(BfString::Char(c)) => (vec![c], true),
                Some(BfString::String(s)) => (s.chars().collect(), true),
                None => (vec!['\u{FFFD}'], false),
            };
            let n = chars.len().max(1);
            for (k, ch) in chars.into_iter().enumerate() {
                self.glyphs.push(Glyph {
                    x: pos.x + adv_pt * k as f64 / n as f64,
                    y: pos.y,
                    dx: adv_pt / n as f64,
                    height,
                    ch,
                    font_style,
                    mapped,
                    cell: clip.filter(|r| r.height() <= 1.8 * height),
                });
            }
        }
    }
}

fn classify(lines: &[Line], height: f64, graphic: bool, raster: [u16; 16]) -> PageKind {
    // At least 60% of the page. A short central title alone is not a footer.
    let large = raster.iter().map(|row| row.count_ones()).sum::<u32>() >= 154;
    if lines.is_empty() {
        if large {
            PageKind::Scan
        } else if graphic {
            PageKind::Graphic
        } else {
            PageKind::Blank
        }
    } else if large
        && lines
            .iter()
            .all(|l| l.y1 <= height * 0.12 || l.y0 >= height * 0.88)
        && lines.iter().map(|l| l.text.chars().count()).sum::<usize>() <= 64
    {
        PageKind::Marginal
    } else {
        PageKind::Digital
    }
}

/// Read all pages of the PDF at `path`, enforcing `max_pages` before
/// interpreting any page.
pub(crate) fn read(path: &Path, max_pages: u32) -> Result<ReadDocument, ReadError> {
    let data = Arc::new(std::fs::read(path)?);
    let pdf = Pdf::new(data).map_err(|e| ReadError::Malformed(format!("invalid PDF: {e:?}")))?;
    let pages = pdf.pages();
    let total_pages = u32::try_from(pages.len()).unwrap_or(u32::MAX);
    if total_pages > max_pages {
        return Err(ReadError::TooManyPages {
            pages: total_pages,
            max: max_pages,
        });
    }

    let title = pdf
        .metadata()
        .title
        .as_deref()
        .and_then(decode_pdf_text_string);

    let cache = InterpreterCache::new();
    let mut extracted_pages: Vec<(u32, f32, f32, Vec<Line>)> = Vec::with_capacity(pages.len());
    let mut font_height_weights: Vec<(f64, usize)> = Vec::new();
    let mut page_kinds = Vec::new();
    let mut pages_without_text = Vec::new();

    for (idx, page) in pages.iter().enumerate() {
        let page_num = idx as u32 + 1;
        let (w, h) = page.render_dimensions();
        let settings = InterpreterSettings::default();
        let mut ctx = InterpretContext::new(
            Affine::IDENTITY,
            Rect::new(0.0, 0.0, f64::from(w), f64::from(h)),
            &cache,
            pdf.xref(),
            settings,
        );
        // `initial_transform(true)` handles CropBox origin, Y-axis flip to
        // top-left, and `/Rotate` (90/180/270), reducing to the exact vertical
        // flip used in the benchmark on standard zero-origin unrotated pages.
        let page_transform = Affine::new(page.initial_transform(true).as_coeffs());
        let mut extractor = GlyphExtractor {
            page_transform,
            glyphs: Vec::new(),
            clips: Vec::new(),
            bounds: Rect::new(0., 0., w.into(), h.into()),
            graphic: false,
            raster: [0; 16],
        };
        interpret_page(page, &mut ctx, &mut extractor);

        let page_lines = lines_from_glyphs(extractor.glyphs);
        page_kinds.push(classify(
            &page_lines,
            h.into(),
            extractor.graphic,
            extractor.raster,
        ));
        if page_lines.is_empty() {
            pages_without_text.push(page_num);
        } else {
            for line in &page_lines {
                let weight = line.text.chars().count().max(1);
                font_height_weights.push((line.font_height, weight));
            }
            extracted_pages.push((page_num, w, h, page_lines));
        }
    }

    // Character-weighted median line font height approximates body text size
    // even on short pages with a single heading and one paragraph line.
    let body_font_height = weighted_median_height(&mut font_height_weights);

    let mut blocks = Vec::new();
    let mut current_section: Option<String> = None;
    let mut order: u32 = 0;

    for (page_num, w, h, page_lines) in extracted_pages {
        let page_blocks = group_lines_into_blocks(&page_lines, body_font_height);
        for pb in page_blocks {
            if let Some(heading) = pb.heading_title {
                current_section = Some(heading);
            }
            let bbox = normalise_bbox(pb.x0, pb.y0, pb.x1, pb.y1, w, h);
            blocks.push(Block {
                kind: pb.kind,
                text: pb.text,
                anchor: Anchor {
                    page: Some(page_num),
                    bbox,
                    locator: match pb.kind {
                        crate::BlockKind::Field => Some(format!("field:{order}")),
                        crate::BlockKind::Table => Some(format!("table:{order}")),
                        _ => None,
                    },
                    order,
                },
                section: current_section.clone(),
            });
            order = order.saturating_add(1);
        }
    }

    Ok(ReadDocument {
        title,
        lang: None,
        pages: Some(total_pages),
        blocks,
        pages_without_text,
        page_kinds,
        reader: READER_ID.to_string(),
    })
}

fn weighted_median_height(entries: &mut [(f64, usize)]) -> f64 {
    if entries.is_empty() {
        return 12.0;
    }
    entries.sort_by(|a, b| a.0.total_cmp(&b.0));
    let total: usize = entries.iter().map(|(_, w)| *w).sum();
    let half = total / 2;
    let mut acc: usize = 0;
    for &(h, w) in entries.iter() {
        acc += w;
        if acc >= half {
            return h;
        }
    }
    entries.last().map(|&(h, _)| h).unwrap_or(12.0)
}

fn round_coord(v: f64) -> f64 {
    let r = (v * 10_000.0).round() / 10_000.0;
    if r == 0.0 { 0.0 } else { r }
}

fn normalise_bbox(x0: f64, y0: f64, x1: f64, y1: f64, w: f32, h: f32) -> Option<[f64; 4]> {
    if !w.is_finite() || !h.is_finite() || w <= 0.0 || h <= 0.0 {
        return None;
    }
    let wf = f64::from(w);
    let hf = f64::from(h);
    let nx0 = round_coord((x0 / wf).clamp(0.0, 1.0));
    let ny0 = round_coord((y0 / hf).clamp(0.0, 1.0));
    let nx1 = round_coord((x1 / wf).clamp(0.0, 1.0));
    let ny1 = round_coord((y1 / hf).clamp(0.0, 1.0));
    Some([nx0.min(nx1), ny0.min(ny1), nx0.max(nx1), ny0.max(ny1)])
}

/// Decode a PDF text string from `/Info`: UTF-16BE (`FE FF`), UTF-16LE
/// (`FF FE`), UTF-8 (`EF BB BF` or valid UTF-8), or PDFDocEncoding/Latin-1.
fn decode_pdf_text_string(bytes: &[u8]) -> Option<String> {
    let raw = if let Some(rest) = bytes.strip_prefix(&[0xFE, 0xFF]) {
        let units: Vec<u16> = rest
            .chunks_exact(2)
            .map(|c| u16::from_be_bytes([c[0], c[1]]))
            .collect();
        String::from_utf16_lossy(&units)
    } else if let Some(rest) = bytes.strip_prefix(&[0xFF, 0xFE]) {
        let units: Vec<u16> = rest
            .chunks_exact(2)
            .map(|c| u16::from_le_bytes([c[0], c[1]]))
            .collect();
        String::from_utf16_lossy(&units)
    } else if let Some(rest) = bytes.strip_prefix(&[0xEF, 0xBB, 0xBF]) {
        String::from_utf8_lossy(rest).into_owned()
    } else if let Ok(s) = std::str::from_utf8(bytes) {
        s.to_string()
    } else {
        bytes.iter().map(|&b| char::from(b)).collect()
    };
    let trimmed = raw.trim();
    (!trimmed.is_empty()).then(|| trimmed.to_string())
}
