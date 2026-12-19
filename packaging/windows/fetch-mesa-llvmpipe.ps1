<#
.SYNOPSIS
    Downloads a pinned Mesa3D release for Windows x64 from pal1000/mesa-dist-win,
    verifies its SHA-256 checksum (fail-closed), extracts only the two Desktop OpenGL
    (llvmpipe) DLLs needed for HostCode, and assembles a ready-to-run folder.

.DESCRIPTION
    HostCode uses eframe/egui (wgpu first, glow/OpenGL fallback). On Windows Server 2019
    over RDP without a GPU, DX12 WARP is frequently unavailable and Windows' built-in
    System32\opengl32.dll only implements OpenGL 1.1 (GDI Generic). Placing Mesa3D's
    x64 opengl32.dll and libgallium_wgl.dll alongside hostcode-gui.exe enables full
    OpenGL 4.5 CPU software rendering via llvmpipe while keeping hardware DX12/Vulkan GPU
    acceleration untouched on machines that have a real GPU.

    No "latest" URLs are used. Every download is pinned to Mesa3D 26.3.2 with its
    official GitHub Release SHA-256 digest.

.PARAMETER OutDir
    Target directory containing (or that will contain) hostcode-gui.exe.
    Default: ".\target\release"

.PARAMETER Flavor
    Mesa3D build flavor: "mingw" (default; no VC++ Redistributable required, ~3-5% faster
    on SSSE3+ x64 CPUs) or "msvc" (requires Microsoft Visual C++ 2015-2022 x64 Redistributable).

.PARAMETER ArchivePath
    Optional path to a pre-downloaded mesa3d-26.3.2-release-*.7z archive for air-gapped
    Windows Server 2019 environments. Still SHA-256 verified before extraction.

.EXAMPLE
    powershell -ExecutionPolicy Bypass -File packaging\windows\fetch-mesa-llvmpipe.ps1 -OutDir target\release

.EXAMPLE
    powershell -ExecutionPolicy Bypass -File packaging\windows\fetch-mesa-llvmpipe.ps1 -OutDir C:\HostCode -Flavor msvc

.EXAMPLE
    powershell -ExecutionPolicy Bypass -File packaging\windows\fetch-mesa-llvmpipe.ps1 -OutDir target\release -ArchivePath C:\offline\mesa3d-26.3.2-release-mingw.7z
#>
[CmdletBinding()]
param(
    [string]$OutDir = ".\target\release",
    [ValidateSet("mingw", "msvc")]
    [string]$Flavor = "mingw",
    [string]$ArchivePath = ""
)

Set-StrictMode -Version Latest
$ErrorActionPreference = "Stop"

# Pinned upstream release: https://github.com/pal1000/mesa-dist-win/releases/tag/26.3.2
# Published: 2026-12-18T07:13:39Z (Mesa3D 26.3.2)
$PinnedVersion = "26.3.2"
$Catalog = @{
    "mingw" = @{
        FileName = "mesa3d-26.3.2-release-mingw.7z"
        Url      = "https://github.com/pal1000/mesa-dist-win/releases/download/26.3.2/mesa3d-26.3.2-release-mingw.7z"
        Sha256   = "51c13c9c6fa0226d89141ccd6745a1352733fee6ecbcb99699599de64f49cbd7"
    }
    "msvc" = @{
        FileName = "mesa3d-26.3.2-release-msvc.7z"
        Url      = "https://github.com/pal1000/mesa-dist-win/releases/download/26.3.2/mesa3d-26.3.2-release-msvc.7z"
        Sha256   = "c84f03ab5732298821e9d72c9d459f5301a1f1a98ce9a195f0e5fabfc8056d08"
    }
}

$Spec = $Catalog[$Flavor]
$ScriptDir = Split-Path -Parent $MyInvocation.MyCommand.Path
$RepoRoot  = Resolve-Path (Join-Path $ScriptDir "..\..") -ErrorAction SilentlyContinue

function Find-SevenZip {
    $candidates = @(
        (Get-Command "7z.exe" -ErrorAction SilentlyContinue | Select-Object -ExpandProperty Source -ErrorAction SilentlyContinue),
        (Get-Command "7zz.exe" -ErrorAction SilentlyContinue | Select-Object -ExpandProperty Source -ErrorAction SilentlyContinue),
        "C:\Program Files\7-Zip\7z.exe",
        "C:\Program Files (x86)\7-Zip\7z.exe"
    )
    foreach ($c in $candidates) {
        if ($c -and (Test-Path -LiteralPath $c)) {
            return $c
        }
    }
    return $null
}

function Assert-Pe64Dll([string]$Path) {
    $bytes = [System.IO.File]::ReadAllBytes($Path)
    if ($bytes.Length -lt 64 -or $bytes[0] -ne 0x4D -or $bytes[1] -ne 0x5A) {
        throw "Invalid PE header (missing MZ) in $Path"
    }
    $peOffset = [System.BitConverter]::ToInt32($bytes, 60)
    if ($peOffset -lt 0 -or ($peOffset + 6) -gt $bytes.Length) {
        throw "Corrupt PE header offset in $Path"
    }
    $sig = [System.Text.Encoding]::ASCII.GetString($bytes, $peOffset, 4)
    if ($sig -ne "PE`0`0") {
        throw "Invalid PE signature in $Path"
    }
    $machine = [System.BitConverter]::ToUInt16($bytes, $peOffset + 4)
    if ($machine -ne 0x8664) {
        throw "Expected x64 (AMD64, 0x8664) DLL but found machine=0x$($machine.ToString('X4')) in $Path"
    }
}

