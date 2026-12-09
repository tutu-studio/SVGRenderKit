// Copyright 2026 the Resvg Authors
// SPDX-License-Identifier: Apache-2.0 OR MIT

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use skrifa::font::Variation;
use skrifa::font::glyph::bitmap::{BitmapSource, Pixels};
use skrifa::font::glyph::outline::{DrawOptions, PathSink};
use skrifa::raw::TableProvider as _;
use skrifa::raw::types::{Matrix, NameId};
use skrifa::{DrawMemory, Tag};
use svgtypes::Color;
use tiny_skia_path::{NonZeroRect, Size, Transform};
use xmlwriter::XmlWriter;

use super::colr::GlyphPainter;
use super::layout::ResolvedFont;
use crate::parser::OptionLog;
use crate::{
    Font, FontData, FontKey, FontOpticalSizing, FontResolver, FontVariation, GlyphId, Image,
    ImageKind, ImageRendering, Node, Options, Resolvers, Tree,
};

#[derive(Default)]
pub(crate) struct FontCache {
    pub(crate) resolved: HashMap<Font, Arc<ResolvedFont>>,
    // `None` marks faces that failed to load, so they are not requested again.
    loaded: HashMap<FontKey, Option<LoadedFont>>,
    used: HashSet<FontKey>,
}

pub(crate) struct LoadedFont {
    data: FontData,
    font: skrifa::Font,
    #[cfg(target_vendor = "apple")]
    has_hvgl: bool,
    instances: HashMap<Vec<FontVariation>, FontInstance>,
    instance_key: Vec<FontVariation>,
    svg: HashMap<GlyphId, Option<Node>>,
    raster: HashMap<GlyphId, Option<BitmapImage>>,
}

pub(crate) struct FontInstance {
    pub(crate) font: skrifa::Font,
    pub(crate) plans: Vec<harfrust::ShapePlan>,
    outlines: HashMap<GlyphId, Option<tiny_skia_path::Path>>,
    colr: HashMap<GlyphId, Option<Tree>>,
    #[cfg(target_vendor = "apple")]
    apple_hvgl_font: Option<AppleCtFont>,
}

#[derive(Clone)]
pub(crate) struct BitmapImage {
    pub(crate) image: Image,
    pub(crate) x: i16,
    pub(crate) y: i16,
    pub(crate) pixels_per_em: u16,
    pub(crate) bearing_x: f32,
    pub(crate) bearing_y: f32,
    pub(crate) is_sbix: bool,
}

impl FontCache {
    pub(crate) fn load(
        &mut self,
        key: FontKey,
        resolver: &dyn FontResolver,
    ) -> Option<&mut LoadedFont> {
        self.loaded
            .entry(key)
            .or_insert_with(|| LoadedFont::new(resolver.load(key)?))
            .as_mut()
    }

    pub(crate) fn get(&mut self, key: FontKey) -> Option<&mut LoadedFont> {
        self.loaded.get_mut(&key)?.as_mut()
    }

    pub(crate) fn mark_used(&mut self, key: FontKey) {
        self.used.insert(key);
    }

    pub(crate) fn into_used_fonts(mut self) -> HashMap<FontKey, FontData> {
        self.used
            .iter()
            .filter_map(|key| Some((*key, self.loaded.remove(key)??.data)))
            .collect()
    }

    pub(crate) fn outline(
        &mut self,
        key: FontKey,
        glyph: GlyphId,
        variations: impl IntoIterator<Item = FontVariation>,
    ) -> Option<tiny_skia_path::Path> {
        let instance = self.get(key)?.instance(variations);
        let font = &instance.font;
        #[cfg(target_vendor = "apple")]
        let apple_hvgl_font = instance.apple_hvgl_font.as_ref();
        instance
            .outlines
            .entry(glyph)
            .or_insert_with(|| {
                #[cfg(target_vendor = "apple")]
                {
                    outline(font, glyph, apple_hvgl_font)
                }
                #[cfg(not(target_vendor = "apple"))]
                {
                    outline(font, glyph)
                }
            })
            .clone()
    }

