#!/usr/bin/env bash
# HostCode first-run tools setup (Linux). Run only with user consent.
set -u
if command -v apt-get >/dev/null 2>&1; then
  sudo apt-get update && sudo apt-get install -y git gcc pkg-config libxkbcommon-dev libwayland-dev libx11-dev libxcursor-dev libxrandr-dev libxi-dev libvulkan-dev
elif command -v dnf >/dev/null 2>&1; then
  sudo dnf install -y git gcc pkgconf-pkg-config libxkbcommon-devel wayland-devel libX11-devel libXcursor-devel libXrandr-devel libXi-devel vulkan-loader-devel
elif command -v pacman >/dev/null 2>&1; then
  sudo pacman -S --needed git gcc pkgconf libxkbcommon wayland libx11 libxcursor libxrandr libxi vulkan-icd-loader
else
  echo "Package manager pehchana nahi gaya; git + gcc haath se lagao."
fi
if ! command -v cargo >/dev/null 2>&1; then
  curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh -s -- -y
fi
export PATH="$HOME/.cargo/bin:$PATH"
git --version; gcc --version | head -1; rustc --version; cargo --version
