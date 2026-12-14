<div align="center">
  <img src="docs/ultra-banner.svg" alt="Meetily Ultra — Your meetings. Your models. Your data." width="760" />
  <p><strong>A free, local-first meeting assistant built from ActuallyFree PR38.</strong></p>
  <p><a href="https://github.com/ampersandru/Meetily-Ultra/releases">Download for Windows and macOS</a> · <a href="#whats-new-over-the-actuallyfree-base">Features</a> · <a href="#build-from-source">Build</a> · <a href="LICENSE.md">MIT license</a></p>
</div>

Meetily Ultra records microphone and computer audio, transcribes meetings, labels speakers, and generates AI summaries. It continues the work in [ActuallyFree PR38](https://github.com/TylerBuza/Meetily-ActuallyFree/pull/38), with its own branding, application identity and releases. No subscription or feature paywall.

## A searchable notebook for your meetings

**Multimodal indexing:** search across transcripts, notes, summaries, documents, images and video frames using keyword, semantic or hybrid search. Find a slide about quarterly revenue, a screenshot showing a network diagram, a PDF page containing a chart, or the moment a presenter demonstrated a doorbell. Results show the matching page/image or jump to the video timestamp. Optional OCR adds recognized text from screenshots and video frames; PDF page images can be embedded alongside extracted text.

**Meeting and group attachments:** add or drag in PDFs, Word documents, PowerPoint slides, spreadsheets, text files, images and videos. Attachments live with their meeting or in an automatically created group folder, and can be indexed, previewed and managed together. Meeting drops open the Attachments panel. Supported document text and visual embeddings are available to scoped search, Ask AI and MCP.

**Groups as RAG notebooks:** collect related meetings and reference files into a project workspace. Ask questions using retrieved evidence from that group's indexed material, choose which group attachments inform answers, and follow citations to their sources. Each group includes search, attachments, open action items and a configurable dashboard: reorder, resize, collapse or hide sections, then save a default layout for new or existing groups.

**Bookmarks and highlights:** save transcript moments during or after a call, highlight selected text in multiple colors, add notes and jump back to the source segment. Search and filter them within a meeting or across all meetings in a group; global search includes both types too.

## What's new over the ActuallyFree base

These additions include the original PR38 work and Ultra’s local Cohere transcription, meeting search, workspace AI, transcript editing and batch import features. The comparison uses ActuallyFree base `9d19667`; later upstream releases may overlap.

| Area | What Ultra adds |
| --- | --- |
| [Cohere Transcribe 2](https://huggingface.co/CohereLabs/cohere-transcribe-2.0) | Experimental local Nano/full models for live chunks, post-call transcription and imports, with selectable quantizations and truthful backend status. Benchmarks and real-world testing shows the Nano version is more accurate than Parakeet and the Base version is better than Whisper. Optional short/long context, two-window batches, independent word timing, reversible word/speaker display, and exact-text Whisper alignment. All experiments start off. |
| Semantic Meeting search | Keyword, semantic and hybrid search with local or remote EmbeddingGemma 2. Filter meetings, action items, transcripts, summaries, notes, people, groups and images. Inspect meeting index statistics, reindex missing meetings or index automatically after processing. |
| Image search | Optionally index screenshots with a local model/projector or a remote server verified for image embeddings. Results include vector-ranked thumbnails; Settings provides model/projector download, uninstall and runtime status.  <img width="694" height="408" alt="image" src="https://github.com/user-attachments/assets/6e9a3669-9165-4bdc-8516-872011f89572" /> |
| Meetings library | Remember search, group/contact filters, date ranges, sort and display limit. Quick ranges span Past Day to Any Time; calendars select both endpoints in either order. Six sort orders and Show 25/50/100/All sit beside the results count. Defaults: Past Month, Newest First, Show 25; Clear filters resets them. |
| Video frame indexing (preview) | Optional EmbeddingGemma 2 frame vectors, adjustable sampling, near-duplicate skipping and CPU/GPU FFmpeg decoding. Video results seek to the matching frame time; video audio stays in transcript indexing. |
| OCR (preview) | Optional downloadable local OCR models make text in screenshots and sampled frames searchable and available to Ask AI/MCP. |
| Updates (preview) | About offers GitHub release notes/history, Release/Beta channels, startup checks and SHA-256-verified downloads, with installation gated on idle recording/processing. |
| Workspace Ask AI | Group-scoped meeting chat, new conversations, inline numbered sources with meeting-title hover and transcript-location links, and collapsed source lists. All groups and Ungrouped start selected. |
| Transcript editor | Edit segments, optionally realign edited words, and use the right-side Search tab for find/replace, undo/redo and original restore. |
| Bookmarks and highlights | Bookmark segments and highlight selected text in multiple colors during calls or playback. A dedicated right-panel tab lists saved passages, with Bookmark/Highlight filters and one-click removal. <img width="379" height="587" alt="image" src="https://github.com/user-attachments/assets/853b2d11-9561-4f04-aac6-3efbb065055d" /> |
| Batch file import | Select or drop multiple files/folders into one queue, using the post-call model by default. Choose model, speaker detection, AI summary/title/action items, indexing and file dates; append files while imports run. Watched folders share processing options. |
| Batch actions | Transcribe, re-identify speakers, regenerate summaries/action items, and reindex selected meetings, with a persistent expandable progress queue. Manual/edited/completed action items are retained. |
| Local integrations | Optional authenticated, read-only local MCP server for meeting search and retrieval. |
| Live captions | Near-live Parakeet previews, independent microphone/computer captions, and more resilient recording and transcript updates.  <img width="690" height="308" alt="20261002-0917-49 9426552" src="https://github.com/user-attachments/assets/500ebd87-a245-494b-8a3a-c787e8f18716" /> |
| Playback | Word timestamps, click-to-seek, active-word highlighting, and waveform scrubbing.  <img width="538" height="318" alt="20261002-1001-20 8456191" src="https://github.com/user-attachments/assets/dd3401c8-6995-40f3-918e-4885087a5a68" /> |
| Speaker editing | Rename speakers across overlapping labels; correct one line, all lines, or speech from a chosen point onward. |
| Voice profiles | A dedicated settings category; opt-in beta recognition, adjustable match threshold, “Maybe [name]?” review, automatic clear-sample updates, Learn more turns and Learn all. Profile capacity defaults to 50; set 0 for unlimited. |
| AI name suggestions | Optional Summaries setting displays guesses such as “Tony (Speaker 7)” with **AI · unsaved**. Original transcript labels remain unchanged until you review and save a name. |
| Screenshots and images | Capture from Notes or the recording bar, or paste images. Pictures appear at their capture time, including inside a long speaker turn.  <img width="1012" height="668" alt="image" src="https://github.com/user-attachments/assets/cd1dbaa2-e1db-4226-bddc-12a0593b78bf" /> |
| Translation | Post-call transcript translation, including English, with bilingual, translated-only and original-only views. |
| More sources | YouTube transcription with synchronized video, audio/video imports, and experimental watched folders.  <img width="521" height="861" alt="image" src="https://github.com/user-attachments/assets/10a406f1-5562-4770-b05c-72bc40e12f45" /> |
| Transcript controls | Clean Transcript and waveform scrubbing default on; optional display-line duration; left-aligned names and independent speaker dots. |
| Meeting tools | Rich previews, notes and action items; collapsible import/batch progress above Settings and an expanded right-side activity panel with progress, pause/resume/cancel and Clear completed controls. Audio-only MP4 imports hide the video player. Keep recordings or delete their folders when removing meetings. |

Some features remain under **Labs**. Voice matching and AI name suggestions are uncertain; review them before saving an identity. Speaker detection does not separate overlapping voices into independent audio tracks.

## Download and install

Get installers from [Meetily Ultra releases](https://github.com/ampersandru/Meetily-Ultra/releases). The v0.4.2 installers appear after successful build verification; the full-architecture CUDA installer is attached separately.

| Platform | File | Requirements |
| --- | --- | --- |
| Windows | `Meetily-Ultra_0.4.2_windows-x64-setup.exe` | Windows 10/11 x64; CPU transcription, bundled local AI/audio runtimes and Visual C++ installer. AVX2 is required for the built-in local AI helper. |
| Windows, NVIDIA CUDA | `Meetily-Ultra_0.4.2_windows-x64-cuda-setup.exe` | NVIDIA RTX 20/30/40/50 series or Ampere SM80 GPU, with a current CUDA 13-compatible driver. |
| macOS, Apple Silicon | `Meetily-Ultra_0.4.2_macos-arm64.dmg` | macOS 14.2 or newer; Apple Silicon. |
| macOS, Intel | `Meetily-Ultra_0.4.2_macos-x64.dmg` | macOS 14.2 or newer; Intel processor. |

Windows builds are unsigned. macOS builds are ad-hoc signed, not Apple Developer ID notarized; macOS may require you to approve the app under **System Settings → Privacy & Security → Open Anyway** after attempting to open it. Mount the DMG and drag **Meetily Ultra** into Applications. Grant microphone and system-audio recording permissions when prompted. Each release includes SHA-256 checksums.

Ultra installs separately from ActuallyFree. macOS stores Ultra data in `~/Library/Application Support/Meetily Ultra`; Windows uses its own install folder's `data` directory, falling back to the OS data directory under `Meetily Ultra`. Existing ActuallyFree recordings are not moved or deleted. You can import saved recordings into Ultra. The first release uses manual downloads from the Ultra release page; automatic upstream updates are disabled.

## Privacy and models

Local transcription and local summaries run on your machine after downloading their models. You can optionally configure cloud providers; doing so sends the relevant meeting content to that provider. Model downloads, update downloads and optional YouTube imports use the network. Choose local models if you need meeting content to remain on-device. Review [the privacy policy](PRIVACY_POLICY.md) and obtain appropriate participant consent before recording.

Windows has separate CPU and NVIDIA CUDA installers. CUDA builds accelerate Whisper, Cohere, and the local AI/embedding helper; use the CPU installer on machines without a supported NVIDIA GPU. Choose one Windows installer; changing backends keeps Ultra data. Vulkan is available for source builds but is not a separate installer in this release. The macOS builds use the platform's supported Metal/CoreML paths; model and hardware support vary.

## Build from source

```sh
git clone --branch codex/meetily-ultra https://github.com/ampersandru/Meetily-Ultra.git
cd Meetily-Ultra/frontend
pnpm install --frozen-lockfile
```

Use Node.js 24, pnpm 11.9.0, Rust 1.97.1 or newer, and your platform's native compiler. Windows needs Visual Studio C++ Build Tools, CMake/Ninja and LLVM; macOS needs Xcode command-line tools and OpenSSL 3 headers. Build instructions and verification are in [docs/ULTRA_RELEASE.md](docs/ULTRA_RELEASE.md). The **Release Meetily Ultra** workflow builds, verifies and publishes Windows CPU and both macOS installers together; the verified multi-architecture CUDA installer is attached to the same release.

The [Windows CUDA workflow](https://github.com/ampersandru/Meetily-Ultra/actions/workflows/ultra-cuda-windows.yml)
builds on GitHub for SM75/80/86/89/120, checks all three engine binaries, and can
attach the verified installer to an existing matching release. It does not require
your PC to compile the release. See [hosted CUDA build details](docs/ULTRA_RELEASE.md#hosted-windows-cuda-builds)
for verification limits.

The recording/transcription architecture and feature qualification notes are mapped in [docs/DEVELOPMENT_MAP.md](docs/DEVELOPMENT_MAP.md).

## Credits and license

Ultra is maintained by [ampersandru](https://github.com/ampersandru). It is based on [Meetily — ActuallyFree by Tyler Buza](https://github.com/TylerBuza/Meetily-ActuallyFree) and [the original Meetily project by Zackriya Solutions](https://github.com/Zackriya-Solutions/meetily). Original copyright and license notices are retained. Ultra is an independent community fork, not an official upstream product.

See [LICENSE.md](LICENSE.md) and the bundled third-party model/runtime notices. Model downloads remain hosted by their existing providers and retain their own licenses.

