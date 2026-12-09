#ifndef SVG_RENDER_CORE_H
#define SVG_RENDER_CORE_H

#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>

#ifdef __cplusplus
extern "C" {
#endif

/// Opaque handle to a loaded font database (`usvg::fontdb::Database`).
typedef struct SvgFontDatabase SvgFontDatabase;

/// Opaque handle to a parsed, simplified SVG tree (`usvg::Tree`).
/// Immutable after creation; safe to render concurrently from multiple threads.
typedef struct SvgTree SvgTree;

/// Error codes returned by C-ABI functions.
typedef enum SvgRenderStatus {
    SVG_RENDER_OK = 0,
    SVG_RENDER_INVALID_ARGUMENT = 1,
    SVG_RENDER_MALFORMED_UTF8 = 2,
    SVG_RENDER_PARSE_FAILED = 3,
    SVG_RENDER_EMPTY_SIZE = 4,
    SVG_RENDER_INVALID_TARGET_SIZE = 5,
    SVG_RENDER_ALLOCATION_FAILED = 6,
    SVG_RENDER_INTERNAL_PANIC = 7,
} SvgRenderStatus;

/// Intrinsic size of a parsed SVG document in user units (CSS pixels at 1x).
typedef struct SvgSize {
    float width;
    float height;
} SvgSize;

/// Options for parsing an SVG document.
typedef struct SvgParseOptions {
    /// Default width/height in CSS px when the root `<svg>` omits both dimensions and viewBox.
    float default_width;
    float default_height;
    /// Default font size in CSS px (typically 12.0 or 16.0).
    float default_font_size;
    /// DPI for physical unit conversion (typically 96.0).
    float dpi;
    /// Maximum XML element nesting depth (0 uses default 128).
    uint32_t max_depth;
    /// Whether inline `data:image/...` URIs are allowed. External file/http URLs are always blocked.
    bool allow_inline_data_images;
} SvgParseOptions;

/// Creates an empty font database.
SvgFontDatabase * _Nullable svg_fontdb_create(void);

/// Frees a font database. Must not be called while any parse call is still using it.
void svg_fontdb_destroy(SvgFontDatabase * _Nullable db);

/// Loads OS system fonts via fontdb's built-in scanner (primarily effective on macOS).
void svg_fontdb_load_system_fonts(SvgFontDatabase * _Nonnull db);

/// Memory-maps and indexes a font file (`.ttf`, `.otf`, `.ttc`, `.otc`) at UTF-8 `path`.
/// Returns true on success.
bool svg_fontdb_load_font_file(SvgFontDatabase * _Nonnull db, const char * _Nonnull path);

/// Loads font bytes from memory into the font database.
/// Returns true if at least one face was loaded.
bool svg_fontdb_load_font_data(
    SvgFontDatabase * _Nonnull db,
    const uint8_t * _Nonnull data,
    size_t length
);

/// Sets generic CSS font family fallbacks (any NULL pointer is skipped).
void svg_fontdb_set_generic_families(
    SvgFontDatabase * _Nonnull db,
    const char * _Nullable sans_serif,
    const char * _Nullable serif,
    const char * _Nullable monospace,
    const char * _Nullable cursive,
    const char * _Nullable fantasy
);

/// Freezes `db` and builds its immutable font resolver index.
/// Must be called once after all fonts are loaded and before concurrent parsing.
void svg_fontdb_finalize(SvgFontDatabase * _Nonnull db);

/// Returns the total number of indexed font faces in `db`.
size_t svg_fontdb_face_count(const SvgFontDatabase * _Nonnull db);

/// Parses SVG (or SVGZ) bytes into an immutable `SvgTree`.
/// External file and network image references are unconditionally blocked.
SvgRenderStatus svg_tree_parse(
    const uint8_t * _Nonnull data,
    size_t length,
    const SvgParseOptions * _Nullable options,
    const SvgFontDatabase * _Nullable fontdb,
    SvgTree * _Nullable * _Nonnull out_tree
);

/// Frees a parsed `SvgTree`.
void svg_tree_destroy(SvgTree * _Nullable tree);

/// Returns the intrinsic logical size of `tree`.
SvgSize svg_tree_size(const SvgTree * _Nonnull tree);

/// Returns true if the parsed SVG tree contains at least one drawable node.
bool svg_tree_has_content(const SvgTree * _Nonnull tree);

/// Renders `tree` into a caller-provided premultiplied RGBA8 buffer of size
/// `target_width * target_height * 4` bytes, uniformly fitting `tree` into the
/// target canvas (centered when aspect ratios differ).
///
/// If `has_background` is true, fills the canvas with premultiplied RGBA
/// `(bg_r, bg_g, bg_b, bg_a)` before drawing; otherwise clears to transparent.
SvgRenderStatus svg_tree_render_rgba(
    const SvgTree * _Nonnull tree,
    uint32_t target_width,
    uint32_t target_height,
    bool has_background,
    uint8_t bg_r,
    uint8_t bg_g,
    uint8_t bg_b,
    uint8_t bg_a,
    uint8_t * _Nonnull out_rgba,
    size_t out_rgba_len
);

#ifdef __cplusplus
}
#endif

#endif /* SVG_RENDER_CORE_H */
