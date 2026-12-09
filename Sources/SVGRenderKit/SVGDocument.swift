import CoreGraphics
import CSvgRenderCore
import Foundation
import ImageIO
import UniformTypeIdentifiers

/// A rasterized SVG image with its intrinsic CSS logical size and decoded `CGImage`.
public struct SVGRenderedImage: Sendable {
    public let cgImage: CGImage
    public let intrinsicSize: CGSize

    public var pixelWidth: Int { cgImage.width }
    public var pixelHeight: Int { cgImage.height }

    public init(cgImage: CGImage, intrinsicSize: CGSize) {
        self.cgImage = cgImage
        self.intrinsicSize = intrinsicSize
    }

    /// Encodes `cgImage` as PNG bytes via `ImageIO`.
    public func pngData() -> Data? {
        let output = NSMutableData()
        guard let destination = CGImageDestinationCreateWithData(
            output as CFMutableData,
            UTType.png.identifier as CFString,
            1,
            nil
        ) else {
            return nil
        }
        CGImageDestinationAddImage(destination, cgImage, nil)
        guard CGImageDestinationFinalize(destination) else {
            return nil
        }
        return output as Data
    }
}

/// An immutable, thread-safe parsed SVG document (`usvg::Tree`).
///
/// Parse once and call ``render(options:)`` at multiple scales (for example,
/// thumbnail, fitted inline preview, and zoomed full-screen preview) without
/// re-parsing XML, CSS, or text layout.
public final class SVGDocument: @unchecked Sendable {
    private let handle: OpaquePointer
    public let intrinsicSize: CGSize
    public let hasContent: Bool

    public init(
        data: Data,
        options: SVGRenderOptions = .default,
        fontRegistry: SVGFontRegistry = .shared
    ) throws {
        try SVGValidation.validate(data, limits: options.limits)

        var cOptions = SvgParseOptions(
            default_width: Float(max(options.defaultSize.width, 1)),
            default_height: Float(max(options.defaultSize.height, 1)),
            default_font_size: Float(max(options.defaultFontSize, 1)),
            dpi: Float(max(options.dpi, 1)),
            max_depth: options.limits.maximumDepth,
            allow_inline_data_images: options.limits.allowsInlineDataImages
        )
        let fontDB = fontRegistry.databasePointer()
        var outTree: OpaquePointer?

        let status = data.withUnsafeBytes { rawBuffer -> SvgRenderStatus in
            guard let base = rawBuffer.bindMemory(to: UInt8.self).baseAddress else {
                return SVG_RENDER_INVALID_ARGUMENT
            }
            return svg_tree_parse(base, rawBuffer.count, &cOptions, fontDB, &outTree)
        }

        guard status == SVG_RENDER_OK, let tree = outTree else {
            switch status {
            case SVG_RENDER_EMPTY_SIZE:
                throw SVGRenderError.emptyCanvasSize
            default:
                throw SVGRenderError.parseFailed
            }
        }

        let size = svg_tree_size(tree)
        guard size.width.isFinite, size.height.isFinite, size.width > 0, size.height > 0 else {
            svg_tree_destroy(tree)
            throw SVGRenderError.emptyCanvasSize
        }

        self.handle = tree
        self.intrinsicSize = CGSize(width: CGFloat(size.width), height: CGFloat(size.height))
        self.hasContent = svg_tree_has_content(tree)
    }

    deinit {
        svg_tree_destroy(handle)
    }

    public var metadata: SVGMetadata {
        SVGMetadata(intrinsicSize: intrinsicSize, hasContent: hasContent)
    }

