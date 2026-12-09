import CoreGraphics
import Foundation

/// How the output pixel dimensions are computed from an SVG's intrinsic size.
public enum SVGSizingMode: Sendable, Hashable {
    /// Rasterizes at the SVG's intrinsic CSS pixel size multiplied by `scale` (e.g. displayScale).
    case intrinsic(scale: CGFloat = 1)
    /// Scales uniformly so the longest pixel side is at most `maxPixelDimension`
    /// (or exactly `maxPixelDimension` when `upscale` is true).
    case fit(maxPixelDimension: Int, upscale: Bool = false)
    /// Scales uniformly to fit within `maxPixelWidth x maxPixelHeight`, preserving aspect ratio.
    case fitSize(maxPixelWidth: Int, maxPixelHeight: Int, upscale: Bool = false)
    /// Rasterizes onto an exact pixel canvas (the SVG is uniformly aspect-fit and centered).
    case exact(pixelWidth: Int, pixelHeight: Int)
}

/// Canvas background fill applied before drawing the SVG.
public enum SVGBackground: Sendable, Equatable, Hashable {
    case transparent
    /// Straight (non-premultiplied) sRGB RGBA8 color.
    case rgba(red: UInt8, green: UInt8, blue: UInt8, alpha: UInt8 = 255)

    public static let white = SVGBackground.rgba(red: 255, green: 255, blue: 255, alpha: 255)
    public static let black = SVGBackground.rgba(red: 0, green: 0, blue: 0, alpha: 255)
}

/// Security and resource bounds enforced fail-closed during parsing and rasterization.
public struct SVGLimits: Sendable, Equatable, Hashable {
    /// Maximum accepted source payload size in bytes.
    public var maximumSourceBytes: Int
    /// Maximum allowed output width or height in pixels.
    public var maximumPixelDimension: Int
    /// Maximum allowed total output pixel count (`width * height`).
    public var maximumTotalPixels: Int
    /// Maximum XML element nesting depth.
    public var maximumDepth: UInt32
    /// Whether embedded `data:image/...` URIs may be decoded.
    /// External `http(s):` and `file:` references are always blocked.
    public var allowsInlineDataImages: Bool

    public static let `default` = SVGLimits(
        maximumSourceBytes: 4 * 1_024 * 1_024,
        maximumPixelDimension: 4_096,
        maximumTotalPixels: 16_777_216,
        maximumDepth: 128,
        allowsInlineDataImages: true
    )

    public init(
        maximumSourceBytes: Int = 4 * 1_024 * 1_024,
        maximumPixelDimension: Int = 4_096,
        maximumTotalPixels: Int = 16_777_216,
        maximumDepth: UInt32 = 128,
        allowsInlineDataImages: Bool = true
    ) {
        self.maximumSourceBytes = maximumSourceBytes
        self.maximumPixelDimension = maximumPixelDimension
        self.maximumTotalPixels = maximumTotalPixels
        self.maximumDepth = maximumDepth
        self.allowsInlineDataImages = allowsInlineDataImages
    }
}

/// Configuration for parsing and rendering an SVG document.
public struct SVGRenderOptions: Sendable, Equatable, Hashable {
    public var sizing: SVGSizingMode
    public var background: SVGBackground
    /// Fallback logical canvas size when the SVG omits both width/height and viewBox.
    public var defaultSize: CGSize
    public var defaultFontSize: CGFloat
    public var dpi: CGFloat
    public var limits: SVGLimits

    public static let `default` = SVGRenderOptions()

    public init(
        sizing: SVGSizingMode = .intrinsic(scale: 1),
        background: SVGBackground = .transparent,
        defaultSize: CGSize = CGSize(width: 512, height: 512),
        defaultFontSize: CGFloat = 16,
        dpi: CGFloat = 96,
        limits: SVGLimits = .default
    ) {
        self.sizing = sizing
        self.background = background
        self.defaultSize = defaultSize
        self.defaultFontSize = defaultFontSize
        self.dpi = dpi
        self.limits = limits
    }
}

/// Intrinsic metadata extracted from a parsed SVG document.
public struct SVGMetadata: Sendable, Equatable {
    public let intrinsicSize: CGSize
    public let hasContent: Bool

    public init(intrinsicSize: CGSize, hasContent: Bool) {
        self.intrinsicSize = intrinsicSize
        self.hasContent = hasContent
    }
}