    pub(crate) fn colr(
        &mut self,
        key: FontKey,
        glyph: GlyphId,
        variations: impl IntoIterator<Item = FontVariation>,
    ) -> Option<Tree> {
        let loaded = self.get(key)?;
        if loaded.font.color_glyphs().is_empty() {
            return None;
        }

        let instance = loaded.instance(variations);
        instance
            .colr
            .entry(glyph)
            .or_insert_with(|| colr(&instance.font, glyph))
            .clone()
    }

    pub(crate) fn svg(&mut self, key: FontKey, glyph: GlyphId) -> Option<Node> {
        let loaded = self.get(key)?;
        if loaded.font.tables().svg().is_err() {
            return None;
        }

        let font = &loaded.font;
        loaded
            .svg
            .entry(glyph)
            .or_insert_with(|| svg(font, glyph))
            .clone()
    }

    pub(crate) fn raster(&mut self, key: FontKey, glyph: GlyphId) -> Option<BitmapImage> {
        let loaded = self.get(key)?;
        if loaded.font.bitmap_strikes().is_empty() {
            return None;
        }

        let font = &loaded.font;
        loaded
            .raster
            .entry(glyph)
            .or_insert_with(|| raster(font, glyph))
            .clone()
    }
}

impl LoadedFont {
    fn new(data: FontData) -> Option<Self> {
        let font = skrifa::Font::new(data.data.clone(), data.index)?;
        #[cfg(target_vendor = "apple")]
        let has_hvgl = font_has_hvgl(&data);

        Some(Self {
            data,
            font,
            #[cfg(target_vendor = "apple")]
            has_hvgl,
            instances: HashMap::new(),
            instance_key: Vec::new(),
            svg: HashMap::new(),
            raster: HashMap::new(),
        })
    }

    pub(crate) fn instance(
        &mut self,
        variations: impl IntoIterator<Item = FontVariation>,
    ) -> &mut FontInstance {
        let key = &mut self.instance_key;
        key.clear();
        key.extend(
            self.font
                .axes()
                .filter(variations.into_iter().map(to_skrifa_variation))
                .map(|v| FontVariation::new(v.tag.to_be_bytes(), v.value)),
        );

        if !self.instances.contains_key(key.as_slice()) {
            let font = if key.is_empty() {
                self.font.clone()
            } else {
                self.font
                    .instance_builder()
                    .variations(key.iter().copied().map(to_skrifa_variation))
                    .build()
            };

            #[cfg(target_vendor = "apple")]
            let apple_hvgl_font = if self.has_hvgl {
                AppleCtFont::new(&self.data, &font, key.as_slice())
            } else {
                None
            };

            let instance = FontInstance {
                font,
                plans: Vec::new(),
                outlines: HashMap::new(),
                colr: HashMap::new(),
                #[cfg(target_vendor = "apple")]
                apple_hvgl_font,
            };
            self.instances.insert(key.clone(), instance);
        }

        self.instances.get_mut(key.as_slice()).unwrap()
    }
}

fn to_skrifa_variation(v: FontVariation) -> Variation {
    Variation::new(Tag::from_be_bytes(v.tag), v.value)
}

/// Adds the `opsz` value that `font-optical-sizing: auto` implies, like browsers do.
///
/// It comes first, so that an `opsz` in `variations` overrides it.
pub(crate) fn with_optical_sizing(
    variations: &[FontVariation],
    optical_sizing: FontOpticalSizing,
    font_size: f32,
) -> impl Iterator<Item = FontVariation> + Clone + '_ {
    let auto_opsz = (optical_sizing == FontOpticalSizing::Auto)
        .then(|| FontVariation::new(*b"opsz", font_size));
    auto_opsz.into_iter().chain(variations.iter().copied())
}

#[derive(Default)]
struct PathBuilder {
    builder: tiny_skia_path::PathBuilder,
}

