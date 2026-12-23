#!/usr/bin/env bash
# Builds the Linux packages from target/release/vaultiton into target/packages:
#   Vaultiton-linux-amd64.deb   (Ubuntu, Zorin, Mint, Debian)
#   Vaultiton-linux-x86_64.rpm  (Fedora)
#   Vaultiton-linux-x86_64.tar.gz  (any other distribution)
# Usage: scripts/make-linux-packages.sh <build number>
# Needs dpkg-deb. The .rpm also needs rpmbuild and is left out without it.
set -euo pipefail

cd "$(dirname "$0")/.."
build="${1:?usage: make-linux-packages.sh <build number>}"
base="$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -n 1)"
version="$base.$build"
out="target/packages"
work="$PWD/target/linux-pkg"
rm -rf "$work" "$out"
mkdir -p "$out" "$work"

stage() {
    local dest="$1"
    install -Dm755 -s target/release/vaultiton "$dest/opt/vaultiton/vaultiton"
    # The Creative Hub reads the installed build from this file.
    echo "$build" > "$dest/opt/vaultiton/build.txt"
    mkdir -p "$dest/usr/bin"
    ln -s /opt/vaultiton/vaultiton "$dest/usr/bin/vaultiton"
    install -Dm644 packaging/linux/vaultiton.desktop "$dest/usr/share/applications/vaultiton.desktop"
    install -Dm644 packaging/linux/vaultiton.metainfo.xml \
        "$dest/usr/share/metainfo/io.github.spoerkfabian_oss.Vaultiton.metainfo.xml"
    install -Dm644 crates/vault-app/assets/icon-256.png \
        "$dest/usr/share/icons/hicolor/256x256/apps/vaultiton.png"
    install -Dm644 -t "$dest/usr/share/doc/vaultiton" LICENSE-MIT LICENSE-APACHE
}

# Refresh the menu and icon caches after installing or removing.
caches='command -v update-desktop-database >/dev/null && update-desktop-database -q /usr/share/applications || true
command -v gtk-update-icon-cache >/dev/null && gtk-update-icon-cache -q -t /usr/share/icons/hicolor || true'

deb="$work/deb"
stage "$deb"
mkdir "$deb/DEBIAN"
cat > "$deb/DEBIAN/control" <<CONTROL
Package: vaultiton
Version: $version
Architecture: amd64
Maintainer: Vaultiton <vaultiton@users.noreply.github.com>
Installed-Size: $(du -sk "$deb" | cut -f1)
Section: utils
Priority: optional
Homepage: https://github.com/spoerkfabian-oss/Vaultiton
Depends: libc6 (>= 2.35), libxkbcommon0, libxkbcommon-x11-0, libx11-6, libx11-xcb1, libxcursor1, libxi6, libxrandr2, libwayland-client0, libwayland-cursor0, libwayland-egl1, libegl1, libgl1, libfontconfig1
Recommends: xdg-desktop-portal | zenity, libdbus-1-3 | zenity
Description: Archive for presets and assets
 Finds the files of Ambiton, Soundify, Musiton and Ungine in one window.
CONTROL
for s in postinst postrm; do
    printf '#!/bin/sh\nset -e\n%s\n' "$caches" > "$deb/DEBIAN/$s"
    chmod 755 "$deb/DEBIAN/$s"
done
dpkg-deb -Zxz --root-owner-group --build "$deb" "$out/Vaultiton-linux-amd64.deb"

port="$work/Vaultiton"
install -Dm755 -s target/release/vaultiton "$port/vaultiton"
echo "$build" > "$port/build.txt"
cp LICENSE-MIT LICENSE-APACHE "$port/"
tar -czf "$out/Vaultiton-linux-x86_64.tar.gz" -C "$work" Vaultiton

if ! command -v rpmbuild >/dev/null; then
    echo "rpmbuild not found: no .rpm built" >&2
    exit 0
fi
rpm="$work/rpm"
mkdir -p "$rpm"/{BUILD,RPMS,SPECS,stage}
stage "$rpm/stage"
cat > "$rpm/SPECS/vaultiton.spec" <<SPEC
Name:           vaultiton
Version:        $version
Release:        1
Summary:        Archive for presets and assets
License:        MIT OR Apache-2.0
URL:            https://github.com/spoerkfabian-oss/Vaultiton
BuildArch:      x86_64
AutoReqProv:    no
Requires:       glibc >= 2.35, libxkbcommon, libxkbcommon-x11, libX11, libX11-xcb, libXcursor, libXi, libXrandr, libwayland-client, libwayland-cursor, libwayland-egl, libglvnd-egl, libglvnd-glx, fontconfig
Recommends:     xdg-desktop-portal, dbus-libs

%description
Finds the files of Ambiton, Soundify, Musiton and Ungine in one window.

%install
cp -a $rpm/stage/. %{buildroot}/

%post
$caches

%postun
$caches

%files
/opt/vaultiton
/usr/bin/vaultiton
/usr/share/applications/vaultiton.desktop
/usr/share/metainfo/io.github.spoerkfabian_oss.Vaultiton.metainfo.xml
/usr/share/icons/hicolor/256x256/apps/vaultiton.png
%doc /usr/share/doc/vaultiton
SPEC
rpmbuild --quiet -bb --define "_topdir $rpm" --define "debug_package %{nil}" \
    --define "__strip /bin/true" --define "_build_id_links none" "$rpm/SPECS/vaultiton.spec"
cp "$rpm"/RPMS/x86_64/*.rpm "$out/Vaultiton-linux-x86_64.rpm"
ls -l "$out"
