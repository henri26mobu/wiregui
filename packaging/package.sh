#!/bin/bash
# Build the release assets (same set and names as 1.8.6). Run from the app's source directory after cargo build --release.
# usage: package.sh linux|x64|arm64 VERSION
set -euo pipefail
kind=$1 v=$2
here=$(cd "$(dirname "$0")" && pwd)
bin=$PWD/target/release/wiregui-rs
out=$PWD/dist
w=$(mktemp -d)
mkdir -p "$out"

if [ "$kind" != linux ]; then # macOS .dmg
  app=$w/dmg/WireGUI.app/Contents
  mkdir -p "$app/MacOS" "$app/Resources"
  cp "$bin" "$app/MacOS/wiregui"
  cp "$here/icon.icns" "$app/Resources/icon.icns"
  cat > "$app/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
<key>CFBundleName</key><string>WireGUI</string>
<key>CFBundleIdentifier</key><string>io.github.henri26mobu.wiregui</string>
<key>CFBundleExecutable</key><string>wiregui</string>
<key>CFBundleIconFile</key><string>icon.icns</string>
<key>CFBundlePackageType</key><string>APPL</string>
<key>CFBundleShortVersionString</key><string>$v</string>
<key>CFBundleVersion</key><string>$v</string>
<key>NSHighResolutionCapable</key><true/>
</dict></plist>
PLIST
  codesign --force -s - "$w/dmg/WireGUI.app" # ad hoc only: not notarized
  ln -s /Applications "$w/dmg/Applications"
  hdiutil create -volname WireGUI -srcfolder "$w/dmg" -format UDZO -ov "$out/wiregui-$v-$kind.dmg"
  exit
fi

# common Linux tree
r=$w/root
install -Dm755 "$bin" "$r/usr/bin/wiregui"
install -Dm644 "$here/icon.png" "$r/usr/share/icons/hicolor/256x256/apps/wiregui.png"
install -Dm644 LICENSE.md "$r/usr/share/doc/wiregui/LICENSE.md"
mkdir -p "$r/usr/share/applications"
printf '[Desktop Entry]\nType=Application\nName=WireGUI\nComment=A graphical user interface for WireGuard\nExec=wiregui\nIcon=wiregui\nCategories=Network;\n' > "$r/usr/share/applications/wiregui.desktop"

# deb. The policy is copied by postinst: the 1.8.x postrm deletes it during an upgrade, after unpacking.
d=$w/deb
cp -a "$r" "$d"
install -Dm644 polkit/org.wiregui.toggle.policy "$d/usr/share/wiregui/org.wiregui.toggle.policy"
mkdir -p "$d/DEBIAN"
cat > "$d/DEBIAN/control" <<CTL
Package: wiregui
Version: $v
Architecture: amd64
Maintainer: henri26mobu <henri26mobu@users.noreply.github.com>
Depends: libc6, libgcc-s1, wireguard-tools, polkitd | policykit-1, libgl1, libxkbcommon0, libwayland-client0 | libx11-6
Section: net
Priority: optional
Description: A graphical user interface for WireGuard
CTL
printf '#!/bin/sh\nset -e\ninstall -Dm644 /usr/share/wiregui/org.wiregui.toggle.policy /usr/share/polkit-1/actions/org.wiregui.toggle.policy\n' > "$d/DEBIAN/postinst"
printf '#!/bin/sh\nset -e\n[ "$1" = remove ] || [ "$1" = purge ] && rm -f /usr/share/polkit-1/actions/org.wiregui.toggle.policy\nexit 0\n' > "$d/DEBIAN/postrm"
chmod 755 "$d/DEBIAN/postinst" "$d/DEBIAN/postrm"
dpkg-deb --root-owner-group --build "$d" "$out/wiregui_${v}_amd64.deb"

# rpm
install -Dm644 polkit/org.wiregui.toggle.policy "$r/usr/share/polkit-1/actions/org.wiregui.toggle.policy"
cat > "$w/wiregui.spec" <<SPEC
%global debug_package %{nil}
%global _build_id_links none
Name: wiregui
Version: $v
Release: 1
Summary: A graphical user interface for WireGuard
License: MIT
Requires: wireguard-tools, polkit, libglvnd-glx, libxkbcommon
%description
A graphical user interface for WireGuard.
%install
cp -a $r/. %{buildroot}/
%files
/usr/bin/wiregui
/usr/share/applications/wiregui.desktop
/usr/share/icons/hicolor/256x256/apps/wiregui.png
/usr/share/doc/wiregui
/usr/share/polkit-1/actions/org.wiregui.toggle.policy
SPEC
rpmbuild -bb --define "_topdir $w/rpm" "$w/wiregui.spec"
cp "$w"/rpm/RPMS/x86_64/*.rpm "$out/wiregui-$v-1.x86_64.rpm"

# AppImage
a=$w/AppDir
cp -a "$r" "$a"
cp "$a/usr/share/applications/wiregui.desktop" "$here/icon.png" "$a/"
mv "$a/icon.png" "$a/wiregui.png"
ln -s usr/bin/wiregui "$a/AppRun"
curl -fsSL -o "$w/appimagetool" https://github.com/AppImage/appimagetool/releases/download/1.9.0/appimagetool-x86_64.AppImage
chmod +x "$w/appimagetool"
ARCH=x86_64 "$w/appimagetool" --appimage-extract-and-run "$a" "$out/wiregui-$v.AppImage"
