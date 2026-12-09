use std::ffi::CStr;
use std::os::raw::c_char;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::path::Path;
use std::slice;

use resvg::tiny_skia::{Color, PixmapMut, Transform};
use resvg::usvg::{self, fontdb};

#[repr(C)]
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum SvgRenderStatus {
    Ok = 0,
    InvalidArgument = 1,
    MalformedUtf8 = 2,
    ParseFailed = 3,
    EmptySize = 4,
    InvalidTargetSize = 5,
    AllocationFailed = 6,
    InternalPanic = 7,
}

#[repr(C)]
#[derive(Copy, Clone, Debug)]
pub struct SvgSize {
    pub width: f32,
    pub height: f32,
}

#[repr(C)]
#[derive(Copy, Clone, Debug)]
pub struct SvgParseOptions {
    pub default_width: f32,
    pub default_height: f32,
    pub default_font_size: f32,
    pub dpi: f32,
    pub max_depth: u32,
    pub allow_inline_data_images: bool,
}

pub struct SvgFontDatabase {
    /// Mutable database used during setup before `svg_fontdb_finalize`.
    building: Option<fontdb::Database>,
    /// Immutable indexed resolver used concurrently after `svg_fontdb_finalize`.
    resolver: Option<usvg::FontdbResolver>,
    face_count: usize,
}

pub struct SvgTree {
    tree: usvg::Tree,
}

fn cstr_to_str<'a>(ptr: *const c_char) -> Option<&'a str> {
    if ptr.is_null() {
        return None;
    }
    unsafe { CStr::from_ptr(ptr) }.to_str().ok()
}

#[unsafe(no_mangle)]
pub extern "C" fn svg_fontdb_create() -> *mut SvgFontDatabase {
    match catch_unwind(|| {
        let mut db = fontdb::Database::new();
        db.set_sans_serif_family("Helvetica");
        db.set_serif_family("Times New Roman");
        db.set_monospace_family("Menlo");
        Box::into_raw(Box::new(SvgFontDatabase {
            building: Some(db),
            resolver: None,
            face_count: 0,
        }))
    }) {
        Ok(ptr) => ptr,
        Err(_) => std::ptr::null_mut(),
    }
}

#[unsafe(no_mangle)]
pub extern "C" fn svg_fontdb_destroy(db: *mut SvgFontDatabase) {
    if db.is_null() {
        return;
    }
    let _ = catch_unwind(AssertUnwindSafe(|| {
        unsafe { drop(Box::from_raw(db)) };
    }));
}

#[unsafe(no_mangle)]
pub extern "C" fn svg_fontdb_load_system_fonts(db: *mut SvgFontDatabase) {
    if db.is_null() {
        return;
    }
    let _ = catch_unwind(AssertUnwindSafe(|| {
        let wrapper = unsafe { &mut *db };
        if let Some(inner) = wrapper.building.as_mut() {
            inner.load_system_fonts();
            wrapper.face_count = inner.len();
        }
    }));
}

#[unsafe(no_mangle)]
pub extern "C" fn svg_fontdb_load_font_file(
    db: *mut SvgFontDatabase,
    path: *const c_char,
) -> bool {
    if db.is_null() || path.is_null() {
        return false;
    }
    catch_unwind(AssertUnwindSafe(|| {
        let Some(path_str) = cstr_to_str(path) else {
            return false;
        };
        let wrapper = unsafe { &mut *db };
        let Some(inner) = wrapper.building.as_mut() else {
            return false;
        };
        let before = inner.len();
        if inner.load_font_file(Path::new(path_str)).is_ok() {
            wrapper.face_count = inner.len();
            return inner.len() >= before;
        }
        false
    }))
    .unwrap_or(false)
}

#[unsafe(no_mangle)]
pub extern "C" fn svg_fontdb_load_font_data(
    db: *mut SvgFontDatabase,
    data: *const u8,
    length: usize,
) -> bool {
    if db.is_null() || data.is_null() || length == 0 {
        return false;
    }
    catch_unwind(AssertUnwindSafe(|| {
        let bytes = unsafe { slice::from_raw_parts(data, length) };
        let wrapper = unsafe { &mut *db };
        let Some(inner) = wrapper.building.as_mut() else {
            return false;
        };
        let before = inner.len();
        inner.load_font_data(bytes.to_vec());
        wrapper.face_count = inner.len();
        inner.len() > before
    }))
    .unwrap_or(false)
}

