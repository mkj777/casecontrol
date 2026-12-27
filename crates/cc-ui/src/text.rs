//! Text through DirectWrite.
//!
//! Windows does the hard parts: line breaking, shaping, font fallback and the glyph shapes. This module asks for a
//! paragraph once, keeps the positioned glyphs, and keeps every glyph's ClearType coverage as a mask the canvas blends.
//! Unsafe because every DirectWrite call is.
#![allow(unsafe_code)]

use std::cell::RefCell;
use std::collections::HashMap;
use std::ffi::c_void;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::mem::ManuallyDrop;
use std::rc::Rc;

use windows::Win32::Graphics::DirectWrite::{
    DWRITE_FACTORY_TYPE_SHARED, DWRITE_FONT_FEATURE, DWRITE_FONT_FEATURE_TAG_TABULAR_FIGURES,
    DWRITE_FONT_METRICS, DWRITE_FONT_STRETCH_NORMAL, DWRITE_FONT_STYLE_NORMAL, DWRITE_FONT_WEIGHT_NORMAL,
    DWRITE_FONT_WEIGHT_SEMI_BOLD, DWRITE_GLYPH_RUN, DWRITE_GLYPH_RUN_DESCRIPTION, DWRITE_HIT_TEST_METRICS,
    DWRITE_LINE_SPACING_METHOD_UNIFORM, DWRITE_MATRIX, DWRITE_MEASURING_MODE, DWRITE_MEASURING_MODE_NATURAL,
    DWRITE_RENDERING_MODE_NATURAL_SYMMETRIC, DWRITE_STRIKETHROUGH, DWRITE_TEXT_METRICS, DWRITE_TEXT_RANGE,
    DWRITE_TEXTURE_CLEARTYPE_3x1, DWRITE_TRIMMING, DWRITE_TRIMMING_GRANULARITY_CHARACTER, DWRITE_UNDERLINE,
    DWRITE_WORD_WRAPPING_EMERGENCY_BREAK, DWRITE_WORD_WRAPPING_NO_WRAP, DWriteCreateFactory, IDWriteFactory,
    IDWriteFontCollection, IDWriteFontFace, IDWriteInlineObject, IDWritePixelSnapping_Impl,
    IDWriteTextFormat, IDWriteTextLayout, IDWriteTextRenderer, IDWriteTextRenderer_Impl, IDWriteTypography,
};
use windows::Win32::UI::WindowsAndMessaging::{
    FE_FONTSMOOTHINGCLEARTYPE, SPI_GETFONTSMOOTHINGTYPE, SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS,
    SystemParametersInfoW,
};
use windows::core::{BOOL, ComObject, HSTRING, IUnknown, IUnknownImpl, Ref, Result, implement, w};

use crate::canvas::{Canvas, Lcd};
use crate::geom::{Color, Rect};

/// How a text looks.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Font {
    /// Size in logical pixels.
    pub px: u8,
    /// Line height 1.25 instead of 1.5.
    pub tight: bool,
    /// Semibold.
    pub bold: bool,
    /// The monospace family.
    pub mono: bool,
    /// Digits of equal width.
    pub tabular: bool,
}

impl Font {
    /// The regular font at `px`.
    pub const fn px(px: u8) -> Self {
        Self {
            px,
            tight: false,
            bold: false,
            mono: false,
            tabular: false,
        }
    }

    /// Semibold.
    pub const fn bold(mut self) -> Self {
        self.bold = true;
        self
    }

    /// Line height 1.25.
    pub const fn tight(mut self) -> Self {
        self.tight = true;
        self
    }

    /// Monospace.
    pub const fn mono(mut self) -> Self {
        self.mono = true;
        self
    }

    /// Digits of equal width.
    pub const fn tabular(mut self) -> Self {
        self.tabular = true;
        self
    }

    /// Height of one line in logical pixels.
    pub fn line(self) -> f32 {
        f32::from(self.px) * if self.tight { 1.25 } else { 1.5 }
    }
}