impl PathSink for PathBuilder {
    fn move_to(&mut self, x: f32, y: f32) {
        self.builder.move_to(x, y);
    }

    fn line_to(&mut self, x: f32, y: f32) {
        self.builder.line_to(x, y);
    }

    fn quad_to(&mut self, cx0: f32, cy0: f32, x: f32, y: f32) {
        self.builder.quad_to(cx0, cy0, x, y);
    }

    fn curve_to(&mut self, cx0: f32, cy0: f32, cx1: f32, cy1: f32, x: f32, y: f32) {
        self.builder.cubic_to(cx0, cy0, cx1, cy1, x, y);
    }

    fn close(&mut self) {
        self.builder.close();
    }
}

fn outline(
    font: &skrifa::Font,
    glyph_id: GlyphId,
    #[cfg(target_vendor = "apple")] apple_hvgl_font: Option<&AppleCtFont>,
) -> Option<tiny_skia_path::Path> {
    if let Some(outline) = font.outline_glyphs().get(glyph_id.into()) {
        let mut builder = PathBuilder::default();
        if outline
            .draw(&DrawOptions::default(), DrawMemory::Scratch, &mut builder)
            .is_ok()
        {
            if let Some(path) = builder.builder.finish() {
                return Some(path);
            }
        }
    }

    #[cfg(target_vendor = "apple")]
    if let Some(ct_font) = apple_hvgl_font {
        if let Some(path) = ct_font.glyph_outline(glyph_id) {
            return Some(path);
        }
    }

    None
}

#[cfg(target_vendor = "apple")]
fn font_has_hvgl(data: &FontData) -> bool {
    let bytes: &[u8] = (*data.data).as_ref();
    skrifa::raw::FontRef::from_index(bytes, data.index)
        .ok()
        .is_some_and(|font_ref| font_ref.data_for_tag(Tag::new(b"hvgl")).is_some())
}

/// Cached CoreText font handle for Apple proprietary `hvgl`-only system fonts
/// (such as iOS/macOS `PingFangUI.ttc`, which omits standard `glyf`/`CFF` tables).
/// Uses public CoreFoundation/CoreGraphics/CoreText C APIs (`CTFontCreatePathForGlyph` +
/// `CGPathApply`) to obtain exact font-unit vector curves matching `skrifa`'s coordinate space.
#[cfg(target_vendor = "apple")]
#[allow(unsafe_code)]
struct AppleCtFont(*const std::ffi::c_void);

#[cfg(target_vendor = "apple")]
#[allow(unsafe_code)]
impl Drop for AppleCtFont {
    fn drop(&mut self) {
        #[link(name = "CoreFoundation", kind = "framework")]
        unsafe extern "C" {
            fn CFRelease(cf: *const std::ffi::c_void);
        }
        if !self.0.is_null() {
            unsafe {
                CFRelease(self.0);
            }
        }
    }
}

