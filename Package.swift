// swift-tools-version: 6.2

import PackageDescription

let package = Package(
    name: "SVGRenderKit",
    platforms: [
        .iOS(.v18),
        .macOS(.v15),
    ],
    products: [
        .library(
            name: "SVGRenderKit",
            targets: ["SVGRenderKit"]
        ),
    ],
    targets: [
        .binaryTarget(
            name: "CSvgRenderCore",
            url: "https://github.com/tutu-studio/SVGRenderKit/releases/download/0.1.0/CSvgRenderCore.xcframework.zip",
            checksum: "727216c0eefc140af266e825f6db25cca4440272b1611df35715777a59413481"
        ),
        .target(
            name: "SVGRenderKit",
            dependencies: ["CSvgRenderCore"],
            linkerSettings: [
                .linkedFramework("CoreGraphics"),
                .linkedFramework("CoreText"),
                .linkedFramework("ImageIO"),
                .linkedFramework("UniformTypeIdentifiers"),
            ]
        ),
        .testTarget(
            name: "SVGRenderKitTests",
            dependencies: ["SVGRenderKit"]
        ),
    ]
)
