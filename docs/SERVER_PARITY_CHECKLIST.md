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
      Equal-date pagination beyond 8 MiB is covered. Real larger-corpus ranking acceptance remains open.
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
      frame/page recall. Visual image/video embeddings are implemented; PDF page-image embeddings and video-audio retrieval remain open.
- [ ] Finish settings/template/Labs matrix and managed-model lifecycle qualification.
- [ ] External MCP interoperability, expiry/revocation and proxy/LAN qualification;
      broader authenticated tool coverage needs an explicit design.

## P3: hosting and scale

- [ ] Unraid bridge/LAN deployment, interruption during upload/capture/inference,
      consistent backup/restore, upgrades/migrations and disk-full recovery.
- [ ] Concurrent multi-user/resource acceptance. Server inference rotates owners with per-owner FIFO. Other queues still need fairness testing. Implemented:
      private storage usage/quota visibility including pending and trashed assets.
      Configurable per-user quotas are implemented (await installed acceptance); retention/purge and host free-space alerts remain open.
- [ ] Explicit server-to-local copies/cache eviction/logout/account removal and
      credential expiry with pending transfers; retain original destination ownership.
- [ ] Realistic large-library pagination/contact aggregates/group attachments and
      refresh performance; replace bounded scans/polling when measurements justify it.
      Implemented this slice: group-scoped overview requests, SQL aggregate index stats
      instead of library scans, transactional/deduplicated auto-index admission and
      bounded startup recovery (up to 500 eligible attachments).

## Latest implemented slices and acceptance priorities

- User reports the updated visual indexing/search behavior works much better.
  Keep realistic retrieval acceptance open: reindex older receipts, verify images,
  video frame times, unrelated distractors, scopes and model changes. Shared ranking
  is verified identical to published v0.4.2, not a separately tuned server copy.
- P1/P2 account preferences now live on the server: themes, your name, transcript
  layout, playback display Labs, Hide Guest and summary-language default. Test two
  clients/accounts, focus refresh, failed save/retry, restart, and Local restoration.
  Capture devices/helper mode/local models remain device-owned. Summaries and batch
  work snapshot the saved default language; per-meeting language takes precedence.
- P3 configurable account quotas are implemented. Test administrator updates/reset,
  pending + group + trashed bytes, concurrent admission, a lower-than-current limit,
  zero allowance and resuming existing uploads. No automatic deletion occurs.
- Re-test one unified Activity panel, server-owned file/YouTube import processing,
  durable batches/full reindex, safe clearing, destination-pinned transfers and
  optional local cleanup. Existing implementation tests do not replace installed
  client/server interruption acceptance.
- Visual picture/video vectors and authenticated previews are implemented for
  qualified OpenAI-compatible endpoints separately from OCR. PDF page-image vectors,
  exact decoded frame PTS, perceptual duplicates and managed vision runtimes remain.

Next implementation order: remaining P1 ownership/action/transfer acceptance;
P2 PDF/visual depth and settings/model lifecycle gaps; then P3 fair scheduling,
retention/purge, host free-space monitoring and backup/restore. GPU voice/Nemotron,
macOS/Linux hardware qualification, offline local copies/cache management and large
library performance remain open. Keep PR7 draft until those gates are qualified.

## ActuallyFree v0.2.26 follow-up

See [the upstream review](ACTUALLYFREE_UPSTREAM_REVIEW.md) for applied commits and
prioritized deferred items. Retest participant counts with overlap-only speakers
beyond page 1, transcript links across summary refresh, Deep Night on two connected
clients plus Local restoration, and imports into a custom device recordings folder.
Native capture/recovery, paged review, templates, exports and i18n are not marked
complete by this review. AVX2-only hardware still needs its own installed check.

## Latest migration, search and compression acceptance

Implementation/ownership and fixture coverage: [feature note](MEETING_MIGRATION_AND_COMPRESSION.md).

- [ ] P1 migrate an upgraded local library: default retain, opt-in verified cleanup,
      overwrite/skip/decide-later, queue continuation/restart and account isolation.
- [ ] P1 confirm browser username title, image/video attachment previews and thumbnails.
- [ ] P2 keyword-only results contain the displayed query evidence; include ungrouped
      meetings. Retest existing calibrated hybrid/semantic ranking on real media.
- [ ] P2 opt-in automatic and bulk Opus on desktop/server: mono/stereo/bitrates,
      already-Opus skips, smaller-output policy and subsequent playback/voice/STT.
- [ ] P3 long migration/disk-full interruption and Opus swap recovery on Unraid,
      macOS/Linux and real heterogeneous media; abandoned upload generation cleanup.

## Latest maintenance/settings acceptance

Source contracts and fixture limits: [SERVER_MAINTENANCE_AND_SETTINGS.md](SERVER_MAINTENANCE_AND_SETTINGS.md).

- [ ] P1 meeting status Run/Redo/cancel/history and logical size breakdown on browser
      and Windows; compress one meeting and compression-only batches.
- [ ] P1 Admin user creation/edit/reset, quota and required automatic compression;
      verify member/account isolation and session revocation on two actual clients.
- [ ] P2 streamed/very short real recordings after decoded-duration fallback;
      active-first Activity, MB savings and queued jobs without progress bars.
- [ ] P2 opt-in groups/attachments/profiles migration, disabled AI selection,
      existing server profile retention and excluded-file local cleanup warnings.
- [ ] P2 shared Remote AI endpoint add/edit/delete/discovery and task selectors,
      Local/Server transcription choices and local-only hosting visibility.
- [ ] P3 native group-layout migration and paged large catalog migration;
      per-account private/standalone Local endpoint catalogs remain separate work.


## Current migration/settings follow-up

- [x] Normalize imported action owner IDs/names and native boolean fields in group lists.
- [x] Retain 50 rail meetings by default with configurable display limits.
- [x] Mount conflict prompts globally; persist merge/skip questions while other work continues.
- [x] Revision-checked merge, preserved source history/Trash and verified attachment carry-forward.
- [x] Separate optional index admission errors from successful transfer receipts.
- [x] Independent live/post server STT selection, grouped display controls and synced line limits.
- [x] Flatten optional downloads; managed Local Models deletion, storage breakdown and scroll reset.
- [x] Live restored-library extras retry completed; attachment receipts verified and opted-in profiles repaired.
- [ ] P1: Execute saved server-library summary and embedding jobs on a connected computer using a durable client worker, revision-checked result commits and embedding compatibility checks. Implemented for manual summaries, meeting passage indexes and local query vectors. Synthetic tests cover restarts at job boundaries, device/account isolation, duplicate results, incompatible dimensions and concurrent edits. Installed real-model and crash acceptance remain open.

Qualification and remaining migration limits: [SERVER_MAINTENANCE_AND_SETTINGS.md](SERVER_MAINTENANCE_AND_SETTINGS.md).