#[cfg(target_vendor = "apple")]
#[allow(unsafe_code)]
impl AppleCtFont {
    fn new(data: &FontData, font: &skrifa::Font, variations: &[FontVariation]) -> Option<Self> {
        use std::ffi::c_void;

        let upem = font.metrics().units_per_em;
        if upem == 0 {
            return None;
        }
        let upem_f64 = upem as f64;

        #[link(name = "CoreFoundation", kind = "framework")]
        #[link(name = "CoreText", kind = "framework")]
        unsafe extern "C" {
            fn CFRetain(cf: *const c_void) -> *const c_void;
            fn CFRelease(cf: *const c_void);
            fn CFStringCreateWithBytes(
                alloc: *const c_void,
                bytes: *const u8,
                num_bytes: isize,
                encoding: u32,
                is_external_representation: u8,
            ) -> *const c_void;
            fn CFDataCreate(alloc: *const c_void, bytes: *const u8, length: isize)
                -> *const c_void;
            fn CFArrayGetCount(array: *const c_void) -> isize;
            fn CFArrayGetValueAtIndex(array: *const c_void, idx: isize) -> *const c_void;
            fn CFNumberCreate(
                alloc: *const c_void,
                the_type: isize,
                value_ptr: *const c_void,
            ) -> *const c_void;
            fn CTFontDescriptorCreateWithNameAndSize(
                name: *const c_void,
                size: f64,
            ) -> *const c_void;
            fn CTFontDescriptorCreateMatchingFontDescriptor(
                descriptor: *const c_void,
                mandatory_attributes: *const c_void,
            ) -> *const c_void;
            fn CTFontManagerCreateFontDescriptorsFromData(data: *const c_void) -> *const c_void;
            fn CTFontDescriptorCreateCopyWithVariation(
                original: *const c_void,
                variation_identifier: *const c_void,
                variation_value: f64,
            ) -> *const c_void;
            fn CTFontCreateWithFontDescriptor(
                descriptor: *const c_void,
                size: f64,
                matrix: *const c_void,
            ) -> *const c_void;
        }

        const K_CF_STRING_ENCODING_UTF8: u32 = 0x0800_0100;
        const K_CF_NUMBER_SINT32_TYPE: isize = 3;

        let ps_name: Option<String> = font
            .names()
            .get(NameId::POSTSCRIPT_NAME)
            .and_then(|name| name.iter().next())
            .map(|entry| entry.name().chars().collect())
            .filter(|s: &String| !s.is_empty());

        unsafe {
            let mut descriptor: *const c_void = std::ptr::null();

            // Fast zero-copy path: match public system font by PostScript name.
            if let Some(ref ps) = ps_name {
                if !ps.starts_with('.') {
                    let bytes = ps.as_bytes();
                    let cf_name = CFStringCreateWithBytes(
                        std::ptr::null(),
                        bytes.as_ptr(),
                        bytes.len() as isize,
                        K_CF_STRING_ENCODING_UTF8,
                        0,
                    );
                    if !cf_name.is_null() {
                        let base_desc = CTFontDescriptorCreateWithNameAndSize(cf_name, upem_f64);
                        CFRelease(cf_name);
                        if !base_desc.is_null() {
                            let matched = CTFontDescriptorCreateMatchingFontDescriptor(
                                base_desc,
                                std::ptr::null(),
                            );
                            CFRelease(base_desc);
                            if !matched.is_null() {
                                descriptor = matched;
                            }
                        }
                    }
                }
            }

            // Fallback: extract exact face descriptor by index directly from the font bytes
            // (handles `.PingFang*` system UI faces and embedded/in-memory `hvgl` fonts).
            if descriptor.is_null() {
                let bytes: &[u8] = (*data.data).as_ref();
                let cf_data =
                    CFDataCreate(std::ptr::null(), bytes.as_ptr(), bytes.len() as isize);
                if !cf_data.is_null() {
                    let array = CTFontManagerCreateFontDescriptorsFromData(cf_data);
                    CFRelease(cf_data);
                    if !array.is_null() {
                        let count = CFArrayGetCount(array);
                        let index = data.index as isize;
                        if index >= 0 && index < count {
                            let raw_desc = CFArrayGetValueAtIndex(array, index);
                            if !raw_desc.is_null() {
                                descriptor = CFRetain(raw_desc);
                            }
                        }
                        CFRelease(array);
                    }
                }
            }

            if descriptor.is_null() {
                return None;
            }

            // Apply OpenType variation coordinates (e.g., `wght` for bold PingFang SC).
            for variation in variations {
                let axis_id = u32::from_be_bytes(variation.tag) as i32;
                let axis_num = CFNumberCreate(
                    std::ptr::null(),
                    K_CF_NUMBER_SINT32_TYPE,
                    (&axis_id as *const i32).cast::<c_void>(),
                );
                if !axis_num.is_null() {
                    let varied = CTFontDescriptorCreateCopyWithVariation(
                        descriptor,
                        axis_num,
                        variation.value as f64,
                    );
                    CFRelease(axis_num);
                    if !varied.is_null() {
                        CFRelease(descriptor);
                        descriptor = varied;
                    }
                }
            }

            let ct_font = CTFontCreateWithFontDescriptor(descriptor, upem_f64, std::ptr::null());
            CFRelease(descriptor);
            if ct_font.is_null() {
                return None;
            }
            Some(Self(ct_font))
        }
    }