# Ensure TLS 1.2 on Windows Server 2019 / PowerShell 5.1
[Net.ServicePointManager]::SecurityProtocol = [Net.SecurityProtocolType]::Tls12

$TempRoot = Join-Path ([System.IO.Path]::GetTempPath()) ("hostcode-mesa-" + [Guid]::NewGuid().ToString("N"))
New-Item -ItemType Directory -Path $TempRoot -Force | Out-Null

try {
    if ($ArchivePath) {
        if (-not (Test-Path -LiteralPath $ArchivePath)) {
            throw "Provided -ArchivePath does not exist: $ArchivePath"
        }
        $LocalArchive = (Resolve-Path -LiteralPath $ArchivePath).Path
        Write-Host "Using local archive: $LocalArchive"
    } else {
        $LocalArchive = Join-Path $TempRoot $Spec.FileName
        Write-Host "Downloading pinned Mesa3D $PinnedVersion ($Flavor)..."
        Write-Host "  URL: $($Spec.Url)"
        if (Get-Command "curl.exe" -ErrorAction SilentlyContinue) {
            & curl.exe --fail --location --retry 3 --output $LocalArchive $Spec.Url
            if ($LASTEXITCODE -ne 0) {
                throw "curl.exe download failed with exit code $LASTEXITCODE"
            }
        } else {
            Invoke-WebRequest -Uri $Spec.Url -OutFile $LocalArchive -UseBasicParsing
        }
    }

    Write-Host "Verifying SHA-256 digest..."
    $ActualHash = (Get-FileHash -LiteralPath $LocalArchive -Algorithm SHA256).Hash.ToLowerInvariant()
    if ($ActualHash -ne $Spec.Sha256) {
        throw @"
SHA-256 verification FAILED (fail-closed — aborting without extracting).
  File:     $LocalArchive
  Expected: $($Spec.Sha256)
  Actual:   $ActualHash
"@
    }
    Write-Host "  SHA-256 OK: $ActualHash"

    $SevenZip = Find-SevenZip
    $ExtractDir = Join-Path $TempRoot "extracted"
    New-Item -ItemType Directory -Path $ExtractDir -Force | Out-Null

    if ($SevenZip) {
        Write-Host "Extracting x64\opengl32.dll and x64\libgallium_wgl.dll using $SevenZip..."
        & $SevenZip e -y "-o$ExtractDir" $LocalArchive "x64\opengl32.dll" "x64\libgallium_wgl.dll" | Out-Null
        if ($LASTEXITCODE -ne 0) {
            throw "7-Zip extraction failed with exit code $LASTEXITCODE"
        }
    } else {
        throw @"
7-Zip (7z.exe) was not found in PATH or C:\Program Files\7-Zip\7z.exe.
Windows Server 2019 does not include a built-in .7z extractor.
Install 7-Zip from https://7-zip.org/ (or extract x64\opengl32.dll and x64\libgallium_wgl.dll
from $LocalArchive into $OutDir manually) and re-run this script.
"@
    }

    # Verify both required Mesa 25.0+/26.3.2 DLLs exist and are x64 PE32+
    $RequiredDlls = @("opengl32.dll", "libgallium_wgl.dll")
    foreach ($dll in $RequiredDlls) {
        $extractedPath = Join-Path $ExtractDir $dll
        if (-not (Test-Path -LiteralPath $extractedPath)) {
            throw "Expected DLL '$dll' was not found in archive x64\ directory."
        }
        Assert-Pe64Dll -Path $extractedPath
    }

    # Assemble target directory
    if (-not (Test-Path -LiteralPath $OutDir)) {
        New-Item -ItemType Directory -Path $OutDir -Force | Out-Null
    }
    $ResolvedOutDir = (Resolve-Path -LiteralPath $OutDir).Path

    foreach ($dll in $RequiredDlls) {
        Copy-Item -LiteralPath (Join-Path $ExtractDir $dll) -Destination (Join-Path $ResolvedOutDir $dll) -Force
    }

    # Copy launchers and third-party license notices alongside the DLLs when available
    $HelperFiles = @(
        (Join-Path $ScriptDir "run-hostcode-software.cmd"),
        (Join-Path $ScriptDir "run-hostcode-software.ps1")
    )
    if ($RepoRoot) {
        $HelperFiles += (Join-Path $RepoRoot.Path "THIRD_PARTY_LICENSES.txt")
    }
    foreach ($src in $HelperFiles) {
        if (Test-Path -LiteralPath $src) {
            Copy-Item -LiteralPath $src -Destination $ResolvedOutDir -Force
        }
    }

    Write-Host ""
    Write-Host "Mesa3D $PinnedVersion ($Flavor, x64) llvmpipe bundle assembled in:"
    Write-Host "  $ResolvedOutDir"
    Write-Host ""
    Write-Host "Installed DLLs (note: libglapi.dll was removed in Mesa 25.0+; dxil.dll intentionally omitted):"
    foreach ($dll in $RequiredDlls) {
        $f = Get-Item -LiteralPath (Join-Path $ResolvedOutDir $dll)
        Write-Host ("  - {0,-22} {1,10:N0} bytes (x64 PE32+ verified)" -f $f.Name, $f.Length)
    }
    Write-Host ""
    Write-Host "Next step:"
    Write-Host "  Run hostcode-gui.exe directly (auto-uses GPU if present, or Mesa llvmpipe on Server 2019 RDP),"
    Write-Host "  or launch explicitly in software mode with: run-hostcode-software.cmd"
}
finally {
    if (Test-Path -LiteralPath $TempRoot) {
        Remove-Item -LiteralPath $TempRoot -Recurse -Force -ErrorAction SilentlyContinue
    }
}
