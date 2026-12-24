#!/usr/bin/env bash
# Builds the Linux packages from target/release/ambiton into target/packages:
#   Ambiton-linux-amd64.deb   (Ubuntu, Zorin, Mint, Debian)
#   Ambiton-linux-x86_64.rpm  (Fedora)
#   Ambiton-linux-x86_64.tar.gz  (any other distribution, does not update itself)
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
    install -Dm755 -s target/release/ambiton "$dest/opt/ambiton/ambiton"
    echo "$build" > "$dest/opt/ambiton/build.txt"
    mkdir -p "$dest/usr/bin"
    ln -s /opt/ambiton/ambiton "$dest/usr/bin/ambiton"
    install -Dm644 packaging/linux/ambiton.desktop "$dest/usr/share/applications/ambiton.desktop"
    install -Dm644 packaging/linux/ambiton-mime.xml "$dest/usr/share/mime/packages/ambiton.xml"
    install -Dm644 packaging/linux/ambiton.metainfo.xml \
        "$dest/usr/share/metainfo/io.github.spoerkfabian_oss.Ambiton.metainfo.xml"
    install -Dm644 crates/ambiton-app/assets/icon-256.png \
        "$dest/usr/share/icons/hicolor/256x256/apps/ambiton.png"
    install -Dm644 -t "$dest/usr/share/doc/ambiton" LICENSE-MIT LICENSE-APACHE LICENSE-INTER
}

# Refresh the menu, file type and icon caches after installing or removing.
caches='command -v update-desktop-database >/dev/null && update-desktop-database -q /usr/share/applications || true
command -v update-mime-database >/dev/null && update-mime-database /usr/share/mime || true
command -v gtk-update-icon-cache >/dev/null && gtk-update-icon-cache -q -t /usr/share/icons/hicolor || true'

deb="$work/deb"
stage "$deb"
mkdir "$deb/DEBIAN"
cat > "$deb/DEBIAN/control" <<CONTROL
Package: ambiton
Version: $version
Architecture: amd64
Maintainer: Ambiton <ambiton@users.noreply.github.com>
Installed-Size: $(du -sk "$deb" | cut -f1)
Section: sound
Priority: optional
Homepage: https://github.com/spoerkfabian-oss/Ambiton
Depends: libc6 (>= 2.35), libasound2t64 | libasound2, libxkbcommon0, libxkbcommon-x11-0, libx11-6, libx11-xcb1, libxcursor1, libxi6, libxrandr2, libwayland-client0, libwayland-cursor0, libwayland-egl1, libegl1, libgl1
Recommends: xdg-desktop-portal | zenity, libdbus-1-3 | zenity, pipewire-alsa | pulseaudio, pkexec | policykit-1
Description: Procedural sound-design and foley synthesizer
 Creates game and film sound effects without samples.
CONTROL
for s in postinst postrm; do
    printf '#!/bin/sh\nset -e\n%s\n' "$caches" > "$deb/DEBIAN/$s"
    chmod 755 "$deb/DEBIAN/$s"
done
dpkg-deb -Zxz --root-owner-group --build "$deb" "$out/Ambiton-linux-amd64.deb"

port="$work/Ambiton"
install -Dm755 -s target/release/ambiton "$port/ambiton"
cp LICENSE-MIT LICENSE-APACHE LICENSE-INTER "$port/"
echo "$build" > "$port/build.txt"
tar -czf "$out/Ambiton-linux-x86_64.tar.gz" -C "$work" Ambiton

if ! command -v rpmbuild >/dev/null; then
    echo "rpmbuild not found: no .rpm built" >&2
    exit 0
fi
rpm="$work/rpm"
mkdir -p "$rpm"/{BUILD,RPMS,SPECS,stage}
stage "$rpm/stage"
cat > "$rpm/SPECS/ambiton.spec" <<SPEC
Name:           ambiton
Version:        $version
Release:        1
Summary:        Procedural sound-design and foley synthesizer
License:        (MIT OR Apache-2.0) AND OFL-1.1
URL:            https://github.com/spoerkfabian-oss/Ambiton
BuildArch:      x86_64
AutoReqProv:    no
Requires:       glibc >= 2.35, alsa-lib, libxkbcommon, libxkbcommon-x11, libX11, libX11-xcb, libXcursor, libXi, libXrandr, libwayland-client, libwayland-cursor, libwayland-egl, libglvnd-egl, libglvnd-glx
Recommends:     xdg-desktop-portal, dbus-libs, pipewire-alsa, /usr/bin/pkexec

%description
Creates game and film sound effects without samples.

%install
cp -a $rpm/stage/. %{buildroot}/

%post
$caches

%postun
$caches

%files
/opt/ambiton
/usr/bin/ambiton
/usr/share/applications/ambiton.desktop
/usr/share/mime/packages/ambiton.xml
/usr/share/metainfo/io.github.spoerkfabian_oss.Ambiton.metainfo.xml
/usr/share/icons/hicolor/256x256/apps/ambiton.png
%doc /usr/share/doc/ambiton
SPEC
rpmbuild --quiet -bb --define "_topdir $rpm" --define "debug_package %{nil}" \
    --define "__strip /bin/true" --define "_build_id_links none" "$rpm/SPECS/ambiton.spec"
cp "$rpm"/RPMS/x86_64/*.rpm "$out/Ambiton-linux-x86_64.rpm"
ls -l "$out"
