# Meetily Ultra releases

Ultra's default branch is `codex/meetily-ultra`. PR38's original `codex/combined-audio-speakers-labs` branch remains unchanged. Ultra has bundle ID `com.ampersandru.meetily-ultra`, binary `meetily-ultra`, version 0.4.3, and separate macOS/fallback data directory `Meetily Ultra`. Portable Windows data stays beside Ultra's executable. Copyrights and model download origins are retained.

The editable vector logo is `frontend/public/ultra-mark.svg`; regenerate desktop icons with `cd frontend && pnpm exec tauri icon public/ultra-mark.svg --output src-tauri/icons`. Sidebar, About, app/window, tray, toast and installer branding use Ultra assets. The old upstream updater is not registered or queried. About and the tray direct users to Ultra's release downloads.

Use the manually dispatched **Release Meetily Ultra** workflow. It runs isolated frontend tests, production build and TypeScript checks, plus native Windows tests and macOS capture-worker/source-continuity tests. Each platform builds from the selected commit; publication requires every build and validation job to pass. The workflow checks checksums and publishes one initially drafted release only after all three installers exist. It refuses to overwrite an existing release version.

Windows: Visual Studio C++ Build Tools, Ninja, pinned LLVM 18 bootstrap, Rust 1.97.1+, Node 24 and pnpm 11.9.0. Run `./frontend/scripts/build-ultra-windows.ps1`. It builds the CPU helper and app, stages the hash-verified ONNX/DirectML runtime, checks Microsoft's Visual C++ redistributable signature, then bundles NSIS. Verification tests the archive and compares packaged application, sidecars and runtimes to the build outputs, followed by sidecar smoke tests.

macOS: run `bash frontend/scripts/build-ultra-macos.sh aarch64-apple-darwin` on Apple Silicon, or pass `x86_64-apple-darwin` on Intel. Install OpenSSL 3 headers, Xcode command-line tools and the same Rust/Node/pnpm versions. Native dependencies outside system frameworks are copied into the bundle and their install names rewritten before ad-hoc signing. This avoids relying on the builder's Homebrew libraries at runtime. The script checks signatures, architecture, permissions, bundled resources, sidecar behavior and DMG integrity. Builds require macOS 14.2 or later; Intel CI uses macOS 15 and Apple Silicon CI uses macOS 26, with Mach-O minimum OS checks enforcing the declared 14.2 floor.

Installers are not Windows Authenticode signed or Apple Developer ID notarized. No upstream signing secrets are copied. Automatic update artifacts/feeds are intentionally disabled for this initial release. Verification is build/package qualification, not a physical microphone/system-audio test, voice-match accuracy benchmark, or proof of capture quality on every computer. Model/audio-dependent ignored tests must be reported separately.

Cold-run follow-ups: LLVM is fetched from its public release URL with bounded retries/timeouts and the existing SHA-256 pin. After Mac native tests complete, only intermediate outputs inside the selected target/release directories are removed before APFS clone staging and DMG creation; source, app bundles and executables are preserved. This addresses hosted Intel runner disk exhaustion.

The separate NVIDIA build uses `build-ultra-windows.ps1 -Cuda`, CUDA 13.x, and SASS targets 75/80/86/89/120. Both Whisper and llama-helper compile with CUDA. Verification additionally compares all three shipped CUDA runtime DLLs before producing the distinct `windows-x64-cuda-setup.exe` asset. CPU and CUDA installers share Ultra identity/data; neither uses the upstream updater. The hosted workflow publishes the three baseline installers; the separately verified CUDA installer and its checksum are attached to the same release after its native build completes.

Windows packaging uses the current Microsoft v18 redistributable and checks both its Authenticode publisher and its version against `VCToolsVersion`. The extracted installer payload is checked again for that runtime floor. This includes CUDA builds made with Visual Studio 2026; using an older v17 redistributable is insufficient for those compiler versions.