    fn glyph_outline(&self, glyph_id: GlyphId) -> Option<tiny_skia_path::Path> {
        use std::ffi::c_void;

        let glyph = u16::try_from(glyph_id.0).ok()?;

        #[repr(C)]
        #[derive(Copy, Clone)]
        struct CGPoint {
            x: f64,
            y: f64,
        }

        #[repr(C)]
        struct CGPathElement {
            element_type: i32,
            points: *const CGPoint,
        }

        #[link(name = "CoreGraphics", kind = "framework")]
        #[link(name = "CoreText", kind = "framework")]
        unsafe extern "C" {
            fn CTFontCreatePathForGlyph(
                font: *const c_void,
                glyph: u16,
                matrix: *const c_void,
            ) -> *const c_void;
            fn CGPathApply(
                path: *const c_void,
                info: *mut c_void,
                function: extern "C" fn(*mut c_void, *const CGPathElement),
            );
            fn CGPathRelease(path: *const c_void);
        }

        extern "C" fn apply_element(info: *mut c_void, element: *const CGPathElement) {
            if info.is_null() || element.is_null() {
                return;
            }
            let builder = unsafe { &mut *(info as *mut tiny_skia_path::PathBuilder) };
            let elem = unsafe { &*element };
            match elem.element_type {
                // kCGPathElementMoveToPoint
                0 => {
                    let p0 = unsafe { *elem.points };
                    builder.move_to(p0.x as f32, p0.y as f32);
                }
                // kCGPathElementAddLineToPoint
                1 => {
                    let p0 = unsafe { *elem.points };
                    builder.line_to(p0.x as f32, p0.y as f32);
                }
                // kCGPathElementAddQuadCurveToPoint
                2 => {
                    let p0 = unsafe { *elem.points };
                    let p1 = unsafe { *elem.points.add(1) };
                    builder.quad_to(p0.x as f32, p0.y as f32, p1.x as f32, p1.y as f32);
                }
                // kCGPathElementAddCurveToPoint
                3 => {
                    let p0 = unsafe { *elem.points };
                    let p1 = unsafe { *elem.points.add(1) };
                    let p2 = unsafe { *elem.points.add(2) };
                    builder.cubic_to(
                        p0.x as f32,
                        p0.y as f32,
                        p1.x as f32,
                        p1.y as f32,
                        p2.x as f32,
                        p2.y as f32,
                    );
                }
                // kCGPathElementCloseSubpath
                4 => {
                    builder.close();
                }
                _ => {}
            }
        }

        unsafe {
            let cg_path = CTFontCreatePathForGlyph(self.0, glyph, std::ptr::null());
            if cg_path.is_null() {
                return None;
            }
            let mut builder = tiny_skia_path::PathBuilder::new();
            CGPathApply(
                cg_path,
                (&mut builder as *mut tiny_skia_path::PathBuilder).cast::<c_void>(),
                apply_element,
            );
            CGPathRelease(cg_path);
            builder.finish()
        }
    }
}

