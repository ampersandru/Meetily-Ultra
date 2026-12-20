Meetily Ultra 0.4.3 improves live transcription recovery, speaker labeling and transcript navigation (merged PR6).

- Recover live Cohere failures with one same-model reload/retry, an explicit Restart transcription control, a bounded 64-chunk queue and visible gap reporting. Stop interrupts recovery; tiny tails do not invalidate the model.
- Stabilize voice decisions and reject overlapping/ambiguous automatic learning evidence. Automatic guesses do not train themselves. Explicitly confirmed names and microphone/source provenance remain distinct from model speaker numbers.
- Restore duration-limited transcript grouping, full-row bookmarks, highlights across source fragments, word seeking and compact live panel tabs. Display changes preserve stored transcript text and timestamps.
- Index printable Windows-1252 text/CSV and BOM-marked UTF-16 as well as UTF-8. Malformed Unicode and binary input remain rejected.
- Hide Guest segments during a call without deleting saved/exported turns or audio.

PR7's experimental multi-user server/client work is not included in this release.

Downloads: Windows x64 CPU setup, Windows NVIDIA CUDA setup, macOS Apple Silicon DMG and macOS Intel DMG. The CUDA installer must pass full SM75/80/86/89/120 coverage and local package/native checks before publication. CPU/macOS packages are built and verified on GitHub. SHA256SUMS.txt covers all four installers.

macOS 14.2+; Windows local AI requires AVX2. CUDA requires a CUDA 13-compatible NVIDIA driver. Installers retain the existing Ultra identity/data. No installer is applied automatically by publishing. Windows installers are not Authenticode signed and macOS builds use ad-hoc signing, not Developer ID notarization. Package/tests do not establish every physical capture device, speaker-recognition accuracy or GPU model inference. AI output needs review; configured remote providers receive the content needed for their work. MIT license; third-party notices retained.
