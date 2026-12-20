# Server/client parity acceptance

These states record user acceptance separately from implementation tests, installed
builds and published releases. PR7 remains a draft; no release/version bump is made.

## Confirmed by the user before the latest regression report

- [x] P1 recording and completion (title/brief/tags/summary/index pipeline).
- [x] P1 live data durability, including transferred marks and attachments.
- [x] P1 contacts and voice learning basic persistence and matching.
- [x] P1 Hide Guest and everyday command audit.
- [x] P2 busy-server behavior, larger documents and model configuration.
- [x] P2 built-in CPU voice runtime.

The latest report also confirms notes/crash recovery, private default layouts,
additive voice enrollment/account isolation and correct long-transcript translation.
New fixes below still need acceptance after rebuilding both components.

## P1: immediate regression acceptance

- [x] Reopen the previously crashing 8:07 PM meeting in browser and Windows; notes
      survive editing/restart and malformed recovery cannot overwrite originals.
- [x] Save default group layout from Windows; test new-groups-only, all-existing,
      another client and another account, including a concurrent default save.
- [x] Learn additional contact turns without reducing an existing richer enrollment;
      retry the same meeting without duplicate counts. Explicit replacement remains
      separate. Test subsequent matching and two-client/account profile isolation.
- [ ] Regenerate action items: headings such as Process Review remain unassigned;
      explicitly named meeting people resolve correctly; manual/checked items stay.
- [ ] Browser permissions/shared audio, pause/resume and crash/reload recovery on
      actual browsers; macOS/Linux capture/playback/cleanup/remembered login.

- [ ] Retest group people/presence, default summary action extraction/owner links and
      action-only generation without changing the summary. Reopen after generation;
      edited/manual/completed tasks must remain and old summaries must not overwrite.
- [ ] Upload meeting/group attachments from browser and Windows: auto-index activity,
      retry/dedup/restart, disabled policy/AI selection and original CSV download name.

## P2: deeper processing parity

- [ ] Reindex existing meetings for new timestamped passage vectors; qualify semantic
      search/Ask AI on realistic mixed libraries and unrelated distractors. Verify
      person/group/attachment scope, model/dimension changes and partial coverage.
      Implementation: shared desktop calibration/OCR/anchors, 128 meeting passages,
      32-input batches and visible index coverage. EmbeddingGemma now shares desktop
      query/document formatting; older raw indexes must be rebuilt. Numeric/UUID-only
      attachment noise is excluded from semantic hits; filename-only evidence is labeled.
      Larger corpus coverage remains open.
- [x] Long-transcript translation works correctly (user confirmation).
- [ ] Broader multilingual, omitted/truncated-output and cancellation acceptance;
      verify complete original-ID mapping under provider failure/concurrent edits.
      Implementation: 16-row/6,000-character batches, long-turn fragments, bounded
      adaptive retries, atomic revision checks and a ten-minute job budget.
- [ ] Qualify real overlapping edit/split/merge/undo/redo and mark/translation
      preservation with concurrent clients. Server encoder-only word alignment open.
- [ ] GPU WeSpeaker and server Nemotron clustering remain unimplemented; qualify
      current CPU/endpoint execution on Docker/Unraid and real speaker accuracy.
- [ ] Deployed PDF/Office/scanned-PDF/image/video OCR qualification and incomplete
      frame/page recall. Video-audio retrieval and multimodal embeddings remain open.
- [ ] Finish settings/template/Labs matrix and managed-model lifecycle qualification.
- [ ] External MCP interoperability, expiry/revocation and proxy/LAN qualification;
      broader authenticated tool coverage needs an explicit design.

## P3: hosting and scale

- [ ] Unraid bridge/LAN deployment, interruption during upload/capture/inference,
      consistent backup/restore, upgrades/migrations and disk-full recovery.
- [ ] Concurrent multi-user/resource acceptance and fair scheduling. Implemented:
      private storage usage/quota visibility including pending and trashed assets.
      Configurable per-user quotas, retention/purge and host free-space alerts open.
- [ ] Explicit server-to-local copies/cache eviction/logout/account removal and
      credential expiry with pending transfers; retain original destination ownership.
- [ ] Realistic large-library pagination/contact aggregates/group attachments and
      refresh performance; replace bounded scans/polling when measurements justify it.
      Implemented this slice: group-scoped overview requests, SQL aggregate index stats
      instead of library scans, transactional/deduplicated auto-index admission and
      bounded startup recovery (up to 500 eligible attachments).

No GPU voice engine, cross-platform hardware qualification or backup system is
claimed complete by the current changes.


Latest implemented follow-up (await user acceptance): durable browser/connected
Windows batch actions, full server meeting + eligible attachment reindex, canonical
named commitment evidence for action owners, and explicit YouTube JS runtime with
Windows payload checks. Retest real batch STT/name matching/summary/index sequences,
restart during a stage, failed stage continuation, two accounts and full-reindex
attachment coverage. Retest the original YouTube URL and owner-heavy meetings;
synthetic tests do not close those P1/P2 qualification gates.


Indexing/activity follow-up awaits user acceptance: account-synced indexing
settings, connected YouTube transfer/post-processing, unified local/server activity,
clear finished popup history, embedded batch details and Meeting Status naming.
Retest enabling video/OCR in browser, opening Windows settings, importing YouTube,
verified transfer/optional local cleanup and subsequent video OCR retrieval.
Full visual image/PDF-page embeddings, perceptual duplicate frames, managed server
OCR/model downloads remain open. New queued file imports now pin server ownership
and defer indexing to the server; legacy unscoped entries require explicit upload.


Retest the single Activity panel during file import and server batches: only one
row per job, Close/Minimize/Expand never stop work, and Clear finished leaves active
work. Test POST batch clearing with the rebuilt server. Import a new video with
remote embedding selected: it must transfer and index on the server without
requesting a local GGUF. Also test changing accounts during a queued import and
retrying after upload failure; original destination ownership must remain fixed.


Video-index repair: server setting inheritance, separate video size limits,
startup/settings recovery and duration-aware sampling are implemented. Retest the
reported existing video after server deployment, confirm a video job appears and
video OCR passages/coverage are shown separately from transcript indexing. Verify
larger videos, explicit AI opt-out, no-text frames and deployment FFprobe/OCR tools.
This does not implement visual image embeddings or establish deployed OCR accuracy.


Visual image/video embeddings are now implemented for qualified OpenAI-compatible
endpoints, separately from optional OCR. Approved real cat/dog/AVIF fixtures and a
short generated video passed worker + hybrid retrieval + preview tests. Rebuild
the server/client and verify the existing 24-minute meeting upgrades from OCR-only
receipts to visual vectors. PDF page-image embeddings, exact decoded PTS,
perceptual duplicate filtering and managed server vision model lifecycle remain open.

- Visual deployment acceptance: audit found the running server still emits the OCR-only protocol. Deploy current PR7 server, confirm visual receipt fields/capability, then reindex the affected images/video and verify nonzero visual vectors and dog/cat hybrid results. UI completion timestamps are no longer accepted as proof of visual coverage.
