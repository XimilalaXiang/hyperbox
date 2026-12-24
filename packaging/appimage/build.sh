#!/usr/bin/env bash
# The one Linux build of a release, for the architecture of this machine (x86_64 or aarch64): one
# cargo build, one AppDir, and from that AppDir (docs/adr/0017):
#   dist/hyperbox-<version>-<arch>.tar.gz   the AppDir in opt/hyperbox, for the AUR package
#   dist/appimage/                          Hyperbox-<version>-linux-<arch>.AppImage, its Velopack update
#                                           packages and feed (made by vpk)
# Runs in the image of the Dockerfile next to this file (packaging/appimage/docker.sh starts it on
# a developer machine; the release workflow in CI).
# The OAuth clients and the logo key come from the environment (see docs/release.md).
set -euo pipefail
cd "$(dirname "$0")/../.."

# The release workflow passes the version (the tag) as HYPERBOX_VERSION; a build by hand gets the
# manifest's placeholder. The binary reports the same value (crates/app/src/main.rs reads it).
version=${HYPERBOX_VERSION:-$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -n1)}
export HYPERBOX_VERSION=$version
arch=$(uname -m)
out=${OUT:-dist}
# vpk takes a folder whose name ends in .AppDir as a finished AppDir.
appdir=$(mktemp -d)/Hyperbox.AppDir
target=${CARGO_TARGET_DIR:-target}

# The release workflow passes sccache (CARGO_BUILD_RUSTC_WRAPPER and RUSTC_WRAPPER, which cc uses
# for the C++ of cxx-qt); without it, no wrapper (.cargo/config.toml names sccache for local
# builds). sccache hashes every file a crate reads, also the sign-in clients that
# crates/auth/build.rs writes, so a changed value compiles again.
export CARGO_BUILD_RUSTC_WRAPPER=${CARGO_BUILD_RUSTC_WRAPPER:-}
cargo build --release --locked -p hyperbox --bin hyperbox
# The binary with its line tables, for the release workflow's symbol upload (docs/adr/0026); the
# AppDir's copy is stripped. Its build ID ties a crash's frames to it.
mkdir -p "${OUT:-dist}/symbols"
cp "$target/release/hyperbox" "${OUT:-dist}/symbols/"

data=crates/desktop/data
install -Dm755 "$target/release/hyperbox" "$appdir/usr/bin/hyperbox"
install -Dm644 "$data/email.hyperbox.Hyperbox.desktop" "$appdir/usr/share/applications/email.hyperbox.Hyperbox.desktop"
mkdir -p "$appdir/usr/share/icons"
cp -r "$data/icons/hicolor" "$appdir/usr/share/icons/"
# The AppStream entry with this build's release, for software centers and package managers.
install -d "$appdir/usr/share/metainfo"
sed "s|<releases>|&\n    <release version=\"$version\" date=\"$(date -u +%F)\"/>|" \
  "$data/email.hyperbox.Hyperbox.metainfo.xml" > "$appdir/usr/share/metainfo/email.hyperbox.Hyperbox.metainfo.xml"
install -Dm644 LICENSE "$appdir/usr/share/licenses/hyperbox/LICENSE"

# The QML is compiled into the binary; the plugin reads the sources to find the Qt modules they
# import. Wayland: the platform plugin, and the client plugins it loads.
export QML_SOURCES_PATHS="$PWD/crates/app/qml:$PWD/crates/ui/qml"
export EXTRA_PLATFORM_PLUGINS="libqwayland.so"
export EXTRA_QT_MODULES="waylandclient"
linuxdeploy --appdir "$appdir" \
  --executable "$appdir/usr/bin/hyperbox" \
  --desktop-file "$appdir/usr/share/applications/email.hyperbox.Hyperbox.desktop" \
  --plugin qt

# Qt's Wayland platform loads these plugin folders by name; linuxdeploy-plugin-qt does not deploy
# them, and without wayland-egl a Wayland session has no OpenGL (the app aborts).
for dir in wayland-graphics-integration-client wayland-shell-integration wayland-decoration-client; do
  cp -r "$QT_DIR/plugins/$dir" "$appdir/usr/plugins/"
done
linuxdeploy --appdir "$appdir" --deploy-deps-only "$appdir/usr/plugins/wayland-graphics-integration-client" \
  --deploy-deps-only "$appdir/usr/plugins/wayland-shell-integration" \
  --deploy-deps-only "$appdir/usr/plugins/wayland-decoration-client"

mkdir -p "$out"
# The AUR package installs the same files in /opt/hyperbox. vpk below works on a copy of the
# AppDir, so the tarball has no Velopack install context and its updater stays off.
tarball="$out/hyperbox-$version-$arch.tar.gz"
tar -C "$(dirname "$appdir")" --transform "s,^$(basename "$appdir"),opt/hyperbox," \
  --owner=0 --group=0 --numeric-owner -czf "$tarball" "$(basename "$appdir")"
echo "built $tarball"

# vpk adds its updater (usr/bin/UpdateNix) and the version file (usr/bin/sq.version), then makes
# Hyperbox-linux-<arch>.AppImage (renamed below), the full package, a delta from the last release when that
# release's full package is in the folder, and the feed releases.linux-<arch>.json. Each
# architecture is its own channel, so an AppImage only gets packages of its own architecture.
# The pack ID and the channels name the packages and the updater's folders: never change them.
# The AppImage's desktop file gets the keys that AppImage tools read; the AppImage's top-level
# desktop file links to it, and the tarball above has the plain file.
# - X-AppImage-Integrate=false: AppImageLauncher and other tools that read it (libappimage) add no
#   launcher entry of their own ("Hyperbox (1)"): the app writes its own, with the app ID that D-Bus
#   activation needs (crates/app/src/appimage.rs).
# - The others tell AppImage managers (AppManager) which version this is and where the next one is.
repo=daedlock/hyperbox
sed -i "/^\[Desktop Entry\]\$/a \\
X-AppImage-Integrate=false\\
X-AppImage-Name=Hyperbox\\
X-AppImage-Version=$version\\
X-AppImage-Arch=$arch\\
X-AppImage-Homepage=https://github.com/$repo\\
X-AppImage-UpdateURL=https://github.com/$repo" \
  "$appdir/usr/share/applications/email.hyperbox.Hyperbox.desktop"
# The same for AppImageUpdate: the newest release's .zsync file, which the release workflow makes.
# These tools and Velopack do not meet: both put a whole AppImage at the same path, and Velopack
# installs only a version newer than the one that runs.
packaging/appimage/update-info.py \
  "gh-releases-zsync|${repo/\//|}|latest|Hyperbox-*-linux-$arch.AppImage.zsync" \
  /opt/vpk/.store/vpk/*/vpk/*/vendor/appimagekit-runtime-"$arch"
releases="$out/appimage"
channel="linux-$arch"
mkdir -p "$releases"
if [ -n "${PREVIOUS_RELEASES:-}" ]; then
  vpk download github --repoUrl "$PREVIOUS_RELEASES" --channel "$channel" --outputDir "$releases" \
    || echo "no earlier release in $PREVIOUS_RELEASES: no delta package"
fi
vpk pack --yes --skip-updates --packId Hyperbox --packTitle Hyperbox --packVersion "$version" \
  --channel "$channel" --packDir "$appdir" --mainExe hyperbox --outputDir "$releases"
# Every file people download names its version (owner, 2026-12-05). vpk names the AppImage
# without it, and no feed or package refers to that name.
mv "$releases/Hyperbox-$channel.AppImage" "$releases/Hyperbox-$version-$channel.AppImage"
echo "built $releases"
