#!/usr/bin/env bash
# HostCode first-run tools setup (macOS). Run only with user consent.
set -u
if ! xcode-select -p >/dev/null 2>&1; then
  echo "Xcode Command Line Tools Apple se aayenge (git + clang isi me hai)..."
  xcode-select --install
  echo "Install khatm hone ke baad ye script dobara chalao."
  exit 0
fi
if ! command -v cargo >/dev/null 2>&1; then
  curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh -s -- -y
fi
export PATH="$HOME/.cargo/bin:$PATH"
git --version; rustc --version; cargo --version
