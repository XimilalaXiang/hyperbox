#!/usr/bin/env bash
# The Windows release build (x86_64 or arm64: HYPERBOX_WIN_ARCH), made on Linux: one cross cargo build, Qt next to the
# binary, and from that folder (docs/adr/0017):
#   dist/windows/Hyperbox-<version>-windows-<arch>-Setup.exe
#                                             the installer people download: it installs for the
#                                             person only (no administrator), with a Start menu
#                                             and desktop shortcut
#   dist/windows/Hyperbox-<version>-windows-<arch>-Portable.zip
#                                             the same app with no install: unzip and start
#                                             Hyperbox.exe; it updates itself in its folder
#   dist/windows/Hyperbox-*-windows-<arch>-full.nupkg, releases.windows-<arch>.json, assets…
#                                             the app's own updates (Velopack), as on Linux and macOS
# Needs: the cross toolchain of that architecture (packaging/windows/cross-setup.sh; CROSS names
# its prefix, default ~/qt-win for x86_64 and ~/qt-win-arm64 for arm64) and vpk (dotnet tool install -g vpk --version 1.3.39-g8d2844f).
# Signing: with WINDOWS_SIGN_PFX (a code signing certificate and key, PKCS #12) and
# WINDOWS_SIGN_PASSWORD_FILE, vpk signs every file through packaging/windows/sign.sh
# (osslsigncode). Without them the release is unsigned, and SmartScreen warns before the first
# start. A self-signed certificate signs too, but only a PC that trusts it sees a publisher.
# The OAuth clients and the logo key come from the environment (see docs/release.md).
set -euo pipefail
cd "$(dirname "$0")/../.."

version=${HYPERBOX_VERSION:-$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -n1)}
export HYPERBOX_VERSION=$version
arch=${HYPERBOX_WIN_ARCH:-x86_64}
case $arch in
    # vpk's runtime.
    x86_64) cross=${CROSS:-$HOME/qt-win} runtime=win-x64 ;;
    arm64) cross=${CROSS:-$HOME/qt-win-arm64} runtime=win-arm64 ;;
    *) echo "HYPERBOX_WIN_ARCH is x86_64 or arm64, not $arch" >&2; exit 1 ;;
esac
out=${OUT:-dist/windows}
channel=windows-$arch

# shellcheck source=/dev/null
source "$cross/env.sh"
[ "$HYPERBOX_WIN_ARCH" = "$arch" ] || { echo "$cross is the $HYPERBOX_WIN_ARCH toolchain" >&2; exit 1; }
target=${CARGO_TARGET_DIR:-target}/$HYPERBOX_WIN_TARGET/release
cargo xwin build --release --locked --target "$HYPERBOX_WIN_TARGET" -p hyperbox --bin hyperbox
# The line tables are in the PDB beside the binary, for the release workflow's symbol upload
# (docs/adr/0026); the binary keeps none.
rm -rf dist/symbols
mkdir -p dist/symbols
cp "$target/hyperbox.pdb" dist/symbols/

work=$(mktemp -d)
python3 packaging/windows/deploy.py "$target/hyperbox.exe" "$HYPERBOX_QT_WIN" "$work/Hyperbox" \
  "$cross/vc-runtime"

mkdir -p "$out"
# vpk adds its updater (Update.exe) and makes the installer, the portable zip, the full package,
# a delta from the last release when that release's full package is in the folder, and the feed
# releases.windows-<arch>.json. No --framework: the Microsoft C++ runtime DLLs are in the app
# folder, and Setup.exe's question for a missing runtime closed itself after 5 minutes as a
# Cancel, with no message (a person saw a blank box go away, and nothing was installed). The
# pack ID and the channels name the packages and the updater's folders: never change them.
# --aumid is the app ID that the app gives its process (crates/app/src/platform/windows.rs).
# Without it, vpk writes velopack.Hyperbox to the shortcuts, also to a taskbar pin at each
# update, and the taskbar shows the running app as a second icon beside its pin.
if [ -n "${PREVIOUS_RELEASES:-}" ]; then
  vpk "[win]" download github --repoUrl "$PREVIOUS_RELEASES" --channel "$channel" \
    --outputDir "$out" || echo "no earlier release in $PREVIOUS_RELEASES: no delta package"
fi
sign_args=()
if [ -n "${WINDOWS_SIGN_PFX:-}" ]; then
  export WINDOWS_SIGN_PFX WINDOWS_SIGN_PASSWORD_FILE
  sign_args+=(--signTemplate "$PWD/packaging/windows/sign.sh {{file}}")
fi
vpk "[win]" pack --yes --packId Hyperbox --packTitle Hyperbox --packAuthors Hyperbox \
  --packVersion "$version" --channel "$channel" --packDir "$work/Hyperbox" \
  --mainExe hyperbox.exe --icon crates/desktop/data/icons/windows/hyperbox.ico \
  --runtime "$runtime" --shortcuts Desktop,StartMenuRoot --aumid email.hyperbox.Hyperbox \
  --outputDir "$out" \
  ${sign_args[@]+"${sign_args[@]}"}
# Every file people download names its version (owner, 2026-12-05).
mv -f "$out/Hyperbox-$channel-Setup.exe" "$out/Hyperbox-$version-$channel-Setup.exe"
mv -f "$out/Hyperbox-$channel-Portable.zip" "$out/Hyperbox-$version-$channel-Portable.zip"
rm -rf "$work"
echo "built $out/Hyperbox-$version-$channel-Setup.exe"
