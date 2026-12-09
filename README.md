# SVGRenderKit

Thread-safe, fail-closed static SVG renderer for Apple platforms (macOS 15+ / iOS 18+), backed by [`resvg`](https://github.com/linebender/resvg) (`0.51.0`) and Apple CoreText system font discovery.

## Features

- **Full static SVG 1.1 fidelity**: CSS `<style>`, gradients, `<use>`, `<clipPath>`, `<mask>`, `<marker>`, `<filter>` (`feGaussianBlur`, `feDropShadow`, etc.), embedded `data:` images, and SVGZ.
- **Fail-closed security**: No JavaScript engine, no network access, no external `file:`/`http(s):` resource resolution, pre-flight XML entity & stylesheet blocking, and strict source byte / nesting depth / pixel budget limits.
- **Apple CoreText font bridge + `hvgl` fallback**: Automatically loads Apple system UI and CJK cascade fonts (PingFang SC/TC, Hiragino Sans, Menlo, Helvetica Neue, etc.) via memory-mapped `fontdb` on both macOS and iOS, pruning Apple-private dot-prefixed UI faces. Includes a public CoreText (`CTFontCreatePathForGlyph` + `CGPathApply`) outline fallback in vendored `usvg` for Apple proprietary `hvgl`-only system fonts (`PingFangUI.ttc` on iOS/macOS, which omit standard `glyf`/`CFF` tables).
- **Multi-scale reuse**: Parse once into an immutable, `Sendable` `SVGDocument` (`usvg::Tree`) and render concurrently at arbitrary scales into premultiplied sRGB `CGImage` values.

## Installation

Add `SVGRenderKit` as a Swift Package dependency:

```swift
.package(url: "https://github.com/tutu-studio/SVGRenderKit.git", from: "0.1.0")
```

## Usage

```swift
import SVGRenderKit

// Optional: prewarm system fonts off the main actor.
SVGRenderer.prewarmFonts()

// One-shot render to CGImage.
let rendered = try SVGRenderer.render(
    data: svgData,
    options: SVGRenderOptions(sizing: .fit(maxPixelDimension: 1024))
)
let cgImage = rendered.cgImage

// Or parse once and render at multiple scales (e.g. thumbnail + zoomed viewer).
let document = try SVGRenderer.parse(data: svgData)
let thumbnail = try document.render(options: SVGRenderOptions(sizing: .fit(maxPixelDimension: 128)))
let zoomed = try document.render(options: SVGRenderOptions(sizing: .intrinsic(scale: 4)))
```

## Building `CSvgRenderCore.xcframework`

```bash
# Fast host-only macOS build:
./scripts/build-xcframework.sh macos-host

# Full multi-platform build (macOS arm64+x86_64, iOS arm64, iOS Simulator arm64+x86_64):
./scripts/build-xcframework.sh apple-all

# Package, update Package.swift url + checksum, tag, and publish a GitHub Release:
./scripts/release.sh 0.1.0 --publish
```
