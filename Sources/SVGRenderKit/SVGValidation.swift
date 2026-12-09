import Foundation

/// Fail-closed pre-flight validation and sniffing for raw SVG / SVGZ payloads.
public enum SVGValidation {
    private static let gzipMagic: [UInt8] = [0x1F, 0x8B]

    /// Fast heuristic check for whether `data` appears to be an SVG document
    /// (allowing UTF-8 BOM, XML declaration, comments, and leading whitespace).
    public static func looksLikeSVG(_ data: Data) -> Bool {
        guard !data.isEmpty else { return false }
        let prefix = data.prefix(2_048)
        guard !prefix.contains(0) else { return false }
        guard let text = String(data: prefix, encoding: .utf8) else { return false }
        let lowered = text.lowercased()
        return lowered.contains("<svg")
    }

    /// Returns `true` if `data` starts with the gzip header (potential `.svgz`).
    public static func isGzipCompressed(_ data: Data) -> Bool {
        data.count >= 2 && data[data.startIndex] == gzipMagic[0] && data[data.index(after: data.startIndex)] == gzipMagic[1]
    }

    /// Validates raw SVG/SVGZ bytes against size and XML safety bounds before passing
    /// them to `resvg`.
    public static func validate(_ data: Data, limits: SVGLimits) throws {
        guard !data.isEmpty else {
            throw SVGRenderError.emptyInput
        }
        guard data.count <= limits.maximumSourceBytes else {
            throw SVGRenderError.sourceTooLarge(
                byteCount: data.count,
                limit: limits.maximumSourceBytes
            )
        }

        // Gzipped SVGZ is decompressed safely inside usvg with bounded parser depth.
        if isGzipCompressed(data) {
            return
        }

        if data.contains(0) {
            throw SVGRenderError.unsafeDocument(reason: "contains NUL byte")
        }

        guard let source = String(data: data, encoding: .utf8) else {
            throw SVGRenderError.parseFailed
        }

        let lowered = source.lowercased()
        if lowered.contains("<!entity") {
            throw SVGRenderError.unsafeDocument(reason: "XML entity declarations are disallowed")
        }
        if lowered.contains("<?xml-stylesheet") {
            throw SVGRenderError.unsafeDocument(reason: "external xml-stylesheet processing instructions are disallowed")
        }
        if !lowered.contains("<svg") {
            throw SVGRenderError.parseFailed
        }
    }
}
