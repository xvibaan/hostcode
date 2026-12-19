# HostCode first-run tools setup (Windows). Run only with user consent.
# Installs missing Git + Rust (GNU toolchain, so no MSVC needed) via winget.
$ErrorActionPreference = "Continue"
function Have($n) { [bool](Get-Command $n -ErrorAction SilentlyContinue) }
if (-not (Have winget)) { Write-Host "winget nahi mila. Microsoft Store se App Installer lagao, phir dobara chalao."; exit 1 }
if (-not (Have git)) { winget install --id Git.Git -e --accept-source-agreements --accept-package-agreements }
if (-not (Have rustup)) { winget install --id Rustlang.Rustup -e --accept-source-agreements --accept-package-agreements }
$env:Path = "$env:USERPROFILE\.cargo\bin;$env:Path"
if (Have rustup) {
  rustup toolchain install stable-x86_64-pc-windows-gnu
  rustup default stable-x86_64-pc-windows-gnu
}
if (-not (Have gcc)) { Write-Host "MinGW-w64 GCC linker nahi mila. GNU Rust linking ke liye chahiye; winget search mingw se official package chuno." }
Write-Host "Check:"; git --version; rustc --version; cargo --version
