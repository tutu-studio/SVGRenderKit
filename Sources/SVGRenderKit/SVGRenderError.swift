import Foundation

/// Errors thrown when validating, parsing, or rasterizing an SVG document.
public enum SVGRenderError: Error, Sendable, Equatable, LocalizedError {
    case emptyInput
    case sourceTooLarge(byteCount: Int, limit: Int)
    case unsafeDocument(reason: String)
    case parseFailed
    case emptyCanvasSize
    case invalidTargetDimensions(width: Int, height: Int)
    case targetExceedsPixelLimit(width: Int, height: Int, maximumPixels: Int)
    case renderFailed(statusCode: Int32)
    case cgImageCreationFailed

    public var errorDescription: String? {
        switch self {
        case .emptyInput:
            "SVG input data is empty."
        case .sourceTooLarge(let byteCount, let limit):
            "SVG source (\(byteCount) bytes) exceeds the \(limit)-byte limit."
        case .unsafeDocument(let reason):
            "SVG document rejected by safety policy: \(reason)."
        case .parseFailed:
            "SVG markup could not be parsed."
        case .emptyCanvasSize:
            "SVG document has zero width or height."
        case .invalidTargetDimensions(let width, let height):
            "Invalid target raster dimensions: \(width)x\(height)."
        case .targetExceedsPixelLimit(let width, let height, let maximumPixels):
            "Target raster dimensions \(width)x\(height) exceed the \(maximumPixels)-pixel limit."
        case .renderFailed(let statusCode):
            "SVG rasterization failed with status code \(statusCode)."
        case .cgImageCreationFailed:
            "Failed to create CGImage from rasterized SVG pixel buffer."
        }
    }
}