    /// Computes bounded target pixel dimensions for `sizing` under `limits`.
    public func targetPixelSize(
        for sizing: SVGSizingMode,
        limits: SVGLimits = .default
    ) throws -> (width: Int, height: Int) {
        let srcW = max(Double(intrinsicSize.width), 1)
        let srcH = max(Double(intrinsicSize.height), 1)

        var rawW: Double
        var rawH: Double

        switch sizing {
        case .intrinsic(let scale):
            let s = max(Double(scale), 0.01)
            rawW = srcW * s
            rawH = srcH * s
        case .fit(let maxPixelDimension, let upscale):
            let limit = Double(max(maxPixelDimension, 1))
            let longest = max(srcW, srcH)
            let ratio = upscale ? (limit / longest) : min(1, limit / longest)
            rawW = srcW * ratio
            rawH = srcH * ratio
        case .fitSize(let maxPixelWidth, let maxPixelHeight, let upscale):
            let limW = Double(max(maxPixelWidth, 1))
            let limH = Double(max(maxPixelHeight, 1))
            let scaleW = limW / srcW
            let scaleH = limH / srcH
            let ratio = upscale ? min(scaleW, scaleH) : min(1, min(scaleW, scaleH))
            rawW = srcW * ratio
            rawH = srcH * ratio
        case .exact(let pixelWidth, let pixelHeight):
            rawW = Double(pixelWidth)
            rawH = Double(pixelHeight)
        }

        // Clamp auto-scaled modes to limits.maximumPixelDimension while preserving aspect ratio.
        let maxDim = Double(max(limits.maximumPixelDimension, 1))
        if case .exact = sizing {
            // Exact mode fails closed instead of silently shrinking caller-specified size.
        } else {
            let longest = max(rawW, rawH)
            if longest > maxDim {
                let clampScale = maxDim / longest
                rawW *= clampScale
                rawH *= clampScale
            }
        }

        let width = max(1, Int(rawW.rounded()))
        let height = max(1, Int(rawH.rounded()))

        guard width > 0, height > 0,
              width <= limits.maximumPixelDimension,
              height <= limits.maximumPixelDimension else {
            throw SVGRenderError.invalidTargetDimensions(width: width, height: height)
        }
        let (totalPixels, overflow) = width.multipliedReportingOverflow(by: height)
        guard !overflow, totalPixels <= limits.maximumTotalPixels else {
            throw SVGRenderError.targetExceedsPixelLimit(
                width: width,
                height: height,
                maximumPixels: limits.maximumTotalPixels
            )
        }
        return (width, height)
    }

    /// Rasterizes the document into a premultiplied sRGB `CGImage`.
    public func render(options: SVGRenderOptions = .default) throws -> SVGRenderedImage {
        let target = try targetPixelSize(for: options.sizing, limits: options.limits)
        let bytesPerRow = target.width * 4
        let byteCount = bytesPerRow * target.height

        var rgba = Data(count: byteCount)
        let hasBackground: Bool
        let bgR: UInt8
        let bgG: UInt8
        let bgB: UInt8
        let bgA: UInt8

        switch options.background {
        case .transparent:
            hasBackground = false
            bgR = 0
            bgG = 0
            bgB = 0
            bgA = 0
        case .rgba(let r, let g, let b, let a):
            hasBackground = true
            bgR = r
            bgG = g
            bgB = b
            bgA = a
        }

        let status = rgba.withUnsafeMutableBytes { rawBuffer -> SvgRenderStatus in
            guard let base = rawBuffer.bindMemory(to: UInt8.self).baseAddress else {
                return SVG_RENDER_ALLOCATION_FAILED
            }
            return svg_tree_render_rgba(
                handle,
                UInt32(target.width),
                UInt32(target.height),
                hasBackground,
                bgR,
                bgG,
                bgB,
                bgA,
                base,
                rawBuffer.count
            )
        }

        guard status == SVG_RENDER_OK else {
            throw SVGRenderError.renderFailed(statusCode: Int32(status.rawValue))
        }

        let colorSpace = CGColorSpace(name: CGColorSpace.sRGB) ?? CGColorSpaceCreateDeviceRGB()
        let bitmapInfo = CGBitmapInfo(
            rawValue: CGImageAlphaInfo.premultipliedLast.rawValue | CGBitmapInfo.byteOrder32Big.rawValue
        )

        guard let provider = CGDataProvider(data: rgba as CFData),
              let cgImage = CGImage(
                  width: target.width,
                  height: target.height,
                  bitsPerComponent: 8,
                  bitsPerPixel: 32,
                  bytesPerRow: bytesPerRow,
                  space: colorSpace,
                  bitmapInfo: bitmapInfo,
                  provider: provider,
                  decode: nil,
                  shouldInterpolate: true,
                  intent: .defaultIntent
              ) else {
            throw SVGRenderError.cgImageCreationFailed
        }

        return SVGRenderedImage(cgImage: cgImage, intrinsicSize: intrinsicSize)
    }
}