/// What happens to text that is wider than its box.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Wrap {
    /// One line, never cut.
    No,
    /// One line, cut with an ellipsis.
    Ellipsis,
    /// New lines between words, inside a word only when it alone is too wide.
    Words,
}

#[derive(Debug)]
struct Run {
    face: u16,
    em: f32,
    y: f32,
    glyphs: Vec<(u16, f32)>,
}

/// A laid out text. Positions are logical pixels from its top left corner.
#[derive(Debug)]
pub struct Paragraph {
    /// Width of the widest line.
    pub w: f32,
    /// Height of all lines.
    pub h: f32,
    /// Width of the widest word.
    pub min_w: f32,
    /// The ellipsis replaced some of the text.
    pub cut: bool,
    runs: Vec<Run>,
    layout: Option<IDWriteTextLayout>,
}

impl Paragraph {
    /// Where the caret stands before the UTF-16 unit `at`.
    pub fn caret(&self, at: usize) -> (f32, f32) {
        let (mut x, mut y) = (0.0, 0.0);
        let mut m = DWRITE_HIT_TEST_METRICS::default();
        if let Some(l) = &self.layout {
            // SAFETY: the out pointers are locals that live through the call.
            let _ = unsafe { l.HitTestTextPosition(at as u32, false, &mut x, &mut y, &mut m) };
        }
        (x, y)
    }

    /// The caret position (in UTF-16 units) closest to a point.
    pub fn position(&self, x: f32, y: f32) -> usize {
        let (mut trailing, mut inside) = (BOOL(0), BOOL(0));
        let mut m = DWRITE_HIT_TEST_METRICS::default();
        if let Some(l) = &self.layout {
            // SAFETY: the out pointers are locals that live through the call.
            let _ = unsafe { l.HitTestPoint(x, y, &mut trailing, &mut inside, &mut m) };
        }
        m.textPosition as usize + if trailing.as_bool() { m.length as usize } else { 0 }
    }

    /// The boxes the UTF-16 range covers, one per line.
    pub fn boxes(&self, from: usize, to: usize) -> Vec<Rect> {
        let mut m = [DWRITE_HIT_TEST_METRICS::default(); 32];
        let mut n = 0;
        if let Some(l) = &self.layout {
            let len = to.saturating_sub(from) as u32;
            // SAFETY: `m` and `n` are locals that live through the call; the slice carries its own length.
            let _ = unsafe { l.HitTestTextRange(from as u32, len, 0.0, 0.0, Some(&mut m), &mut n) };
        }
        m.iter()
            .take(n as usize)
            .map(|m| Rect::new(m.left, m.top, m.width, m.height))
            .collect()
    }
}

/// Receives the glyphs of a layout.
#[implement(IDWriteTextRenderer)]
struct Collect {
    runs: RefCell<Vec<Run>>,
    /// Every font face seen so far; a [`Run`] names its face by index.
    faces: RefCell<Vec<IDWriteFontFace>>,
}

impl IDWritePixelSnapping_Impl for Collect_Impl {
    fn IsPixelSnappingDisabled(&self, _: *const c_void) -> Result<BOOL> {
        Ok(true.into())
    }

    fn GetCurrentTransform(&self, _: *const c_void, transform: *mut DWRITE_MATRIX) -> Result<()> {
        // SAFETY: DirectWrite passes a pointer to a matrix it wants filled.
        unsafe {
            *transform = DWRITE_MATRIX {
                m11: 1.0,
                m22: 1.0,
                ..DWRITE_MATRIX::default()
            };
        }
        Ok(())
    }

    fn GetPixelsPerDip(&self, _: *const c_void) -> Result<f32> {
        Ok(1.0)
    }
}

