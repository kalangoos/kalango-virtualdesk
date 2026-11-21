#!/bin/sh
# Compila o Kalango VirtualDesk e instala para o usuário atual (sem sudo).
# Uso: ./install.sh
set -e
cd "$(dirname "$0")"
cargo build --release --locked --workspace
BIN="$HOME/.local/bin"
APPS="$HOME/.local/share/applications"
ICONS="$HOME/.local/share/icons/hicolor"
mkdir -p "$BIN" "$APPS"
install -m 755 target/release/kalango-virtualdesk "$BIN/kalango-virtualdesk"
# the "internet only" network of the sandbox copies (loaded into their QEMU); without it they refuse to start
mkdir -p "$HOME/.local/lib/kalango-virtualdesk"
install -m 644 target/release/libkalango_netguard.so "$HOME/.local/lib/kalango-virtualdesk/libkalango_netguard.so"
for s in 64 128 256 512; do
    mkdir -p "$ICONS/${s}x${s}/apps"
    install -m 644 "assets/icons/hicolor/${s}x${s}/apps/os.kalango.VirtualDesk.png" "$ICONS/${s}x${s}/apps/os.kalango.VirtualDesk.png"
done
sed "s|^Exec=.*|Exec=$BIN/kalango-virtualdesk|" dist/os.kalango.VirtualDesk.desktop > "$APPS/os.kalango.VirtualDesk.desktop"
command -v update-desktop-database >/dev/null 2>&1 && update-desktop-database "$APPS" || true
echo "Instalado. Procure \"Kalango VirtualDesk\" nos aplicativos."