The optional `reuse_intel_run` dispatch input reuses an already verified Intel artifact from the same owner-dispatched Ultra workflow. It validates the source workflow/branch/actor and requires identical application, native, icon, resource, lockfile and license inputs before downloading. Checksums, signatures, architectures, minimum OS, resources and sidecar smoke tests are repeated on the extracted app. This preserves prior native-test qualification when only release scripts/docs changed. Without the input, Intel is built and tested normally.

The Windows bootstrap now extracts only libclang/clang and resource headers from the official LLVM Windows installer, pinned to the Microsoft winget manifest checksum. It neither installs LLVM system-wide nor unpacks the full portable developer archive. The separate **Build verified Ultra Windows installer** workflow can qualify Windows packaging independently of Mac runner availability.

Mac CI caches Cargo downloads and the pinned ONNX prebuilt library cache, but not compiled target outputs. Its separate cache namespace prevents reusing absolute linker paths from another Xcode image (for example clang 17 runtime paths on the macOS 26 runner). Intel artifact reuse remains guarded by identical application inputs and repeated package checks.

Windows setup always invokes the bundled signed Microsoft redistributable rather than trusting the registry Installed flag; Microsoft handles upgrade/repair and a newer-installed result is accepted. Mac artifact source checks exclude the Windows-only NSIS directory, which is not part of a Mac payload. Both Windows installers are repackaged and verified after hook changes.

Headless GitHub Windows runs explicitly filter `audio::playback_monitor::tests::test_get_output_device`, which requires a physical default output endpoint. All other default tests run (422 passed, 13 opt-in ignored, one hardware test filtered when this suite is unchanged). Full workstation CPU and CUDA qualification each ran that hardware test and passed all 423 default tests with 13 opt-in tests ignored. No production audio behavior is changed by this CI-only selection.

Experimental Cohere ASR builds also compile and bundle the pinned isolated helper through `frontend/scripts/build-cohere-helper.py`. Read [COHERE_TRANSCRIPTION.md](COHERE_TRANSCRIPTION.md) for model downloads, CPU/CUDA/Metal packaging and qualification limits.

For releases with a separately built CUDA asset, dispatch publish_release=false.
The workflow verifies Windows CPU and both macOS payloads and creates a draft.
Attach the source-matched, verified multi-architecture CUDA installer and rebuild
SHA256SUMS.txt to cover all four assets before explicitly publishing the draft.
CUDA release helpers must contain SM75/80/86/89/120; an SM120-only local test
installer must not be published as the general NVIDIA release.

## Hosted Windows CUDA builds

The **Build verified Ultra Windows CUDA installer** workflow runs on GitHub
windows-2022, not the developer PC. It installs only compiler/runtime/header
components from the pinned NVIDIA CUDA 13.0.2 redistributable manifest. Archive
SHA256 values are locked in frontend/scripts/cuda-windows-13.0.2.json. No display
driver is installed. The pinned NVML development component supplies `nvml.h`,
which ggml requires even on a runner without a GPU. Both SDK validation and the
compile smoke check require this header before model-helper compilation.

Only Cargo source downloads are cached. A fresh short native target and separate
Cohere CMake directory prevent CPU/SM120 artifacts from being reused as general
CUDA outputs. The builder honors CARGO_TARGET_DIR and stages Cargo's reported
helper executable. A compile/link smoke catches missing split CUDA-13 components
before the long build. The release verifier uses cuobjdump to require
SM75/80/86/89/120 in the application/Whisper binary, Cohere helper and AI/embedding
helper, in addition to archive/runtime/hash checks.

Hosted runners have no NVIDIA GPU/driver. -HostedNoGpu is explicitly gated to
GitHub Windows CUDA builds: it compiles CUDA tests, runs the CPU regression suite
(excluding the physical output-device test), and performs static CUDA payload
checks. CUDA-linked sidecar execution and physical/model-dependent GPU inference
do not run there. Local -Cuda retains executable smoke tests. Embedded architecture
coverage is not inference-accuracy or per-device qualification.

