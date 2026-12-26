#!/bin/bash
# 生成 Intel 和 Apple 芯片通用的 dmg。用法：packaging/macos.sh 0.1.0
set -euo pipefail
version=$1
app=dist/dmg/RustKanKan.app
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources"
lipo -create -output "$app/Contents/MacOS/rustkankan" \
  target/aarch64-apple-darwin/release/rustkankan \
  target/x86_64-apple-darwin/release/rustkankan

icons=dist/icon.iconset
mkdir -p "$icons"
for size in 16 32 128 256 512; do
  sips -z $size $size assets/icon-1024.png --out "$icons/icon_${size}x${size}.png" >/dev/null
  double=$((size * 2))
  sips -z $double $double assets/icon-1024.png --out "$icons/icon_${size}x${size}@2x.png" >/dev/null
done
iconutil -c icns "$icons" -o "$app/Contents/Resources/icon.icns"

cat > "$app/Contents/Info.plist" <<EOF
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
<key>CFBundleName</key><string>RustKanKan</string>
<key>CFBundleDisplayName</key><string>RustKanKan</string>
<key>CFBundleIdentifier</key><string>cc.dalao.rustkankan</string>
<key>CFBundleExecutable</key><string>rustkankan</string>
<key>CFBundleIconFile</key><string>icon</string>
<key>CFBundlePackageType</key><string>APPL</string>
<key>CFBundleShortVersionString</key><string>$version</string>
<key>CFBundleVersion</key><string>$version</string>
<key>LSMinimumSystemVersion</key><string>11.0</string>
<key>NSHighResolutionCapable</key><true/>
</dict></plist>
EOF

# 没有苹果开发者证书，只做本机签名；Apple 芯片要求至少有这个签名才能运行
codesign --force --deep --sign - "$app"
codesign --verify --deep "$app"
ln -s /Applications dist/dmg/Applications
hdiutil create -volname RustKanKan -srcfolder dist/dmg -ov -format UDZO \
  "dist/RustKanKan-$version-macos-universal.dmg"