#[unsafe(no_mangle)]
pub extern "C" fn svg_fontdb_set_generic_families(
    db: *mut SvgFontDatabase,
    sans_serif: *const c_char,
    serif: *const c_char,
    monospace: *const c_char,
    cursive: *const c_char,
    fantasy: *const c_char,
) {
    if db.is_null() {
        return;
    }
    let _ = catch_unwind(AssertUnwindSafe(|| {
        let wrapper = unsafe { &mut *db };
        let Some(inner) = wrapper.building.as_mut() else {
            return;
        };
        if let Some(name) = cstr_to_str(sans_serif) {
            inner.set_sans_serif_family(name);
        }
        if let Some(name) = cstr_to_str(serif) {
            inner.set_serif_family(name);
        }
        if let Some(name) = cstr_to_str(monospace) {
            inner.set_monospace_family(name);
        }
        if let Some(name) = cstr_to_str(cursive) {
            inner.set_cursive_family(name);
        }
        if let Some(name) = cstr_to_str(fantasy) {
            inner.set_fantasy_family(name);
        }
    }));
}

#[unsafe(no_mangle)]
pub extern "C" fn svg_fontdb_finalize(db: *mut SvgFontDatabase) {
    if db.is_null() {
        return;
    }
    let _ = catch_unwind(AssertUnwindSafe(|| {
        let wrapper = unsafe { &mut *db };
        if let Some(mut inner) = wrapper.building.take() {
            // Prune Apple-private dot-prefixed UI/Watch faces (e.g. `.PingFangUITextSC-Default`,
            // `.SFNS-*`) so generic `sans-serif` fallback selects public system faces such as
            // `PingFang SC` (`PingFangSC-Medium`) and `Helvetica Neue` instead of internal UI faces.
            let private_ids: Vec<fontdb::ID> = inner
                .faces()
                .filter(|face| {
                    face.post_script_name.starts_with('.')
                        || (!face.families.is_empty()
                            && face.families.iter().all(|(name, _)| name.starts_with('.')))
                })
                .map(|face| face.id)
                .collect();
            for id in private_ids {
                inner.remove_face(id);
            }

            wrapper.face_count = inner.len();
            wrapper.resolver = Some(usvg::FontdbResolver::new(move || inner));
        }
    }));
}

#[unsafe(no_mangle)]
pub extern "C" fn svg_fontdb_face_count(db: *const SvgFontDatabase) -> usize {
    if db.is_null() {
        return 0;
    }
    catch_unwind(AssertUnwindSafe(|| {
        let wrapper = unsafe { &*db };
        wrapper.face_count
    }))
    .unwrap_or(0)
}

#[unsafe(no_mangle)]
pub extern "C" fn svg_tree_parse(
    data: *const u8,
    length: usize,
    options: *const SvgParseOptions,
    fontdb_ptr: *const SvgFontDatabase,
    out_tree: *mut *mut SvgTree,
) -> SvgRenderStatus {
    if data.is_null() || length == 0 || out_tree.is_null() {
        return SvgRenderStatus::InvalidArgument;
    }
    unsafe {
        *out_tree = std::ptr::null_mut();
    }

    catch_unwind(AssertUnwindSafe(|| {
        let bytes = unsafe { slice::from_raw_parts(data, length) };
        let mut usvg_opts = usvg::Options::default();

        // Fail-closed: never resolve external file paths or network URLs.
        usvg_opts.resources_dir = None;
        usvg_opts.font_family = "Helvetica Neue".to_owned();
        usvg_opts.languages = vec![
            "zh-Hans".to_owned(),
            "zh-Hant".to_owned(),
            "en".to_owned(),
        ];

        let mut allow_inline_data = true;
        if let Some(opts) = unsafe { options.as_ref() } {
            if opts.default_width.is_finite()
                && opts.default_height.is_finite()
                && opts.default_width > 0.0
                && opts.default_height > 0.0
            {
                if let Some(size) = usvg::Size::from_wh(opts.default_width, opts.default_height) {
                    usvg_opts.default_size = size;
                }
            }
            if opts.default_font_size.is_finite() && opts.default_font_size > 0.0 {
                usvg_opts.font_size = opts.default_font_size;
            }
            if opts.dpi.is_finite() && opts.dpi > 0.0 {
                usvg_opts.dpi = opts.dpi;
            }
            if opts.max_depth > 0 {
                usvg_opts.max_depth = opts.max_depth;
            }
            allow_inline_data = opts.allow_inline_data_images;
        } else {
            usvg_opts.max_depth = 128;
        }

        // Unconditionally block external string hrefs (file paths / URLs);
        // optionally allow safe inline `data:image/...` payloads.
        let image_href = usvg::ImageHrefResolver {
            resolve_data: if allow_inline_data {
                usvg::ImageHrefResolver::default_data_resolver()
            } else {
                Box::new(|_, _, _, _| None)
            },
            resolve_string: Box::new(|_, _, _| None),
        };

        let mut resolvers = usvg::Resolvers::default();
        resolvers.image_href = image_href;
        if let Some(db_wrapper) = unsafe { fontdb_ptr.as_ref() } {
            if let Some(resolver) = db_wrapper.resolver.as_ref() {
                resolvers.font = resolver;
            }
        }

        let tree = match usvg::Tree::from_data(bytes, &usvg_opts, &resolvers) {
            Ok(t) => t,
            Err(usvg::Error::InvalidSize) => return SvgRenderStatus::EmptySize,
            Err(usvg::Error::NotAnUtf8Str) => return SvgRenderStatus::MalformedUtf8,
            Err(_) => return SvgRenderStatus::ParseFailed,
        };

        let size = tree.size();
        if !size.width().is_finite()
            || !size.height().is_finite()
            || size.width() <= 0.0
            || size.height() <= 0.0
        {
            return SvgRenderStatus::EmptySize;
        }

        unsafe {
            *out_tree = Box::into_raw(Box::new(SvgTree { tree }));
        }
        SvgRenderStatus::Ok
    }))
    .unwrap_or(SvgRenderStatus::InternalPanic)
}

