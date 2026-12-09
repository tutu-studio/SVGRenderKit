import CoreText
import CSvgRenderCore
import Foundation

/// Diagnostics describing the fonts registered into the shared `resvg` font database.
public struct SVGFontRegistryStatus: Sendable, Equatable {
    public let faceCount: Int
    public let loadedFileCount: Int
    public let initializationDurationSeconds: Double
}

/// Thread-safe singleton owning the shared `usvg::fontdb::Database` populated
/// with Apple system fonts (including CJK fallbacks via CoreText on both macOS and iOS).
public final class SVGFontRegistry: Sendable {
    public static let shared = SVGFontRegistry()

    private struct InitializedDatabase: @unchecked Sendable {
        let pointer: OpaquePointer?
        let status: SVGFontRegistryStatus
    }

    /// Swift `static let` initialization is guaranteed once-only and thread-safe (`dispatch_once`),
    /// preventing concurrent cold-start callers from scanning system fonts twice.
    private static let initialized: InitializedDatabase = {
        let start = CFAbsoluteTimeGetCurrent()
        guard let built = svg_fontdb_create() else {
            return InitializedDatabase(
                pointer: nil,
                status: SVGFontRegistryStatus(faceCount: 0, loadedFileCount: 0, initializationDurationSeconds: 0)
            )
        }
        let loadedFiles = populateAppleSystemFonts(into: built)
        svg_fontdb_finalize(built)
        let elapsed = CFAbsoluteTimeGetCurrent() - start
        let faceCount = Int(svg_fontdb_face_count(built))
        return InitializedDatabase(
            pointer: built,
            status: SVGFontRegistryStatus(
                faceCount: faceCount,
                loadedFileCount: loadedFiles,
                initializationDurationSeconds: elapsed
            )
        )
    }()

    private init() {}

    /// Initializes the shared font database if not already initialized and returns diagnostics.
    @discardableResult
    public func prewarm() -> SVGFontRegistryStatus {
        Self.initialized.status
    }

    /// Returns the immutable shared font database pointer, initializing it on first access.
    func databasePointer() -> OpaquePointer? {
        Self.initialized.pointer
    }

    private static func populateAppleSystemFonts(into db: OpaquePointer) -> Int {
        var loadedFileCount = 0

        #if os(macOS)
        // CoreText-discovered priority & CJK cascade fonts cover system UI, monospace, serif,
        // and CJK/emoji fallbacks in ~20ms; load_system_fonts() adds any remaining installed fonts.
        svg_fontdb_load_system_fonts(db)
        #else
        // On iOS, fontdb's built-in system scanner does not inspect iOS font directories.
        // Discover readable system & CJK fallback font files via CoreText descriptors.
        let urls = discoverCoreTextFontURLsForiOS()
        for url in urls {
            if url.path.withCString({ svg_fontdb_load_font_file(db, $0) }) {
                loadedFileCount += 1
            }
        }
        #endif

        // Configure Apple-native generic CSS family fallbacks.
        "Helvetica Neue".withCString { sans in
            "Times New Roman".withCString { serif in
                "Menlo".withCString { mono in
                    "Snell Roundhand".withCString { cursive in
                        "Papyrus".withCString { fantasy in
                            svg_fontdb_set_generic_families(db, sans, serif, mono, cursive, fantasy)
                        }
                    }
                }
            }
        }

        return loadedFileCount
    }

    /// Queries CoreText for system UI, monospace, serif, and localized CJK cascade font URLs.
    private static func discoverCoreTextPriorityFontURLs() -> [URL] {
        var seen = Set<String>()
        var urls: [URL] = []

        func appendURL(for descriptor: CTFontDescriptor) {
            guard let url = CTFontDescriptorCopyAttribute(descriptor, kCTFontURLAttribute) as? URL,
                  url.isFileURL else {
                return
            }
            let path = url.standardizedFileURL.path
            if seen.insert(path).inserted {
                urls.append(url.standardizedFileURL)
            }
        }

        let seedFonts: [CTFont] = [
            CTFontCreateUIFontForLanguage(.system, 16, nil),
            CTFontCreateWithName("HelveticaNeue" as CFString, 16, nil),
            CTFontCreateWithName("PingFangSC-Regular" as CFString, 16, nil),
            CTFontCreateWithName("PingFangTC-Regular" as CFString, 16, nil),
            CTFontCreateWithName("HiraginoSans-W3" as CFString, 16, nil),
            CTFontCreateWithName("Menlo-Regular" as CFString, 16, nil),
            CTFontCreateWithName("TimesNewRomanPSMT" as CFString, 16, nil),
            CTFontCreateWithName("CourierNewPSMT" as CFString, 16, nil),
            CTFontCreateWithName("Georgia" as CFString, 16, nil),
            CTFontCreateWithName("ArialMT" as CFString, 16, nil),
        ].compactMap { $0 }

        let preferredLanguages = ["zh-Hans", "zh-Hant", "ja", "ko", "en"] as CFArray
        for font in seedFonts {
            appendURL(for: CTFontCopyFontDescriptor(font))
            let cascade = CTFontCopyDefaultCascadeListForLanguages(font, preferredLanguages) as? [CTFontDescriptor] ?? []
            for desc in cascade {
                appendURL(for: desc)
            }
        }

        return urls
    }

    #if !os(macOS)
    /// Collects priority system/CJK cascade fonts plus available CoreText font collection URLs on iOS.
    private static func discoverCoreTextFontURLsForiOS() -> [URL] {
        var seen = Set<String>()
        var urls: [URL] = []

        for url in discoverCoreTextPriorityFontURLs() {
            if seen.insert(url.path).inserted {
                urls.append(url)
            }
        }

        let collection = CTFontCollectionCreateFromAvailableFonts(nil)
        if let descriptors = CTFontCollectionCreateMatchingFontDescriptors(collection) as? [CTFontDescriptor] {
            for descriptor in descriptors {
                guard let url = CTFontDescriptorCopyAttribute(descriptor, kCTFontURLAttribute) as? URL,
                      url.isFileURL else {
                    continue
                }
                let standardized = url.standardizedFileURL
                if seen.insert(standardized.path).inserted {
                    urls.append(standardized)
                }
            }
        }

        return urls
    }
    #endif
}
