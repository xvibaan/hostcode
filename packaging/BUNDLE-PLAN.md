# HostCode one-click package — per-OS bundle plan

Status: prepared locally, NOT published. Publish only on maintainer approval.
Signing workflow taiyar hai (packaging/CODE-SIGNING.md); secret na ho to
unsigned build banta hai, SmartScreen/Gatekeeper warning aa sakta hai.

## Sach ye hai: sab kuch andar daalna sahi nahi hoga
Editor kholne ke liye sirf HostCode installer chahiye (~5 MB, v0.26.0 report).
Git/Rust/compiler sirf tab chahiye jab user apna code build/run kare.
Poora offline bundle daalne se size andaza 800 MB-1.5 GB ho jayega,
har update par utna hi download hoga, aur do cheezein legally bundle
hi nahi ho sakti:
- MSVC Build Tools: Microsoft ka hai, redistribute nahi kar sakte.
- Xcode Command Line Tools: Apple ka hai, bundle nahi kar sakte,
  sirf `xcode-select --install` se Apple se aata hai.
Isliye sahi design: chhota one-click installer + andar ek
`setup-tools` script. Pehli baar chalane par woh official jagah se
jo missing hai wahi lata hai. Jo pehle se laga hai use chhuta nahi.

## Windows package (MSI + ZIP, x64/x86/ARM64 alag)
Andar: hostcode.exe, hostcode-gui.exe, LICENSE, NOTICE, README,
setup-tools.ps1, BUNDLE-PLAN.md.
setup-tools.ps1 (user ki haan par, winget se official):
- Git for Windows (Git.Git)
- Rustup (Rustlang.Rustup) + stable-x86_64-pc-windows-gnu toolchain
  GNU raasta lene se MSVC Build Tools ki zaroorat nahi padti.
- MinGW-w64 GCC linker check; na mile to saaf report, chupchaap fail nahi.
Size andaza: installer ~5 MB; pehle setup par download 300-600 MB,
disk par toolchain 500 MB-1 GB. Offline Full ZIP banana ho to
MinGit (~45 MB) + rustup toolchain + MinGW milakar ~800 MB-1.2 GB.
Seema: kuch crates jo MSVC-only library maangte hain GNU par nahi
chalenge; HostCode khud GNU par test karke hi ye daava pakka hoga.

## macOS package (DMG + tar.gz, Apple Silicon/Intel alag; 32-bit mumkin nahi)
Andar: HostCode.app (hostcode-gui + hostcode), setup-tools.sh
(app ke Contents/Resources me), BUNDLE-PLAN.md.
setup-tools.sh:
- Xcode Command Line Tools: `xcode-select --install` (Apple se,
  bundle nahi ho sakta; isse git + clang dono aa jate hain)
- Rust via official rustup script
Size andaza: DMG ~5 MB; CLT download 1-3 GB (Apple ke server se),
Rust toolchain 300-500 MB disk.

## Linux package (.deb + tar.gz, x64/x86/ARM64 alag; Chromebook Linux raaste se)
Andar: hostcode, hostcode-gui, desktop entry, install.sh,
setup-tools.sh, BUNDLE-PLAN.md. .deb Depends me runtime libraries.
setup-tools.sh (distro pehchankar apt/dnf/pacman, sudo user dega):
- git, gcc, pkg-config, GUI dev libraries (xkbcommon/wayland/X11/Vulkan)
- Rust via official rustup script
Size andaza: package ~5 MB; setup download 100-300 MB.

## Aage ke kadam (maintainer haan par)
1. Windows GNU build asal RDP/machine par test karke pakka karo.
2. Code signing: workflow taiyar hai, Host certificate lekar GitHub
   Secrets dale (packaging/CODE-SIGNING.md), phir test release verify kare.
3. Agar offline Full package chahiye to alag bada download rakho,
   default chhota installer hi rakho taaki zyada log turant use karein.