impl IDWriteTextRenderer_Impl for Collect_Impl {
    fn DrawGlyphRun(
        &self,
        _: *const c_void,
        x: f32,
        y: f32,
        _: DWRITE_MEASURING_MODE,
        run: *const DWRITE_GLYPH_RUN,
        _: *const DWRITE_GLYPH_RUN_DESCRIPTION,
        _: Ref<'_, IUnknown>,
    ) -> Result<()> {
        // SAFETY: DirectWrite passes a run that is valid during this call.
        let run = unsafe { &*run };
        let Some(face) = run.fontFace.as_ref() else {
            return Ok(());
        };
        let n = run.glyphCount as usize;
        if n == 0 {
            return Ok(());
        }
        // SAFETY: both arrays have `glyphCount` entries; a text layout always gives the advances.
        let (ids, advances) = unsafe {
            (
                std::slice::from_raw_parts(run.glyphIndices, n),
                std::slice::from_raw_parts(run.glyphAdvances, n),
            )
        };
        let offsets = if run.glyphOffsets.is_null() {
            &[]
        } else {
            // SAFETY: not null, then it has `glyphCount` entries too.
            unsafe { std::slice::from_raw_parts(run.glyphOffsets, n) }
        };
        let rtl = run.bidiLevel % 2 == 1;
        let mut pen = x;
        let mut glyphs = Vec::with_capacity(n);
        for (i, (&id, &advance)) in ids.iter().zip(advances).enumerate() {
            let shift = offsets.get(i).map_or(0.0, |o| o.advanceOffset);
            if rtl {
                pen -= advance;
                glyphs.push((id, pen - shift));
            } else {
                glyphs.push((id, pen + shift));
                pen += advance;
            }
        }
        let mut faces = self.faces.borrow_mut();
        let known = faces.iter().position(|f| f == face);
        let face = known.unwrap_or_else(|| {
            faces.push(face.clone());
            faces.len() - 1
        });
        self.runs.borrow_mut().push(Run {
            face: face as u16,
            em: run.fontEmSize,
            y,
            glyphs,
        });
        Ok(())
    }

    fn DrawUnderline(
        &self,
        _: *const c_void,
        _: f32,
        _: f32,
        _: *const DWRITE_UNDERLINE,
        _: Ref<'_, IUnknown>,
    ) -> Result<()> {
        Ok(())
    }

    fn DrawStrikethrough(
        &self,
        _: *const c_void,
        _: f32,
        _: f32,
        _: *const DWRITE_STRIKETHROUGH,
        _: Ref<'_, IUnknown>,
    ) -> Result<()> {
        Ok(())
    }

    fn DrawInlineObject(
        &self,
        ctx: *const c_void,
        x: f32,
        y: f32,
        object: Ref<'_, IDWriteInlineObject>,
        sideways: BOOL,
        rtl: BOOL,
        _: Ref<'_, IUnknown>,
    ) -> Result<()> {
        // the ellipsis: it draws its own glyph run into this renderer
        let me: IDWriteTextRenderer = self.to_interface();
        // SAFETY: `object` is the live inline object of the layout being drawn.
        unsafe {
            object.ok()?.Draw(
                Some(ctx),
                &me,
                x,
                y,
                sideways.as_bool(),
                rtl.as_bool(),
                None::<&IUnknown>,
            )
        }
    }
}

struct Glyph {
    left: i32,
    top: i32,
    w: usize,
    data: Box<[u8]>,
}

type Curves = [[u8; 256]; 3];

/// A font family and weight that was resolved once: its text format and its metrics.
struct Format {
    font: Font,
    format: IDWriteTextFormat,
    ellipsis: IDWriteInlineObject,
    /// Ascent and descent in ems.
    ascent: f32,
    descent: f32,
}

/// The fonts, the paragraphs of the last frames and the glyph masks.
pub struct Fonts {
    factory: IDWriteFactory,
    collection: IDWriteFontCollection,
    collect: ComObject<Collect>,
    tabular: IDWriteTypography,
    formats: Vec<Format>,
    paragraphs: HashMap<u64, (Rc<Paragraph>, u32)>,
    glyphs: HashMap<(u16, u16, u8, u32), Glyph>,
    curves: Vec<(Color, Box<Curves>)>,
    cleartype: bool,
    scale: f32,
    frame: u32,
}

