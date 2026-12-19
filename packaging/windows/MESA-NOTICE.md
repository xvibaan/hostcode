# Bundled Mesa llvmpipe (Windows x64/x86 packages only)

The `mesa/` folder next to `hostcode-gui.exe` contains unmodified
`opengl32.dll` and `libgallium_wgl.dll` from Mesa 25.2.2 (MSVC build),
taken at package-build time from the mesa-dist-win release
https://github.com/pal1000/mesa-dist-win/releases/tag/25.2.2
(asset `mesa3d-25.2.2-release-msvc.7z`, digest checked against the
GitHub release asset digest when available).

They are used only as a last-resort CPU software OpenGL renderer
(llvmpipe) when no GPU/WARP/OpenGL 2.0+ is available, e.g. Windows
Server RDP sessions. HostCode relaunches itself with
`HOSTCODE_RENDERER=mesa` and `GALLIUM_DRIVER=llvmpipe` for that path;
normal GPU machines never load these DLLs.

Licences:
- Mesa: MIT licence (some files carry their own licences).
  Source and full licence texts: https://gitlab.freedesktop.org/mesa/mesa
  (see `licenses/` in that repository).
- LLVM (linked into llvmpipe): Apache License v2.0 with LLVM Exceptions.
  https://llvm.org/LICENSE.txt
- mesa-dist-win packaging: MIT licence.
  https://github.com/pal1000/mesa-dist-win

Mesa, llvmpipe and LLVM are not HostCode/ViBAAN products; their
copyright and licence notices are retained here as required.
