Meetily Ultra 0.4.0 combines PR #2 and PR #3.

- Experimental local Cohere Transcribe 2 Nano/full for live chunks, post-call transcription and imports, with selectable quantization and CUDA/Metal-capable helpers.
- Default-off Cohere Labs: short/long context, two-window batches, post-call word timing, reversible word/speaker display, and exact-text Whisper alignment.
- Local or remote EmbeddingGemma 2 semantic/hybrid search, automatic indexing after transcription and summary, missing-only recovery and per-meeting index status.
- Workspace Ask AI with group filters (all groups and Ungrouped selected by default), New conversation, inline numbered citations that jump to transcript locations, meeting-title hover text and collapsed sources.
- Batch transcription, speaker identification, summary/action-item regeneration and selected-meeting reindexing, with an expandable progress popup.
- Category titles retain the AI-generated title; saved live Cohere selections restore correctly after restart. Timed transcript rendering preserves spaces and punctuation.
- Optional authenticated read-only local MCP server for meeting retrieval.

Downloads: Windows x64 CPU setup, Windows NVIDIA CUDA setup, macOS Apple Silicon DMG and Intel DMG. macOS 14.2+ is required. The Windows local AI helper requires AVX2. CUDA targets SM75/80/86/89/120 (RTX 20/30/40/50 and Ampere SM80), with a CUDA 13-compatible NVIDIA driver. SHA256SUMS.txt covers the installers.

Windows installers are unsigned; macOS apps are ad-hoc signed, not Developer ID notarized. Approve the app in macOS Privacy & Security if required. This release uses manual Ultra downloads.

Local models process meeting content on-device. Optional remote AI/embedding providers receive the content needed for their work. AI answers, name suggestions and voice matches require review. Speaker projections are reversible display changes; original transcript text and source provenance are retained.

MIT project license. Thanks to the ActuallyFree and original Meetily contributors; third-party models and runtimes retain their own notices.
