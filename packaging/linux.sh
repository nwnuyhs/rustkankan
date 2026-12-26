#!/bin/bash
# 生成 deb 和 tar.gz。用法：packaging/linux.sh 0.1.0
set -euo pipefail
version=$1
root=dist/deb
install -Dm755 target/release/rustkankan "$root/usr/bin/rustkankan"
install -Dm644 assets/icon.png "$root/usr/share/icons/hicolor/256x256/apps/rustkankan.png"
install -Dm644 LICENSE "$root/usr/share/doc/rustkankan/copyright"
mkdir -p "$root/usr/share/applications" "$root/DEBIAN"
cat > "$root/usr/share/applications/rustkankan.desktop" <<EOF
[Desktop Entry]
Type=Application
Name=RustKanKan
Comment=轻快的看图软件
Exec=rustkankan %f
Icon=rustkankan
Categories=Graphics;Viewer;
MimeType=image/jpeg;image/png;image/gif;image/bmp;image/webp;image/tiff;
EOF
cat > "$root/DEBIAN/control" <<EOF
Package: rustkankan
Version: $version
Architecture: amd64
Maintainer: 大佬AI论坛 <noreply@dalao.cc>
Homepage: https://www.dalao.cc/
Section: graphics
Priority: optional
Depends: libc6, libgl1, libxkbcommon0, libxkbcommon-x11-0
Recommends: fonts-noto-cjk
Description: 轻快的看图软件
EOF
dpkg-deb --build --root-owner-group "$root" "dist/rustkankan_${version}_amd64.deb"

name="RustKanKan-$version-linux-x64"
mkdir -p "dist/$name"
cp target/release/rustkankan assets/icon.png LICENSE README.md "dist/$name/"
cp "$root/usr/share/applications/rustkankan.desktop" "dist/$name/"
tar -C dist -czf "dist/$name.tar.gz" "$name"
