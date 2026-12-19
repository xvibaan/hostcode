# HostCode code signing — taiyari ho gayi hai

Status: workflow taiyar hai, certificate/secret abhi nahi laga.
Secret na ho to build rukta nahi — unsigned package banta hai, bas
Windows SmartScreen / macOS Gatekeeper pehli baar warning de sakta hai.
Asli certificate kharidna aur secret dalna maintainer (Host) khud karega.
Secret chat, code ya repo me kabhi mat dalo — sirf GitHub Secrets me.

## Kahan taiyar hai

- `.github/workflows/release.yml` — Windows exe Authenticode sign,
  macOS binary Developer ID sign (package banne se pehle).
- `.github/workflows/installers.yml` — Windows exe + MSI sign,
  macOS HostCode.app sign, DMG notarize + staple, uske baad
  SHA256SUMS.txt dobara banta hai. Linux .deb + .tar.gz +
  SHA256SUMS.txt par GPG detached signature (.asc) banta hai.
- `.github/workflows/release.yml` — Linux .tar.gz par bhi GPG
  detached signature (.asc) banta hai aur release me judta hai.
- Public key ki jagah: `packaging/linux/hostcode-signing-key.asc`
  (abhi placeholder hai; asli public key Host dalega, tabhi woh
  package/release ke saath jayegi).
- Har signing step sirf tab chalta hai jab uska secret maujood ho;
  warna warning ke saath skip ho jata hai aur build aage badhta hai.
- Certificate file runner par temporary jagah banti hai aur step ke
  baad delete ho jati hai. Timestamp server laga hai, taaki certificate
  expire hone ke baad bhi purani signed file valid rahe.

## Secret naam (GitHub repo → Settings → Secrets and variables → Actions)

Windows:
- `WINDOWS_CERT_PFX_BASE64` — Authenticode certificate (.pfx) ka base64
- `WINDOWS_CERT_PASSWORD` — us .pfx ka password

macOS:
- `MACOS_CERT_P12_BASE64` — Developer ID Application certificate (.p12) ka base64
- `MACOS_CERT_PASSWORD` — us .p12 ka password
- `MACOS_SIGNING_IDENTITY` — optional, jaise
  `Developer ID Application: Naam (TEAMID)`. Na do to workflow
  certificate se khud pehchan lega.
- `APPLE_ID` — Apple Developer account wali email
- `APPLE_TEAM_ID` — Apple Developer Team ID
- `APPLE_APP_PASSWORD` — Apple ID ka app-specific password
  (appleid.apple.com se banta hai, asal Apple password nahi)

Linux GPG (certificate kharidna nahi padta, key khud banti hai, free):
- `LINUX_GPG_PRIVATE_KEY` — private key ka armored export
  (`gpg --armor --export-secret-keys <KEY_ID>` ka poora output)
- `LINUX_GPG_PASSPHRASE` — optional, key par passphrase rakha ho to
- `LINUX_GPG_KEY_ID` — optional, key fingerprint/ID; na do to workflow
  import hui pehli secret key khud chun lega

## Host ko kya karna padega

1. Windows certificate lo (paid, har saal renew hota hai):
   kisi trusted CA se OV ya EV code-signing certificate, ya
   Microsoft Azure Trusted Signing. OV par SmartScreen reputation
   dheere banti hai; EV par turant bharosa milta hai par mehenga hai.
   Certificate ko .pfx export karke base64 banao:
   - Windows PowerShell: `[Convert]::ToBase64String([IO.File]::ReadAllBytes("cert.pfx"))`
   - Linux/macOS: `base64 -i cert.pfx`
   Phir upar wale do Windows secret GitHub me dalo.
2. Apple Developer Program join karo (paid, har saal renew hota hai).
   developer.apple.com par "Developer ID Application" certificate banao,
   Mac ke Keychain Access se private key samet .p12 export karo,
   base64 banao, aur upar wale macOS secret GitHub me dalo.
   App-specific password appleid.apple.com → Sign-In and Security se banao.
3. Linux GPG key khud banao (free hai, koi certificate nahi kharidna):
   Apne computer par chalao, private key chat/repo me kabhi mat dalo:
   - `gpg --full-generate-key` (naam ViBAAN, email apni, passphrase rakho)
   - Fingerprint dekho: `gpg --list-secret-keys --keyid-format=long`
   - Public key file me dalo (placeholder badal kar):
     `gpg --armor --export <KEY_ID> > packaging/linux/hostcode-signing-key.asc`
     Ye file repo me commit karo — public key sabko dena hi hai.
   - Private key sirf GitHub secret me dalo:
     `gpg --armor --export-secret-keys <KEY_ID>` ka output copy karke
     `LINUX_GPG_PRIVATE_KEY` secret banao, passphrase
     `LINUX_GPG_PASSPHRASE` me dalo.
   - Private key ka offline backup apne paas surakshit rakho; key kho
     gayi ya leak hui to nayi key banakar public key file badalna padega.
   User verify aise karega:
   `gpg --import hostcode-signing-key.asc` phir
   `gpg --verify hostcode_<version>_amd64.deb.asc hostcode_<version>_amd64.deb`
4. Secret dalne ke baad ek test tag (jaise `v0.26.2`) push karke ya
   Actions se workflow manually chalakar dekho:
   - Windows: signed exe/MSI par right-click → Properties → Digital Signatures
   - macOS: DMG kholo, Gatekeeper bina warning ke khulna chahiye;
     workflow log me notarize + staple success dikhega.
5. Certificate expire hone se pehle renew karke secret badal do.
   Purani release dobara sign nahi hoti; nayi release naye cert se bane gi.

## Seema / sach

- Ye sirf taiyari hai: asal signed build tabhi pakka hoga jab Host
  secret dalke ek asal release chalakar verify kare.
- Linux GPG detached signing taiyar hai (.deb/.tar.gz/SHA256SUMS par
  .asc); ye .deb ke andar wali dpkg-sig signing nahi hai, GitHub release
  se download verify karne ka aam tareeka hai. Asli key Host banayega.
- Signing se size par koi khaas farak nahi padta (kuch KB).
