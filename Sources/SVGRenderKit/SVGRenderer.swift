import CoreGraphics
import Foundation

/// High-level stateless entrypoints for inspecting, parsing, and rendering SVG data on Apple platforms.
public enum SVGRenderer {
    /// Prewarms the shared Apple CoreText -> `fontdb` font database off the main actor.
    @discardableResult
    public static func prewarmFonts() -> SVGFontRegistryStatus {
        SVGFontRegistry.shared.prewarm()
    }

    /// Fast heuristic check for whether raw bytes look like an SVG payload.
    public static func looksLikeSVG(_ data: Data) -> Bool {
        SVGValidation.looksLikeSVG(data)
    }

    /// Parses SVG data into an immutable ``SVGDocument`` for repeated multi-scale rendering.
    public static func parse(
        data: Data,
        options: SVGRenderOptions = .default
    ) throws -> SVGDocument {
        try SVGDocument(data: data, options: options)
    }

    /// Parses SVG markup string into an immutable ``SVGDocument``.
    public static func parse(
        markup: String,
        options: SVGRenderOptions = .default
    ) throws -> SVGDocument {
        try SVGDocument(data: Data(markup.utf8), options: options)
    }

    /// Inspects an SVG payload and returns its intrinsic logical size without rasterizing.
    public static func inspect(
        data: Data,
        options: SVGRenderOptions = .default
    ) throws -> SVGMetadata {
        try SVGDocument(data: data, options: options).metadata
    }

    /// Parses and rasterizes raw SVG data in a single call.
    public static func render(
        data: Data,
        options: SVGRenderOptions = .default
    ) throws -> SVGRenderedImage {
        let document = try SVGDocument(data: data, options: options)
        return try document.render(options: options)
    }

    /// Parses and rasterizes an SVG markup string in a single call.
    public static func render(
        markup: String,
        options: SVGRenderOptions = .default
    ) throws -> SVGRenderedImage {
        try render(data: Data(markup.utf8), options: options)
    }

    /// Convenience helper returning only the decoded `CGImage`.
    public static func cgImage(
        from data: Data,
        options: SVGRenderOptions = .default
    ) throws -> CGImage {
        try render(data: data, options: options).cgImage
    }
}
