#!/usr/bin/env bash
set -euo pipefail

if [[ $# -lt 1 ]]; then
  echo "Usage: $0 <version> [--skip-build] [--publish]" >&2
  echo "Example: $0 0.1.0 --publish" >&2
  exit 1
fi

VERSION="$1"
shift

SKIP_BUILD=0
PUBLISH=0
for arg in "$@"; do
  case "$arg" in
    --skip-build) SKIP_BUILD=1 ;;
    --publish) PUBLISH=1 ;;
    *)
      echo "Unknown option: $arg" >&2
      exit 1
      ;;
  esac
done

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
ARTIFACTS_DIR="$ROOT_DIR/Artifacts"
XCFRAMEWORK_PATH="$ARTIFACTS_DIR/CSvgRenderCore.xcframework"
ZIP_PATH="$ARTIFACTS_DIR/CSvgRenderCore.xcframework.zip"
REPO="tutu-studio/SVGRenderKit"
RELEASE_URL="https://github.com/${REPO}/releases/download/${VERSION}/CSvgRenderCore.xcframework.zip"

if [[ "$SKIP_BUILD" -eq 0 ]]; then
  "$ROOT_DIR/scripts/build-xcframework.sh" apple-all
fi

if [[ ! -d "$XCFRAMEWORK_PATH" ]]; then
  echo "Missing $XCFRAMEWORK_PATH. Run without --skip-build first." >&2
  exit 1
fi

rm -f "$ZIP_PATH"
ditto -c -k --sequesterRsrc --keepParent "$XCFRAMEWORK_PATH" "$ZIP_PATH"

CHECKSUM="$(xcrun swift package compute-checksum "$ZIP_PATH")"
echo "Zip: $ZIP_PATH ($(du -sh "$ZIP_PATH" | awk '{print $1}'))"
echo "URL: $RELEASE_URL"
echo "Checksum: $CHECKSUM"

python3 - "$ROOT_DIR/Package.swift" "$RELEASE_URL" "$CHECKSUM" <<'PY'
import re, sys

path, url, checksum = sys.argv[1], sys.argv[2], sys.argv[3]
content = open(path, "r", encoding="utf-8").read()

replacement = (
    '.binaryTarget(\n'
    '            name: "CSvgRenderCore",\n'
    f'            url: "{url}",\n'
    f'            checksum: "{checksum}"\n'
    '        )'
)
updated, count = re.subn(
    r'\.binaryTarget\([\s\S]*?name:\s*"CSvgRenderCore",[\s\S]*?\)',
    replacement,
    content,
    count=1,
)
if count != 1:
    sys.exit("Failed to update CSvgRenderCore binaryTarget in Package.swift")

with open(path, "w", encoding="utf-8") as f:
    f.write(updated)
PY

echo "Updated Package.swift for version $VERSION."

if [[ "$PUBLISH" -eq 1 ]]; then
  cd "$ROOT_DIR"
  git add Package.swift
  if ! git diff --cached --quiet; then
    git commit -m "Release $VERSION"
  fi
  git tag -a "$VERSION" -m "SVGRenderKit $VERSION"
  git push origin HEAD --follow-tags
  gh release create "$VERSION" "$ZIP_PATH" \
    --repo "$REPO" \
    --title "SVGRenderKit $VERSION" \
    --notes "Multi-platform CSvgRenderCore.xcframework (macOS arm64+x86_64, iOS arm64, iOS Simulator arm64+x86_64) built with resvg 0.51.0 and Apple CoreText hvgl fallback.

SHA-256: \`$CHECKSUM\`"
  echo "Published GitHub Release $VERSION to https://github.com/$REPO/releases/tag/$VERSION"
else
  echo ""
  echo "Next steps to publish:"
  echo "  git add Package.swift && git commit -m \"Release $VERSION\""
  echo "  git tag -a \"$VERSION\" -m \"SVGRenderKit $VERSION\""
  echo "  git push origin HEAD --follow-tags"
  echo "  gh release create \"$VERSION\" \"$ZIP_PATH\" --repo \"$REPO\" --title \"SVGRenderKit $VERSION\""
fi
