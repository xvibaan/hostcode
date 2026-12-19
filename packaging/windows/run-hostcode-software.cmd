@echo off
setlocal EnableExtensions

REM HostCode software-rendering launcher for Windows Server 2019 over RDP (no GPU).
REM Forces Mesa3D llvmpipe via glow (OpenGL 4.5 on CPU).
REM
REM Required DLLs next to hostcode-gui.exe:
REM   - opengl32.dll        (Mesa3D WGL runtime loader, x64)
REM   - libgallium_wgl.dll  (Mesa3D Gallium megadriver with llvmpipe, x64)

set "APP_DIR=%~dp0"
if "%APP_DIR:~-1%"=="\" set "APP_DIR=%APP_DIR:~0,-1%"

if exist "%APP_DIR%\hostcode-gui.exe" (
    set "EXE_DIR=%APP_DIR%"
) else if exist "%APP_DIR%\..\..\target\release\hostcode-gui.exe" (
    for %%I in ("%APP_DIR%\..\..\target\release") do set "EXE_DIR=%%~fI"
) else if exist "%APP_DIR%\..\..\target\debug\hostcode-gui.exe" (
    for %%I in ("%APP_DIR%\..\..\target\debug") do set "EXE_DIR=%%~fI"
) else (
    echo [HostCode] ERROR: hostcode-gui.exe not found in "%APP_DIR%" or target\release.
    echo [HostCode] Build first: cargo build --release -p host-gui --locked
    exit /b 1
)

if not exist "%EXE_DIR%\opengl32.dll" goto :missing_mesa
if not exist "%EXE_DIR%\libgallium_wgl.dll" goto :missing_mesa

REM Force HostCode to use glow with Mesa3D llvmpipe (CPU OpenGL 4.5).
set "HOSTCODE_RENDERER=llvmpipe"
set "GALLIUM_DRIVER=llvmpipe"
set "LIBGL_ALWAYS_SOFTWARE=1"
set "MESA_GL_VERSION_OVERRIDE=4.5"
set "MESA_GLSL_VERSION_OVERRIDE=450"

REM Optional: uncomment or set LP_NUM_THREADS before calling this script to cap
REM CPU threads on shared multi-user RDSH servers (e.g. set LP_NUM_THREADS=4).
if not defined RUST_LOG set "RUST_LOG=hostcode_gui=info"

echo [HostCode] Launching "%EXE_DIR%\hostcode-gui.exe" with Mesa llvmpipe (CPU OpenGL)...
"%EXE_DIR%\hostcode-gui.exe" %*
exit /b %ERRORLEVEL%

:missing_mesa
echo [HostCode] ERROR: Missing Mesa3D x64 DLLs next to hostcode-gui.exe in:
echo            %EXE_DIR%
echo.
echo Expected files:
echo   - %EXE_DIR%\opengl32.dll
echo   - %EXE_DIR%\libgallium_wgl.dll
echo.
echo Run the pinned fetcher from the repository root:
echo   powershell -ExecutionPolicy Bypass -File packaging\windows\fetch-mesa-llvmpipe.ps1 -OutDir "%EXE_DIR%"
exit /b 1
