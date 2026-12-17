# ActuallyFree updates reviewed for PR7

Review cutoff: ActuallyFree **v0.2.26**, commit `c887549a`, published 2026-12-21.
Sources: https://github.com/TylerBuza/Meetily-ActuallyFree/releases and
https://github.com/TylerBuza/Meetily-ActuallyFree/commits/v0.2.26/ .
The original PR38 work is retained. PR7 already shares upstream history through
`9d196677` (the post-call ownership integration after v0.2.20). This review compares
that actual shared base to releases v0.2.21–v0.2.26, rather than reapplying PR38.
No upstream updater, product identity, version or release workflow is substituted.

## Applied to PR7

| Change | Source and adaptation | Verification/limits |
| --- | --- | --- |
| Windows AVX2 portability | Ultra issue #8 commits `0c64ef5d` / `27431684`: CMake hook, Rust baseline, generated-flag/cache gates, CI cache namespace and bounded native-test cleanup | Eight policy tests; same CPU/CUDA GPU targets. Retains server-web build and sidecars, draft version and existing release notes. AVX2-only hardware acceptance is separate. |
| Stable transcript search ties | ActuallyFree `5e51a344`: rowid tie-breaks before candidate limits and person excerpt selection | Native `search_ties_` regressions included. Server JSON transcript arrays retain saved order; do not use SQLite rowid as a remote transcript identity. Existing shared calibrated semantic ranking is retained. |
| Whisper/Parakeet model-switch deadlock | ActuallyFree `917370e9`: snapshot resident names outside clear paths; serialize load/unload, acquire paired state locks before mutation | Model-free native regressions exercise canceled switches, failed loads and stale-name retries. Existing live/batch leases and Cohere stay intact. |
| Complete participant roster | ActuallyFree `6b48bf00`: meeting-wide SQL label counts, overlap/alias normalization, plus a complete server-response projection | Shared UI counts people beyond the loaded page. Server transport test includes 105 rows and an overlap-only participant. Original speaker labels, text and times are unchanged. Older metadata can fall back to loaded rows. |
| Consume transcript jumps once | Adapted from ActuallyFree `854f5483` to PR7's existing virtualized view and API transport | Shared hook tests delayed pages, summary refresh, a new navigation, stale animation frames and unmount. Full newer upstream pagination/virtualizer rewrite is separate. |
| Deep Night theme | Palette from ActuallyFree v0.2.26; picker/bootstrap, browser/Windows theme application, server validation and account restoration | Server remains the authority while connected; theme uses existing revisioned preference sync and Local restoration. No capture/model preferences are moved to server. |
| Respect recordings folder on import | Adapted from ActuallyFree `3f0f3404` (#85) to PR7's single-copy audio/video import and destination-pinned transfer | Snapshot saved device folder on a blocking worker, reject invalid/blank preferences, surface destination/copy errors, preserve video identity and transfer flow. Does not apply live capture settings during import. Synthetic folder preference tests included; inaccessible network drives and installed capture need acceptance. |

Upstream credit: TylerBuza/Meetily-ActuallyFree (MIT); original commit authors and
licenses retained in cherry-picked files. The navigation/roster/theme adaptations
apply to both shared browser UI and connected desktop, not an embedded separate UI.

## Reviewed and deferred: explicit follow-up work

| Priority | Upstream work | Why it needs a separate integration |
| --- | --- | --- |
| P1 | v0.2.24/25/26 recorder Stop, drained-text/checkpoint recovery, device-switch rollback/mute, Windows timestamp fix (`75662c91`) and source-aware labels (#69) | Port as one ownership-reviewed capture/recovery slice with native platform tests. PR7 additionally pins transfers to an account and must never discard unsent files. Do not overwrite near-live/Cohere paths or infer identity from speaker numbers. Physical Windows/macOS acceptance remains open. |
| P1 | Microphone-activity meeting detection (#76) | Preserve per-device capture selection and one-prompt state; test Windows microphone attribution rather than replacing selection with process-only heuristics. |
| P2 | New pagination/virtualizer/live-scroll/resize work (`40ae4242`, `23bdb5d0`) and paged speaker review (#83) | Shared UI is more evolved than the initial fork. Integrate paging request ownership with API latency, speaker edits, translated turns, images and live word timing. Existing 40-page focus search bound remains. |
| P2 | Per-request summary deadlines/cancellation (#78), template defaults/editor protection (#20) | Snapshot server-account defaults at admission; keep explicit meeting overrides, action-owner fixes and durable cancellation. Native-only provider/template storage must not become the connected client's authority. |
| P2 | Opt-in automatic exports (#72) | Needs explicit per-user server destinations/permissions, worker ownership and revision snapshots. Keep device export paths local; never treat server paths as client paths. Existing manual exports remain. |
| P2 | Retranscription queue (#80) | Reconcile with PR7's persisted server batches, live-capture priority, remote jobs and unified Activity panel; avoid introducing a second queue UI. |
| P2 | Narrow read-only assistant grants / expiry / revocation | Compare against existing authenticated server MCP scopes. Keep owner isolation and separate transcript/speaker opt-ins; do not transplant a single-user loopback trust assumption. |
| P3 | English/Chinese/Japanese i18n, responsive desktop overhaul, minibar opacity/always-on-top | Broad UI integration should preserve account-sync policy, native-only window controls and browser behavior. Locale is separate from transcription/summary languages; minibar choices remain device-owned. |
| P3 | Upstream installer/updater/ROCm/Linux-preview infrastructure | Preserve Ultra's verified release/update origins, runtime pins and server packaging. GPU/platform changes need their own build and hardware qualification. |

A review entry is not an implemented feature. These items supplement
[SERVER_PARITY_CHECKLIST.md](SERVER_PARITY_CHECKLIST.md); earlier P1/P2/P3 acceptance
items remain open. No private recordings, contacts, databases or credentials are
used in these source-level fixtures. An installer, deployment and publication are
separate from source/test results.