impl std::fmt::Debug for Fonts {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Fonts")
            .field("scale", &self.scale)
            .field("paragraphs", &self.paragraphs.len())
            .field("glyphs", &self.glyphs.len())
            .finish_non_exhaustive()
    }
}

impl Fonts {
    /// Loads DirectWrite. `scale` is device pixels per logical pixel.
    pub fn new(scale: f32) -> Result<Self> {
        // SAFETY: plain DirectWrite calls; the out pointers are locals.
        unsafe {
            let factory: IDWriteFactory = DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)?;
            let mut collection = None;
            factory.GetSystemFontCollection(&mut collection, false)?;
            let tabular = factory.CreateTypography()?;
            tabular.AddFontFeature(DWRITE_FONT_FEATURE {
                nameTag: DWRITE_FONT_FEATURE_TAG_TABULAR_FIGURES,
                parameter: 1,
            })?;
            let mut smoothing = 0u32;
            let _ = SystemParametersInfoW(
                SPI_GETFONTSMOOTHINGTYPE,
                0,
                Some((&raw mut smoothing).cast()),
                SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
            );
            Ok(Self {
                factory,
                collection: collection.ok_or_else(windows::core::Error::empty)?,
                collect: ComObject::new(Collect {
                    runs: RefCell::default(),
                    faces: RefCell::default(),
                }),
                tabular,
                formats: Vec::new(),
                paragraphs: HashMap::new(),
                glyphs: HashMap::new(),
                curves: Vec::new(),
                cleartype: smoothing == FE_FONTSMOOTHINGCLEARTYPE,
                scale,
                frame: 0,
            })
        }
    }

    /// Device pixels per logical pixel.
    pub fn scale(&self) -> f32 {
        self.scale
    }

    /// Changes the scale and forgets everything that depends on it.
    pub fn set_scale(&mut self, scale: f32) {
        if self.scale != scale {
            self.scale = scale;
            self.paragraphs.clear();
            self.glyphs.clear();
        }
    }

    /// Starts a frame: paragraphs that were not used for a while go.
    pub fn next_frame(&mut self) {
        self.frame += 1;
        if self.paragraphs.len() > 600 {
            let now = self.frame;
            self.paragraphs.retain(|_, (_, used)| now - *used <= 2);
        }
        if self.glyphs.len() > 4000 {
            self.glyphs.clear();
        }
    }

    fn format(&mut self, font: Font) -> Result<usize> {
        // digits are a feature of the layout, not of the format
        let font = Font {
            tabular: false,
            ..font
        };
        if let Some(i) = self.formats.iter().position(|f| f.font == font) {
            return Ok(i);
        }
        let families = if font.mono {
            [w!("Cascadia Mono"), w!("Consolas")]
        } else {
            [w!("Segoe UI Variable Text"), w!("Segoe UI")]
        };
        let weight = if font.bold {
            DWRITE_FONT_WEIGHT_SEMI_BOLD
        } else {
            DWRITE_FONT_WEIGHT_NORMAL
        };
        // SAFETY: plain DirectWrite calls; the out pointers are locals, the names are static strings.
        unsafe {
            let (mut index, mut found, mut name) = (0, BOOL(0), families[0]);
            for family in families {
                name = family;
                self.collection.FindFamilyName(family, &mut index, &mut found)?;
                if found.as_bool() {
                    break;
                }
            }
            let mut m = DWRITE_FONT_METRICS::default();
            if found.as_bool() {
                self.collection
                    .GetFontFamily(index)?
                    .GetFirstMatchingFont(weight, DWRITE_FONT_STRETCH_NORMAL, DWRITE_FONT_STYLE_NORMAL)?
                    .GetMetrics(&mut m);
            }
            let em = f32::from(m.designUnitsPerEm.max(1));
            let format = self.factory.CreateTextFormat(
                name,
                None,
                weight,
                DWRITE_FONT_STYLE_NORMAL,
                DWRITE_FONT_STRETCH_NORMAL,
                f32::from(font.px),
                w!("en-us"),
            )?;
            let ellipsis = self.factory.CreateEllipsisTrimmingSign(&format)?;
            self.formats.push(Format {
                font,
                format,
                ellipsis,
                ascent: f32::from(m.ascent) / em,
                descent: f32::from(m.descent) / em,
            });
        }
        Ok(self.formats.len() - 1)
    }

    /// The paragraph for `text` in a box `width` wide (ignored for [`Wrap::No`]).
    pub fn paragraph(&mut self, text: &str, font: Font, wrap: Wrap, width: f32) -> Rc<Paragraph> {
        let width = if wrap == Wrap::No { f32::MAX } else { width };
        let mut h = DefaultHasher::new();
        (text, font, wrap, width.to_bits()).hash(&mut h);
        let key = h.finish();
        let frame = self.frame;
        if let Some((p, used)) = self.paragraphs.get_mut(&key) {
            *used = frame;
            return p.clone();
        }
        let p = Rc::new(self.build(text, font, wrap, width).unwrap_or_else(|e| {
            tracing::error!(error = %e, "could not lay out text");
            Paragraph {
                w: 0.0,
                h: font.line(),
                min_w: 0.0,
                cut: false,
                runs: Vec::new(),
                layout: None,
            }
        }));
        self.paragraphs.insert(key, (p.clone(), frame));
        p
    }

    fn build(&mut self, text: &str, font: Font, wrap: Wrap, width: f32) -> Result<Paragraph> {
        let i = self.format(font)?;
        let f = &self.formats[i];
        let text = HSTRING::from(text);
        // no box is infinite for DirectWrite
        let width = width.clamp(0.0, 1e6);
        // the baseline sits on whole device pixels, with the line's spare room halved above and below
        let em = f32::from(font.px) * self.scale;
        let (up, down) = ((f.ascent * em).round(), (f.descent * em).round());
        let baseline = (((font.line() * self.scale - up - down) / 2.0).floor() + up) / self.scale;
        // SAFETY: plain DirectWrite calls; the out pointers are locals, the renderer outlives the call.
        unsafe {
            let l = self.factory.CreateTextLayout(&text, &f.format, width, 1e6)?;
            l.SetLineSpacing(DWRITE_LINE_SPACING_METHOD_UNIFORM, font.line(), baseline)?;
            let mut min_w = 0.0;
            if wrap == Wrap::Words {
                l.SetWordWrapping(DWRITE_WORD_WRAPPING_EMERGENCY_BREAK)?;
                min_w = l.DetermineMinWidth()?;
            } else {
                l.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP)?;
            }
            if font.tabular {
                let all = DWRITE_TEXT_RANGE {
                    startPosition: 0,
                    length: text.len() as u32,
                };
                l.SetTypography(&self.tabular, all)?;
            }
            let mut m = DWRITE_TEXT_METRICS::default();
            let mut cut = false;
            if wrap == Wrap::Ellipsis {
                l.GetMetrics(&mut m)?;
                cut = m.width > width;
                let how = DWRITE_TRIMMING {
                    granularity: DWRITE_TRIMMING_GRANULARITY_CHARACTER,
                    ..DWRITE_TRIMMING::default()
                };
                l.SetTrimming(&how, &f.ellipsis)?;
            }
            l.GetMetrics(&mut m)?;
            let renderer: IDWriteTextRenderer = self.collect.to_interface();
            l.Draw(None, &renderer, 0.0, 0.0)?;
            Ok(Paragraph {
                w: m.widthIncludingTrailingWhitespace,
                h: font.line() * m.lineCount.max(1) as f32,
                min_w,
                cut,
                runs: self.collect.runs.take(),
                layout: Some(l),
            })
        }
    }

    /// Draws `p` with its top left corner at `x`, `y` in device pixels.
    pub fn draw(&mut self, canvas: &mut Canvas<'_>, p: &Paragraph, x: f32, y: f32, color: Color) {
        if !self.curves.iter().any(|(c, _)| *c == color) {
            if self.curves.len() > 64 {
                self.curves.clear();
            }
            self.curves.push((color, Box::new(curves(color))));
        }
        let clip = canvas.clip();
        for run in &p.runs {
            let base = (y + run.y * self.scale).round() as i32;
            let em = run.em * self.scale;
            if base + (em as i32) < clip.t || base - 2 * (em as i32) > clip.b {
                continue;
            }
            for &(id, gx) in &run.glyphs {
                // a quarter pixel is the finest position a glyph is drawn at
                let quarters = ((x + gx * self.scale) * 4.0).round() as i32;
                let (px, phase) = (quarters >> 2, (quarters & 3) as u8);
                if px > clip.r || px + 2 * (em as i32) + 2 < clip.l {
                    continue;
                }
                let key = (run.face, id, phase, em.to_bits());
                if !self.glyphs.contains_key(&key) {
                    let glyph = self.rasterize(run.face, id, em, f32::from(phase) / 4.0);
                    self.glyphs.insert(key, glyph);
                }
                let g = &self.glyphs[&key];
                let curve = self.curves.iter().find(|(c, _)| *c == color);
                if let Some((_, curve)) = curve {
                    let mask = Lcd {
                        w: g.w,
                        data: &g.data,
                    };
                    canvas.glyph(px + g.left, base + g.top, mask, color, curve);
                }
            }
        }
    }

    fn rasterize(&self, face: u16, id: u16, em: f32, x: f32) -> Glyph {
        let empty = Glyph {
            left: 0,
            top: 0,
            w: 0,
            data: Box::default(),
        };
        let faces = self.collect.faces.borrow();
        let Some(face) = faces.get(usize::from(face)) else {
            return empty;
        };
        let run = DWRITE_GLYPH_RUN {
            fontFace: ManuallyDrop::new(Some(face.clone())),
            fontEmSize: em,
            glyphCount: 1,
            glyphIndices: &id,
            ..DWRITE_GLYPH_RUN::default()
        };
        // SAFETY: `run` and the glyph index it points to live through the calls; the texture buffer has the size of
        // the bounds DirectWrite just gave.
        let drawn = unsafe {
            (|| -> Result<Glyph> {
                let a = self.factory.CreateGlyphRunAnalysis(
                    &run,
                    1.0,
                    None,
                    DWRITE_RENDERING_MODE_NATURAL_SYMMETRIC,
                    DWRITE_MEASURING_MODE_NATURAL,
                    x,
                    0.0,
                )?;
                let r = a.GetAlphaTextureBounds(DWRITE_TEXTURE_CLEARTYPE_3x1)?;
                let (w, h) = (
                    (r.right - r.left).max(0) as usize,
                    (r.bottom - r.top).max(0) as usize,
                );
                let mut data = vec![0u8; w * h * 3];
                if !data.is_empty() {
                    a.CreateAlphaTexture(DWRITE_TEXTURE_CLEARTYPE_3x1, &r, &mut data)?;
                }
                if !self.cleartype {
                    for p in data.as_chunks_mut::<3>().0 {
                        let grey = (u16::from(p[0]) + u16::from(p[1]) + u16::from(p[2])) / 3;
                        p.fill(grey as u8);
                    }
                }
                Ok(Glyph {
                    left: r.left,
                    top: r.top,
                    w,
                    data: data.into(),
                })
            })()
        };
        drop(ManuallyDrop::into_inner(run.fontFace));
        drawn.unwrap_or(empty)
    }
}

