#!/usr/bin/env bash
# Builds GPO Autofish and installs it for the current user (KDE Plasma 6, Wayland).
# Usage: ./install-linux.sh             build and install
#        ./install-linux.sh --uninstall remove the app (settings are kept)
set -euo pipefail

here="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
bin="$HOME/.local/bin/gpo-autofish"
desktop="$HOME/.local/share/applications/gpo-autofish.desktop"
icon="$HOME/.local/share/icons/hicolor/128x128/apps/gpo-autofish.png"

if [[ "${1:-}" == "--uninstall" ]]; then
    rm -f "$bin" "$desktop" "$icon"
    kbuildsycoca6 >/dev/null 2>&1 || true
    echo "Removed. Settings are still in ~/.config/gpo-autofish"
    exit 0
fi

# Prefer the toolchain unpacked next to the source, if there is one.
tools="$here/../.toolchain"
if [[ -d "$tools" ]]; then
    tools="$(cd "$tools" && pwd)"
    export CARGO_HOME="$tools/cargo" RUSTUP_HOME="$tools/rustup"
    export PATH="$tools/node/bin:$tools/cargo/bin:$PATH"
fi
for cmd in cargo npm pkg-config; do
    command -v "$cmd" >/dev/null || { echo "Missing: $cmd (on Arch: sudo pacman -S rust npm base-devel)"; exit 1; }
done
pkg-config --exists webkit2gtk-4.1 || { echo "Missing: webkit2gtk-4.1"; exit 1; }

cd "$here"
[[ -d node_modules ]] || npm ci
# Full LTO takes minutes on one core and gains nothing noticeable here.
export CARGO_PROFILE_RELEASE_LTO=thin CARGO_PROFILE_RELEASE_CODEGEN_UNITS=16
npm run tauri -- build --no-bundle

install -Dm755 src-tauri/target/release/gpo-autofish "$bin.new"
mv -f "$bin.new" "$bin"
install -Dm644 src-tauri/icons/128x128.png "$icon"
mkdir -p "$(dirname "$desktop")"
# KWin only lets a program capture the screen if its desktop entry asks for it,
# and it matches the entry by the path in Exec.
cat > "$desktop" <<EOF
[Desktop Entry]
Type=Application
Name=GPO Autofish
Comment=Grand Piece Online fishing companion
Exec=$bin
Icon=gpo-autofish
Categories=Game;Utility;
StartupWMClass=gpo-autofish
X-KDE-DBUS-Restricted-Interfaces=org.kde.KWin.ScreenShot2
EOF
kbuildsycoca6 >/dev/null 2>&1 || true

if [[ ! -w /dev/uinput ]]; then
    echo
    echo "Your user cannot write to /dev/uinput, so the bot cannot click or type yet. Run:"
    echo "  echo 'KERNEL==\"uinput\", SUBSYSTEM==\"misc\", TAG+=\"uaccess\", OPTIONS+=\"static_node=uinput\"' | sudo tee /etc/udev/rules.d/60-gpo-autofish.rules"
    echo "  sudo modprobe uinput && sudo udevadm control --reload && sudo udevadm trigger /dev/uinput"
fi
echo
echo "Installed. Start 'GPO Autofish' from the app menu, or run: $bin"
echo "Check the setup with: $bin --check"
