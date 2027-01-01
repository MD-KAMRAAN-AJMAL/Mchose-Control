#!/bin/sh
# MCHOSE Control — Linux desktop installer
#
# Quick install (latest release, user-local, no root except udev):
#   curl -fsSL https://raw.githubusercontent.com/MD-KAMRAAN-AJMAL/Mchose-Control/main/install.sh | sh
#
# Options:
#   --version <tag>   Install a specific release tag (default: latest)
#   --system          Install for all users under /usr/local (requires root)
#   --user            Install for the current user under ~/.local (default)
#   --no-udev         Do not install the udev rules (HID devices may need root)
#   --uninstall       Remove the installed binary, launcher, icon, and docs
#   --run             Launch MCHOSE Control after installing
#   -h, --help        Show this help
#
# Environment:
#   XDG_BIN_HOME, XDG_DATA_HOME   Override user-local install locations.

REPO="MD-KAMRAAN-AJMAL/Mchose-Control"
APP="mchose-control"
VERSION=""
SCOPE=""
INSTALL_UDEV=1
UNINSTALL=0
RUN_APP=0

usage() {
    cat <<'EOF'
MCHOSE Control — Linux desktop installer

Usage:
  curl -fsSL https://raw.githubusercontent.com/MD-KAMRAAN-AJMAL/Mchose-Control/main/install.sh | sh
  curl -fsSL https://raw.githubusercontent.com/MD-KAMRAAN-AJMAL/Mchose-Control/main/install.sh | sh -s -- [options]

Options:
  --version <tag>   Install a specific release tag (default: latest)
  --system          Install for all users under /usr/local (requires root)
  --user            Install for the current user under ~/.local (default)
  --no-udev         Skip installing the udev rules
  --uninstall       Remove the installed files
  --run             Launch MCHOSE Control after installing
  -h, --help        Show this help

Examples:
  curl .../install.sh | sh
  curl .../install.sh | sh -s -- --version v1.0.0
  curl .../install.sh | sh -s -- --system
  curl .../install.sh | sh -s -- --uninstall
EOF
}

info() {
    printf '==> %s\n' "$*"
}

warn() {
    printf 'warning: %s\n' "$*" >&2
}

die() {
    printf 'error: %s\n' "$*" >&2
    exit 1
}

while [ $# -gt 0 ]; do
    case "$1" in
        --version)
            [ $# -ge 2 ] || die "--version requires a value"
            VERSION="$2"
            shift 2
            ;;
        --version=*)
            VERSION="${1#*=}"
            shift
            ;;
        --system)
            SCOPE="system"
            shift
            ;;
        --user)
            SCOPE="user"
            shift
            ;;
        --no-udev)
            INSTALL_UDEV=0
            shift
            ;;
        --uninstall)
            UNINSTALL=1
            shift
            ;;
        --run)
            RUN_APP=1
            shift
            ;;
        -h|--help)
            usage
            exit 0
            ;;
        *)
            die "unknown option: $1 (try --help)"
            ;;
    esac
done

[ "$(uname -s)" = "Linux" ] || die "this installer only supports Linux (detected $(uname -s)). On macOS use: brew install --cask mchose-control"

case "$(uname -m)" in
    x86_64|amd64) ARCH="x86_64" ;;
    aarch64|arm64) ARCH="aarch64" ;;
    *) die "unsupported CPU architecture: $(uname -m). Prebuilt Linux builds exist for x86_64 and aarch64." ;;
esac

if [ -z "$SCOPE" ]; then
    if [ "$(id -u)" -eq 0 ]; then
        SCOPE="system"
    else
        SCOPE="user"
    fi
fi

if [ "$SCOPE" = "system" ]; then
    BIN_DIR="/usr/local/bin"
    DATA_DIR="/usr/local/share"
else
    BIN_DIR="${XDG_BIN_HOME:-$HOME/.local/bin}"
    DATA_DIR="${XDG_DATA_HOME:-$HOME/.local/share}"
fi

DESKTOP_DIR="$DATA_DIR/applications"
ICON_DIR="$DATA_DIR/icons/hicolor/1024x1024/apps"
DOC_DIR="$DATA_DIR/doc/$APP"
UDEV_RULE="/etc/udev/rules.d/99-$APP.rules"