fn raster(font: &skrifa::Font, glyph_id: GlyphId) -> Option<BitmapImage> {
    // No size selects the largest image available.
    let image = font.bitmap_strikes().select_bitmap(glyph_id.into(), None)?;

    // Follows vello:
    // https://github.com/linebender/vello/blob/717a485dabd16249fae739a755a3da3ea4a8f69a/glifo/src/glyph.rs#L1322-L1367
    let (bearing_x, bearing_y) = if is_apple_color_emoji(font) {
        (0.0, -(font.metrics().units_per_em as f32) / 8.0)
    } else {
        (image.x_bearing() as f32, image.y_bearing() as f32)
    };

    match image.pixels() {
        Pixels::Png(data) => Some(BitmapImage {
            image: Image {
                id: String::new(),
                visible: true,
                size: Size::from_wh(image.width() as f32, image.height() as f32)?,
                rendering_mode: ImageRendering::OptimizeQuality,
                kind: ImageKind::PNG(Arc::new(data.to_vec())),
                abs_transform: Transform::default(),
                abs_bounding_box: NonZeroRect::from_xywh(
                    0.0,
                    0.0,
                    image.width() as f32,
                    image.height() as f32,
                )?,
            },
            x: image.inner_x_bearing() as i16,
            y: image.inner_y_bearing() as i16,
            pixels_per_em: image.ppem_x(),
            bearing_x,
            bearing_y,
            is_sbix: image.source() == BitmapSource::Sbix,
        }),
        // TODO: implement other bitmap formats
        Pixels::Bgra(_) | Pixels::Mask(_) => None,
    }
}

fn is_apple_color_emoji(font: &skrifa::Font) -> bool {
    font.names()
        .get(NameId::POSTSCRIPT_NAME)
        .is_some_and(|name| {
            name.iter()
                .any(|name| name.name().chars().eq("AppleColorEmoji".chars()))
        })
}

fn svg(font: &skrifa::Font, glyph_id: GlyphId) -> Option<Node> {
    // SEE: https://docs.rs/read-fonts/latest/read_fonts/tables/svg/type.Svg.html

    // TODO: Technically not 100% accurate because the SVG format in a OTF font
    // is actually a subset/superset of a normal SVG, but it seems to work fine
    // for Twitter Color Emoji, so might as well use what we already have.

    // TODO: Glyph records can contain the data for multiple glyphs. We should
    // add a cache so we don't need to reparse the data every time.
    let svg_table = font.tables().svg().ok()?;
    let image_data = svg_table.glyph_data(glyph_id.into())?;
    let tree = Tree::from_data(image_data, &Options::default(), &Resolvers::default()).ok()?;

    // Twitter Color Emoji seems to always have one SVG record per glyph,
    // while Noto Color Emoji sometimes contains multiple ones. It's kind of hacky,
    // but the best we have for now.
    let document_list = svg_table.svg_document_list().ok()?;
    let doc_record = document_list.document_records().iter().find(|r| {
        (r.start_glyph_id.get().to_u32()..=r.end_glyph_id.get().to_u32()).contains(&glyph_id.0)
    })?;
    let node = if doc_record.start_glyph_id == doc_record.end_glyph_id {
        Node::Group(Box::new(tree.root))
    } else {
        tree.node_by_id(&format!("glyph{}", glyph_id.0))
            .log_none(|| {
                log::warn!("Failed to find SVG glyph node for glyph {}", glyph_id.0);
            })
            .cloned()?
    };

    Some(node)
}

fn colr(font: &skrifa::Font, glyph_id: GlyphId) -> Option<Tree> {
    let color_glyph = font.color_glyphs().get(glyph_id.into())?;

    let mut svg = XmlWriter::new(xmlwriter::Options::default());

    svg.start_element("svg");
    svg.write_attribute("xmlns", "http://www.w3.org/2000/svg");
    svg.write_attribute("xmlns:xlink", "http://www.w3.org/1999/xlink");

    let mut path_buf = String::with_capacity(256);

    svg.start_element("g");

    let mut glyph_painter = GlyphPainter {
        font,
        svg: &mut svg,
        path_buf: &mut path_buf,
        gradient_index: 1,
        clip_path_index: 1,
        foreground_color: Color::new_rgba(0, 0, 0, 255),
        transform: Matrix::default(),
        outline_transform: Matrix::default(),
        transforms_stack: vec![Matrix::default()],
        clip_stack: Vec::new(),
    };

    color_glyph.paint(&mut glyph_painter).ok()?;
    svg.end_element();

    Tree::from_data(
        svg.end_document().as_bytes(),
        &Options::default(),
        &Resolvers::default(),
    )
    .ok()
}
