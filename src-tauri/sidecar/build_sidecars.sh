#!/usr/bin/env bash
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "$0")/../.." && pwd)"
PY="$ROOT_DIR/backend/.venv/bin/python"
PYI="$ROOT_DIR/backend/.venv/bin/pyinstaller"
OUT_DIR="$ROOT_DIR/src-tauri/binaries"

if [ ! -x "$PYI" ]; then
  echo "[ERROR] PyInstaller not found at $PYI. Run: backend/.venv/bin/pip install pyinstaller"
  exit 1
fi

ARCH="$(uname -m)"
OS="$(uname -s)"
if [ "$OS" = "Darwin" ]; then
  if [ "$ARCH" = "arm64" ]; then
    TRIPLE="aarch64-apple-darwin"
  else
    TRIPLE="x86_64-apple-darwin"
  fi
elif [ "$OS" = "Linux" ]; then
  if [ "$ARCH" = "aarch64" ]; then
    TRIPLE="aarch64-unknown-linux-gnu"
  else
    TRIPLE="x86_64-unknown-linux-gnu"
  fi
else
  echo "[ERROR] Unsupported OS for this script: $OS"
  exit 1
fi

mkdir -p "$OUT_DIR"
WORK_TMP="$(mktemp -d)"
trap 'rm -rf "$WORK_TMP"' EXIT

"$PYI" --noconfirm --onefile --clean \
  --name "clarix-backend-$TRIPLE" \
  --paths "$ROOT_DIR/backend" \
  --distpath "$OUT_DIR" \
  --workpath "$WORK_TMP/main" \
  --specpath "$WORK_TMP/spec" \
  --collect-submodules clarix \
  --collect-submodules uvicorn \
  --collect-submodules fastapi \
  --collect-submodules starlette \
  --hidden-import cryptography.fernet \
  --hidden-import psutil \
  --hidden-import email.policy \
  "$ROOT_DIR/src-tauri/sidecar/backend_entry.py"

"$PYI" --noconfirm --onefile --clean \
  --name "clarix-networkops-$TRIPLE" \
  --paths "$ROOT_DIR/backend/network-service" \
  --distpath "$OUT_DIR" \
  --workpath "$WORK_TMP/net" \
  --specpath "$WORK_TMP/spec" \
  --collect-submodules networkops \
  --collect-submodules uvicorn \
  --collect-submodules fastapi \
  --collect-submodules pydantic \
  "$ROOT_DIR/src-tauri/sidecar/networkops_entry.py"

echo "[OK] Built sidecars for $TRIPLE in $OUT_DIR"