/// How much contrast is added to dark text, and the gamma glyph coverage is meant for (Windows' ClearType defaults).
const CONTRAST: f32 = 0.5;
const GAMMA: f32 = 1.8;

/// Coverage to share of the text colour, per channel. Coverage is meant for a blend in linear light; the canvas blends
/// the stored values. The background is not known here, it is taken as the opposite of the text colour.
fn curves(color: Color) -> Curves {
    let one = |channel: u32| {
        let src = channel as f32 / 255.0;
        let dst = 1.0 - src;
        let (lin_src, lin_dst) = (src.powf(GAMMA), dst.powf(GAMMA));
        let contrast = CONTRAST * lin_dst;
        std::array::from_fn(|i| {
            let a = i as f32 / 255.0;
            let a = a + (1.0 - a) * contrast * a;
            let share = if (src - dst).abs() < 1.0 / 256.0 {
                a
            } else {
                ((lin_src * a + lin_dst * (1.0 - a)).powf(1.0 / GAMMA) - dst) / (src - dst)
            };
            (share * 255.0).round() as u8
        })
    };
    [one(color.r()), one(color.g()), one(color.b())]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::geom::IRect;

    #[test]
    fn text_measures_wraps_and_cuts() {
        let mut f = Fonts::new(1.25).expect("DirectWrite");
        let font = Font::px(15);
        let one = f.paragraph("Save colours to the devices", font, Wrap::No, 0.0);
        assert!((150.0..200.0).contains(&one.w), "{}", one.w);
        assert_eq!(one.h, 22.5);
        let two = f.paragraph("Save colours to the devices", font, Wrap::Words, 120.0);
        assert_eq!(two.h, 45.0);
        assert!(two.w <= 120.0 && two.min_w < 120.0);
        let cut = f.paragraph("Save colours to the devices", font, Wrap::Ellipsis, 120.0);
        assert!(cut.cut && cut.h == 22.5);
        assert!(!f.paragraph("Save", font, Wrap::Ellipsis, 120.0).cut);
    }

    #[test]
    fn carets_and_points_agree() {
        let mut f = Fonts::new(1.0).expect("DirectWrite");
        let p = f.paragraph("Evening", Font::px(15), Wrap::No, 0.0);
        assert_eq!(p.caret(0).0, 0.0);
        assert!((p.caret(7).0 - p.w).abs() < 0.1);
        for at in 0..=7 {
            assert_eq!(p.position(p.caret(at).0, 5.0), at);
        }
        assert_eq!(p.boxes(2, 4).len(), 1);
    }

    #[test]
    fn digits_line_up_when_asked() {
        let mut f = Fonts::new(1.0).expect("DirectWrite");
        let font = Font::px(15).tabular();
        let (a, b) = (
            f.paragraph("111", font, Wrap::No, 0.0).w,
            f.paragraph("808", font, Wrap::No, 0.0).w,
        );
        assert!((a - b).abs() < 0.01, "{a} {b}");
    }

    #[test]
    fn drawing_puts_ink_where_the_text_is() {
        let mut f = Fonts::new(1.0).expect("DirectWrite");
        let p = f.paragraph("Hi", Font::px(18), Wrap::No, 0.0);
        let mut px = vec![0u32; 40 * 30];
        f.draw(
            &mut Canvas::new(&mut px, 40, IRect::new(0, 0, 40, 30)),
            &p,
            4.0,
            0.0,
            Color::rgb(0xFF_FFFF),
        );
        let ink = |x: usize| (0..30).any(|y| px[y * 40 + x] != 0);
        assert!(!ink(1) && ink(6) && !ink(35));
    }

    #[test]
    fn full_coverage_is_the_full_colour() {
        for c in [
            Color::rgb(0xE8_E8E8),
            Color::rgb(0x14_1414),
            Color::rgb(0x80_7F81),
        ] {
            for table in curves(c) {
                assert_eq!((table[0], table[255]), (0, 255), "{c:?}");
                assert!(table.is_sorted());
            }
        }
    }
}