#[unsafe(no_mangle)]
pub extern "C" fn svg_tree_destroy(tree: *mut SvgTree) {
    if tree.is_null() {
        return;
    }
    let _ = catch_unwind(AssertUnwindSafe(|| {
        unsafe { drop(Box::from_raw(tree)) };
    }));
}

#[unsafe(no_mangle)]
pub extern "C" fn svg_tree_size(tree: *const SvgTree) -> SvgSize {
    if tree.is_null() {
        return SvgSize {
            width: 0.0,
            height: 0.0,
        };
    }
    catch_unwind(AssertUnwindSafe(|| {
        let size = unsafe { &*tree }.tree.size();
        SvgSize {
            width: size.width(),
            height: size.height(),
        }
    }))
    .unwrap_or(SvgSize {
        width: 0.0,
        height: 0.0,
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn svg_tree_has_content(tree: *const SvgTree) -> bool {
    if tree.is_null() {
        return false;
    }
    catch_unwind(AssertUnwindSafe(|| {
        !unsafe { &*tree }.tree.root().children().is_empty()
    }))
    .unwrap_or(false)
}

#[unsafe(no_mangle)]
pub extern "C" fn svg_tree_render_rgba(
    tree: *const SvgTree,
    target_width: u32,
    target_height: u32,
    has_background: bool,
    bg_r: u8,
    bg_g: u8,
    bg_b: u8,
    bg_a: u8,
    out_rgba: *mut u8,
    out_rgba_len: usize,
) -> SvgRenderStatus {
    if tree.is_null() || out_rgba.is_null() {
        return SvgRenderStatus::InvalidArgument;
    }
    if target_width == 0 || target_height == 0 {
        return SvgRenderStatus::InvalidTargetSize;
    }

    let expected_len = match (target_width as usize)
        .checked_mul(target_height as usize)
        .and_then(|pixels| pixels.checked_mul(4))
    {
        Some(len) => len,
        None => return SvgRenderStatus::InvalidTargetSize,
    };
    if out_rgba_len < expected_len {
        return SvgRenderStatus::InvalidArgument;
    }

    catch_unwind(AssertUnwindSafe(|| {
        let tree_ref = &unsafe { &*tree }.tree;
        let src_size = tree_ref.size();
        if src_size.width() <= 0.0 || src_size.height() <= 0.0 {
            return SvgRenderStatus::EmptySize;
        }

        let buf = unsafe { slice::from_raw_parts_mut(out_rgba, expected_len) };
        let Some(mut pixmap) = PixmapMut::from_bytes(buf, target_width, target_height) else {
            return SvgRenderStatus::AllocationFailed;
        };

        if has_background {
            let color = Color::from_rgba8(bg_r, bg_g, bg_b, bg_a);
            pixmap.fill(color);
        } else {
            pixmap.fill(Color::TRANSPARENT);
        }

        let sx = (target_width as f32) / src_size.width();
        let sy = (target_height as f32) / src_size.height();
        let scale = sx.min(sy);
        let dx = ((target_width as f32) - src_size.width() * scale) * 0.5;
        let dy = ((target_height as f32) - src_size.height() * scale) * 0.5;
        let transform = Transform::from_translate(dx, dy).pre_scale(scale, scale);

        resvg::render(tree_ref, transform, &mut pixmap);
        SvgRenderStatus::Ok
    }))
    .unwrap_or(SvgRenderStatus::InternalPanic)
}
