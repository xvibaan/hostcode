<#
.SYNOPSIS
    Launches HostCode GUI using Mesa3D llvmpipe CPU software rendering.

.PARAMETER ExeDir
    Directory containing hostcode-gui.exe, opengl32.dll, and libgallium_wgl.dll.
    Defaults to the script's directory, falling back to ..\..\target\release.

.PARAMETER Threads
    Optional LP_NUM_THREADS cap for Mesa llvmpipe (recommended: 4 on shared
    multi-user Windows Server 2019 RDSH hosts; 0 = Mesa default / all cores).

.PARAMETER VerboseLog
    Enables RUST_LOG=hostcode_gui=debug,egui_glow=info for startup diagnostics.

.PARAMETER AppArgs
    Additional arguments forwarded to hostcode-gui.exe (e.g. files to open).
#>
[CmdletBinding()]
param(
    [string]$ExeDir = "",
    [int]$Threads = 0,
    [switch]$VerboseLog,
    [Parameter(ValueFromRemainingArguments = $true)]
    [string[]]$AppArgs = @()
)

Set-StrictMode -Version Latest
$ErrorActionPreference = "Stop"

$ScriptDir = Split-Path -Parent $MyInvocation.MyCommand.Path
if (-not $ExeDir) {
    if (Test-Path -LiteralPath (Join-Path $ScriptDir "hostcode-gui.exe")) {
        $ExeDir = $ScriptDir
    } elseif (Test-Path -LiteralPath (Join-Path $ScriptDir "..\..\target\release\hostcode-gui.exe")) {
        $ExeDir = (Resolve-Path (Join-Path $ScriptDir "..\..\target\release")).Path
    } elseif (Test-Path -LiteralPath (Join-Path $ScriptDir "..\..\target\debug\hostcode-gui.exe")) {
        $ExeDir = (Resolve-Path (Join-Path $ScriptDir "..\..\target\debug")).Path
    } else {
        throw "hostcode-gui.exe not found. Build with: cargo build --release -p host-gui --locked"
    }
}

$ExePath = Join-Path $ExeDir "hostcode-gui.exe"
$OpenGlDll = Join-Path $ExeDir "opengl32.dll"
$GalliumDll = Join-Path $ExeDir "libgallium_wgl.dll"

if (-not (Test-Path -LiteralPath $OpenGlDll) -or -not (Test-Path -LiteralPath $GalliumDll)) {
    throw @"
Missing Mesa3D x64 DLLs in $ExeDir.
Expected:
  - $OpenGlDll
  - $GalliumDll
Run:
  powershell -ExecutionPolicy Bypass -File packaging\windows\fetch-mesa-llvmpipe.ps1 -OutDir "$ExeDir"
"@
}

$env:HOSTCODE_RENDERER = "llvmpipe"
$env:GALLIUM_DRIVER = "llvmpipe"
$env:LIBGL_ALWAYS_SOFTWARE = "1"
$env:MESA_GL_VERSION_OVERRIDE = "4.5"
$env:MESA_GLSL_VERSION_OVERRIDE = "450"
if ($Threads -gt 0) {
    $env:LP_NUM_THREADS = "$Threads"
}
if ($VerboseLog) {
    $env:RUST_LOG = "hostcode_gui=debug,egui_glow=info"
} elseif (-not $env:RUST_LOG) {
    $env:RUST_LOG = "hostcode_gui=info"
}

Write-Host "[HostCode] Launching $ExePath (HOSTCODE_RENDERER=llvmpipe, GALLIUM_DRIVER=llvmpipe)"
& $ExePath @AppArgs
exit $LASTEXITCODE
