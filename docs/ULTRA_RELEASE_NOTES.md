Meetily Ultra 0.4.4 fixes Windows Whisper build portability for issue #8.

- Prevent host-native AVX-512 specialization from entering Windows Whisper CPU/CUDA builds. Keep the supported AVX2 baseline and all existing NVIDIA GPU architecture targets.
- Apply the CMake portability hook through the variables actually forwarded by whisper-rs-sys 0.11.1. Plain GGML_NATIVE environment settings alone were insufficient.
- Verify native caches and generated compiler flags before Windows bundling and release verification. Reject stale host-native caches rather than repackaging unsafe executables. Windows compiled caches use a new namespace.
- Retain the v0.4.3 live Cohere recovery, speaker/transcript and legacy text improvements. No new runtime features or PR7 server/client changes are included.

Validation: portability policy/cache/flag regressions and CUDA packaging guards pass. A fresh portable Windows CPU build loaded large-v3-turbo-q5_0 and created its Whisper state on a Ryzen 7 9800X3D without private meeting audio. That CPU supports both AVX2 and AVX-512; this does not replace a retest on an AVX2-only machine such as the reported i5-14600KF.

Downloads: Windows x64 CPU setup, Windows NVIDIA CUDA setup, macOS Apple Silicon DMG and macOS Intel DMG. Full CUDA requires SM75/80/86/89/120 package verification before publication. CPU/macOS packages are built and verified on GitHub; SHA256SUMS.txt covers all four installers.

Windows local AI requires AVX2; CUDA requires a CUDA 13-compatible NVIDIA driver. macOS 14.2+. Installers retain the existing Ultra identity/data and are not automatically installed by publication. Windows installers are not Authenticode signed; macOS builds use ad-hoc signing, not Developer ID notarization. Optional model/audio tests do not establish recognition accuracy or physical capture quality on every computer. AI output needs review. MIT license; third-party notices retained.