run_priv() {
    if [ "$(id -u)" -eq 0 ]; then
        "$@"
    elif command -v sudo >/dev/null 2>&1; then
        sudo "$@"
    elif command -v doas >/dev/null 2>&1; then
        doas "$@"
    else
        return 1
    fi
}

install_file() {
    mode="$1"
    src="$2"
    dest="$3"
    if [ "$SCOPE" = "system" ]; then
        run_priv mkdir -p "$(dirname "$dest")" || die "could not create $(dirname "$dest") (need root privileges)"
        run_priv install -m "$mode" "$src" "$dest" || die "could not install $dest (need root privileges)"
    else
        mkdir -p "$(dirname "$dest")" || die "could not create $(dirname "$dest")"
        install -m "$mode" "$src" "$dest" || die "could not install $dest"
    fi
}

reload_udev() {
    if command -v udevadm >/dev/null 2>&1; then
        run_priv udevadm control --reload-rules >/dev/null 2>&1 || true
        run_priv udevadm trigger --subsystem-match=hidraw >/dev/null 2>&1 || true
    fi
}

uninstall() {
    info "Removing MCHOSE Control ($SCOPE install)"
    if [ "$SCOPE" = "system" ]; then
        run_priv rm -f "$BIN_DIR/$APP" "$DESKTOP_DIR/$APP.desktop" \
            "$ICON_DIR/$APP.png" "$DOC_DIR/README.md" "$DOC_DIR/LICENSE" \
            "$DOC_DIR/99-$APP.rules" || die "could not remove files (need root privileges)"
        run_priv rmdir "$DOC_DIR" 2>/dev/null || true
    else
        rm -f "$BIN_DIR/$APP" "$DESKTOP_DIR/$APP.desktop" \
            "$ICON_DIR/$APP.png" "$DOC_DIR/README.md" "$DOC_DIR/LICENSE" \
            "$DOC_DIR/99-$APP.rules" || die "could not remove files"
        rmdir "$DOC_DIR" 2>/dev/null || true
    fi

    if [ -f "$UDEV_RULE" ]; then
        if run_priv rm -f "$UDEV_RULE"; then
            reload_udev
            info "Removed udev rule"
        else
            warn "could not remove $UDEV_RULE (need root privileges)"
        fi
    fi

    info "Uninstalled MCHOSE Control"
}

if [ "$UNINSTALL" -eq 1 ]; then
    uninstall
    exit 0
fi

if command -v curl >/dev/null 2>&1; then
    http_get() { curl -fsSL "$1"; }
    http_download() { curl -fsSL -o "$2" "$1"; }
elif command -v wget >/dev/null 2>&1; then
    http_get() { wget -qO- "$1"; }
    http_download() { wget -qO "$2" "$1"; }
else
    die "curl or wget is required to download MCHOSE Control"
fi

if [ "$VERSION" = "latest" ]; then
    VERSION=""
fi

if [ -z "$VERSION" ]; then
    info "Finding latest MCHOSE Control release"
    VERSION="$(http_get "https://api.github.com/repos/$REPO/releases/latest" 2>/dev/null \
        | sed -n 's/.*"tag_name"[[:space:]]*:[[:space:]]*"\([^"]*\)".*/\1/p' \
        | head -n 1 || true)"
    [ -n "$VERSION" ] || die "could not determine the latest release. Try again with --version v1.0.0"
fi

case "$VERSION" in
    v*) ;;
    *) VERSION="v$VERSION" ;;
esac

TMP_DIR="$(mktemp -d "${TMPDIR:-/tmp}/mchose-control.XXXXXX")" || die "could not create a temporary directory"
cleanup() {
    rm -rf "$TMP_DIR"
}
trap cleanup EXIT HUP INT TERM

ASSET="mchose-control-linux-$ARCH.tar.gz"
URL="https://github.com/$REPO/releases/download/$VERSION/$ASSET"

info "Downloading MCHOSE Control $VERSION for Linux $ARCH"
http_download "$URL" "$TMP_DIR/$ASSET" || die "download failed: $URL"
tar -xzf "$TMP_DIR/$ASSET" -C "$TMP_DIR" || die "could not extract $ASSET"