Dispatch with optional release_tag=v0.4.0 to attach the verified generic CUDA
installer to that existing release. Application inputs must match the tag;
packaging scripts/tests may differ. The attachment job validates baseline asset
digests, adds the CUDA digest to SHA256SUMS.txt, and updates the pending-CUDA release
note. An SM120-only artifact cannot pass the publication gate. With an empty
release_tag, the workflow produces an Actions artifact only.

Targeted offline tests cover split SDK component coverage, verified extraction/hash
rejection, SM120-only rejection, all-target parsing and publication checksum/
architecture guards. No model/audio fixture is used by those tests.

Release 0.4.1 is built from merged PR #4. Baseline publication is enabled after
verification; the separately dispatched general CUDA workflow attaches its verified
installer and updates checksums/notes. Local SM120-only installers are excluded.

## Windows native test harness manifests

`windows-native-tests.ps1` compiles library tests with Cargo --no-run and reads the
exact executable path from Cargo JSON and stages a private copy. It embeds/verifies the Common Controls v6
manifest with the Windows SDK mt.exe before running that test executable. Existing
manifest entries are merged. Cargo cached executables and application/installer
binaries are never modified. Only the verified owned test-staging directory is
removed afterward.
Hosted GPU-less builds prepare the CUDA harness without executing it, then run the
CPU harness with the same manifest check and existing hardware-test exclusion.

Tauri supplies the application manifest to the main executable, not the library
unit-test executable. The older locally successful CUDA harness did not import
TaskDialogIndirect; the PR5 queue-control harness does, exposing this latent gap.
Both lacked a manifest. Windows then loaded default Common Controls v5 and failed
before the Rust test runner started (0xC0000139). Retrying or changing GPU use cannot
correct that missing activation metadata. Do not copy a system DLL into the bundle
or skip native regressions to work around it.


### Hosted v0.4.2 follow-up qualification
The owned Windows native-test staging directory also contains the target's bundled
FFmpeg as ffmpeg.exe. Relocating only app_lib.exe had hidden the decoder from
current_exe()-relative lookup on clean hosted runners; developer PATH installations
masked that gap locally. The test launcher executes the staged decoder's version
check before running all import/media/checkpoint regressions. Tests are retained.
The YouTube process-group cancellation code declares libc under cfg(unix), matching
its macOS/Linux call sites; Windows continues to use taskkill. macOS compilation
is qualified by the hosted rebuild rather than a Windows-only native check.

Local qualification: all 517 native tests passed with the staged FFmpeg copy (16 opt-in tests ignored), including the four previously failing media tests. Both macOS targets require the new hosted compile run for platform qualification.


### Build-only Windows CPU and macOS candidates

Dispatch `.github/workflows/ultra-release.yml` on the intended source branch with
`build_only=true`. The matrix produces the verified Windows x64 CPU installer and
macOS Apple Silicon/Intel DMGs as Actions artifacts. The publication job is skipped,
so no draft/tag/release or updater metadata is created or changed. Leave
`reuse_intel_run` empty for a fresh Intel build. `publish_release` is ignored while
build-only is true; its existing release/draft behavior is unchanged otherwise.
Artifact builds are not an installed app or published release. Confirm the Actions
run head SHA matches the requested merged source before distributing its binaries.


### v0.4.3 PR6-only release

This release is based on merged PR6 plus the build-only workflow control and version
metadata; PR7 remains draft and is not merged. The previously completed v0.4.2
artifact build proves PR6 platform compilation, but new v0.4.3 packages must be
rebuilt so embedded versions and release tags match. Dispatch the baseline workflow
with build_only=false and publish_release=false; retain the draft until the full
local CUDA build, native tests and all three engine architecture checks succeed.
Verify baseline asset digests and a combined four-installer checksum manifest before
publishing the draft. Publication is distinct from installing locally or qualifying
physical audio/model accuracy. Local CUDA is SM75/80/86/89/120, never the isolated
SM120 Test installer.
