#!/usr/bin/env bash
# Build QuickFind for Linux and pack it as a .tar.gz, a .deb, and (when the tools are
# installed) an .rpm and an AppImage. Output goes to dist/.
#   scripts/package-linux.sh [version]
# The release workflow runs this on ubuntu-latest; it also works on any Debian or Ubuntu
# machine with Rust, libgtk-3-dev and libxkbcommon-dev installed.
set -euo pipefail
cd "$(dirname "$0")/.."
root=$PWD
version=${1:-$(sed -n 's/^version *= *"\(.*\)"/\1/p' app/Cargo.toml | head -1)}
id=io.github.lakmina456.QuickFind
target=${CARGO_TARGET_DIR:-$root/app/target}
dist=$root/dist
rm -rf "$dist" && mkdir -p "$dist"

(cd app && cargo build --release)
cp "$target/release/QuickFind" "$dist/QuickFind"
strip "$dist/QuickFind" 2>/dev/null || true

# The file tree every package shares.
stage=$(mktemp -d)
trap 'rm -rf "$stage"' EXIT
tree=$stage/root
install -Dm755 "$dist/QuickFind" "$tree/usr/bin/QuickFind"
install -Dm644 packaging/linux/quickfind.desktop "$tree/usr/share/applications/$id.desktop"
install -Dm644 app/assets/QuickFind.png "$tree/usr/share/icons/hicolor/256x256/apps/$id.png"
install -Dm644 packaging/linux/$id.metainfo.xml "$tree/usr/share/metainfo/$id.metainfo.xml"

# Portable archive.
tar -C "$tree/usr" -czf "$dist/QuickFind-$version-linux-x64.tar.gz" bin share

# .deb
deb=$stage/deb
cp -a "$tree" "$deb"
mkdir -p "$deb/DEBIAN"
size=$(du -sk "$deb/usr" | cut -f1)
# The oldest glibc that can run this build: build on the oldest supported Ubuntu for the widest reach.
glibc=$(objdump -T "$dist/QuickFind" | grep -o 'GLIBC_[0-9.]*' | sed 's/GLIBC_//' | sort -Vu | tail -1)
cat > "$deb/DEBIAN/control" <<CONTROL
Package: quickfind
Version: $version
Architecture: amd64
Maintainer: ${QUICKFIND_MAINTAINER:-QuickFind maintainers <noreply@example.invalid>}
Installed-Size: $size
Depends: libc6 (>= $glibc), libxkbcommon0, libgl1
Recommends: xdg-desktop-portal
Section: utils
Priority: optional
Homepage: https://github.com/lakmina456/QuickFind
Description: Find any file on your computer as you type
 QuickFind indexes your drives once and then finds files by name, path,
 size, date or content in a fraction of a second.
CONTROL
dpkg-deb --root-owner-group --build "$deb" "$dist/quickfind_${version}_amd64.deb"

# .rpm (Fedora, RHEL, openSUSE), when rpmbuild is installed.
if command -v rpmbuild >/dev/null; then
  rpmtop=$stage/rpm
  mkdir -p "$rpmtop"/{BUILD,RPMS,SPECS,BUILDROOT}
  cat > "$rpmtop/SPECS/quickfind.spec" <<SPEC
Name: quickfind
Version: ${version//-/~}
Release: 1
Summary: Find any file on your computer as you type
License: ${QUICKFIND_LICENSE:-Proprietary}
URL: https://github.com/lakmina456/QuickFind
Requires: libxkbcommon, mesa-libGL
%description
QuickFind indexes your drives once and then finds files by name, path,
size, date or content in a fraction of a second.
%install
cp -a $tree/. %{buildroot}/
%files
/usr/bin/QuickFind
/usr/share/applications/$id.desktop
/usr/share/icons/hicolor/256x256/apps/$id.png
/usr/share/metainfo/$id.metainfo.xml
SPEC
  rpmbuild --define "_topdir $rpmtop" -bb "$rpmtop/SPECS/quickfind.spec"
  cp "$rpmtop"/RPMS/*/*.rpm "$dist/"
else
  echo "rpmbuild not found; skipping the .rpm"
fi

# AppImage, when appimagetool is installed (the release workflow downloads it).
if command -v appimagetool >/dev/null; then
  appdir=$stage/QuickFind.AppDir
  cp -a "$tree" "$appdir"
  ln -s usr/bin/QuickFind "$appdir/AppRun"
  cp "$tree/usr/share/applications/$id.desktop" "$appdir/"
  cp app/assets/QuickFind.png "$appdir/$id.png"
  ARCH=x86_64 appimagetool --no-appstream "$appdir" "$dist/QuickFind-$version-x86_64.AppImage"
else
  echo "appimagetool not found; skipping the AppImage"
fi

(cd "$dist" && sha256sum -- * > SHA256SUMS-linux.txt)
ls -la "$dist"