SRC="$TMP_DIR/mchose-control-linux-$ARCH"
if [ ! -x "$SRC/$APP" ]; then
    BIN="$(find "$TMP_DIR" -type f -name "$APP" | head -n 1)"
    [ -n "$BIN" ] || die "release archive did not contain the $APP binary"
    SRC="$(dirname "$BIN")"
fi

info "Installing MCHOSE Control to $BIN_DIR"
install_file 755 "$SRC/$APP" "$BIN_DIR/$APP"
if [ -f "$SRC/README.md" ]; then
    install_file 644 "$SRC/README.md" "$DOC_DIR/README.md"
fi
if [ -f "$SRC/LICENSE" ]; then
    install_file 644 "$SRC/LICENSE" "$DOC_DIR/LICENSE"
fi
if [ -f "$SRC/logo.png" ]; then
    install_file 644 "$SRC/logo.png" "$ICON_DIR/$APP.png"
fi

if [ -f "$SRC/99-$APP.rules" ]; then
    install_file 644 "$SRC/99-$APP.rules" "$DOC_DIR/99-$APP.rules"
fi

# Desktop launcher with an absolute Exec path so it works even when ~/.local/bin
# is not on the desktop session's PATH.
EXEC_PATH="$BIN_DIR/$APP"
case "$EXEC_PATH" in
    *" "*|*"	"*) EXEC_LINE="\"$EXEC_PATH\"" ;;
    *) EXEC_LINE="$EXEC_PATH" ;;
esac
cat > "$TMP_DIR/$APP.desktop" <<EOF
[Desktop Entry]
Type=Application
Name=MCHOSE Control
GenericName=Keyboard Configurator
Comment=Configure MCHOSE keyboards, lighting, macros and profiles
Exec=$EXEC_LINE
Icon=$APP
Terminal=false
Categories=Utility;Settings;
Keywords=MCHOSE;keyboard;HID;lighting;macro;RGB;
StartupNotify=false
StartupWMClass=$APP
EOF
install_file 644 "$TMP_DIR/$APP.desktop" "$DESKTOP_DIR/$APP.desktop"
if command -v update-desktop-database >/dev/null 2>&1; then
    update-desktop-database "$DESKTOP_DIR" >/dev/null 2>&1 || true
fi

UDEV_OK=1
if [ "$INSTALL_UDEV" -eq 1 ]; then
    if [ -f "$SRC/99-$APP.rules" ]; then
        info "Installing udev rule (may ask for your password)"
        if run_priv mkdir -p "$(dirname "$UDEV_RULE")" \
            && run_priv install -m 644 "$SRC/99-$APP.rules" "$UDEV_RULE"; then
            reload_udev
        else
            UDEV_OK=0
            warn "could not install the udev rule; HID access may require root"
            if [ -f "$DOC_DIR/99-$APP.rules" ]; then
                printf '  Install it manually with:\n    sudo install -Dm644 "%s" %s\n' \
                    "$DOC_DIR/99-$APP.rules" "$UDEV_RULE" >&2
            fi
        fi
    fi
fi

printf '\nMCHOSE Control %s installed.\n' "$VERSION"
printf '  Binary:   %s\n' "$BIN_DIR/$APP"
printf '  Launcher: MCHOSE Control (in your app menu)\n'

case ":$PATH:" in
    *":$BIN_DIR:"*) ;;
    *)
        printf '\nNote: %s is not on your PATH yet. Add this to your shell profile:\n' "$BIN_DIR"
        printf '  export PATH="%s:$PATH"\n' "$BIN_DIR"
        ;;
esac

if [ "$INSTALL_UDEV" -eq 1 ] && [ "$UDEV_OK" -eq 1 ]; then
    printf '\nReplug your MCHOSE keyboard or 2.4 GHz receiver so the udev rule takes effect.\n'
fi
printf 'Start it from your app menu or run: %s\n' "$BIN_DIR/$APP"

if [ "$RUN_APP" -eq 1 ]; then
    info "Launching MCHOSE Control"
    "$BIN_DIR/$APP" >/dev/null 2>&1 &
fi
