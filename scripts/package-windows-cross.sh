#!/usr/bin/env bash
# Builds the Windows x64 installer on Linux, without GitHub Actions:
#   sudo apt-get install mingw-w64 nsis
#   rustup target add x86_64-pc-windows-gnu
#   scripts/package-windows-cross.sh [output folder, default dist]
# It publishes nothing. The official release still uses
# package-windows.ps1 (MSVC, Inno Setup). Unsigned, like that one.
set -euo pipefail
cd "$(dirname "$0")/.."
out="$(realpath -m "${1:-dist}")"
version="$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)"
work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT
mkdir -p "$out" "$work/lib"

# The icon comes from the SVG design, as in package-windows.ps1. The
# script writes over the committed icons, so it runs in a copy.
mkdir -p "$work/src/crates/app"
cp -r scripts "$work/src/"
cp -r crates/app/assets "$work/src/crates/app/"
[ -d site ] && cp -r site packaging "$work/src/"
(cd "$work/src" && python3 scripts/make-icons.py >/dev/null)
cp "$work/src/crates/app/assets/opentern.ico" "$work/opentern.ico"

# build.rs embeds the icon and version only when it runs on Windows.
cat > "$work/app.rc" <<RC
1 ICON "$work/opentern.ico"
1 VERSIONINFO
FILEVERSION ${version//./,},0
PRODUCTVERSION ${version//./,},0
BEGIN
 BLOCK "StringFileInfo"
 BEGIN
  BLOCK "040904b0"
  BEGIN
   VALUE "ProductName","OpenDesk Terminal"
   VALUE "FileDescription","OpenDesk Terminal"
   VALUE "CompanyName","OpenDesk Terminal contributors"
   VALUE "FileVersion","$version"
   VALUE "ProductVersion","$version"
   VALUE "OriginalFilename","opentern.exe"
  END
 END
 BLOCK "VarFileInfo"
 BEGIN
  VALUE "Translation",0x409,1200
 END
END
RC
x86_64-w64-mingw32-windres "$work/app.rc" -O coff -o "$work/app.res.o"

# Only the static C++ runtime in this folder, searched first: otherwise the
# program asks for libstdc++-6.dll, which a normal PC doesn't have.
for lib in libstdc++.a libwinpthread.a libpthread.a; do
    cp "$(x86_64-w64-mingw32-gcc-posix -print-file-name=$lib)" "$work/lib/"
done

export CARGO_TARGET_X86_64_PC_WINDOWS_GNU_LINKER=x86_64-w64-mingw32-gcc-posix
export CC_x86_64_pc_windows_gnu=x86_64-w64-mingw32-gcc-posix
export CXX_x86_64_pc_windows_gnu=x86_64-w64-mingw32-g++-posix
export RUSTFLAGS="-C target-feature=+crt-static"
cargo rustc --profile fast --locked --target x86_64-pc-windows-gnu -p opentern --bin opentern -- \
    -C link-arg="$work/app.res.o" -C link-arg="-L$work/lib"
cp "${CARGO_TARGET_DIR:-target}/x86_64-pc-windows-gnu/fast/opentern.exe" "$work/"
x86_64-w64-mingw32-strip "$work/opentern.exe"
if x86_64-w64-mingw32-objdump -p "$work/opentern.exe" | grep -iE 'DLL Name: (libstdc|libgcc|libwinpthread)'; then
    echo "opentern.exe needs a DLL that Windows doesn't have" >&2
    exit 1
fi

makensis -V2 -DVERSION="$version" -DWORK="$work" -DSRC="$PWD" \
    -DOUT="$out/OpenDesk-Terminal-instalador.exe" packaging/windows/opendesk.nsi
echo "Built $out/OpenDesk-Terminal-instalador.exe"
