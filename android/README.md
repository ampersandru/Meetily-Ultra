# Meetily Ultra Android alpha

Native Kotlin/Compose test application for Android 10+ ARM64 phones.
Version 0.5.0-alpha.10 implements the current Android plan below.

## Try the APK

Install the development-signed ARM64 APK. Open Settings → Local models and download TinyASR.
The approximately 35 MB download contains the English/Russian/Ukrainian model
and VAD. Choose a language explicitly, enable Live transcript and record with
Microphone. Stop saves audio and flushes the current sentence. Open a saved
meeting to play audio, rename it, or transcribe the complete saved audio.

Choose an app in Meetily's Audio source picker to restrict playback capture to its UID. The Android screen-sharing prompt grants permission; it does not choose the audio source. Shared-UID packages cannot be separated, and missing/reinstalled selections fail closed. All permitted audio is an explicit separate choice.

App audio uses Android's playback capture permission and records permitted
media only. It does not override another application's capture policy and
does not promise access to cellular or VoIP call audio.

Enter your Meetily Server HTTPS address in Settings → Server connection. Password and system-browser
OAuth sign-in use the existing server APIs. Browser sign-in uses the current
loopback ticket protocol and must finish on this phone before the app process
is removed. It has not been qualified across browser/OEM combinations.

Switch between This phone and Meetily Server in Settings → Server connection. Server mode browses
meetings, groups and contacts, plays downloaded meeting audio, opens attachments,
and searches with keyword/hybrid/semantic modes. Ask AI uses the server's LLM.
A configured embedding endpoint is needed for server semantic search.

On a saved local meeting choose Send to server. The transfer is bound to the
original server/account, resumes acknowledged chunks and verifies the final
audio size/hash. Existing TinyASR text is included. If no text exists, the
server is requested to transcribe it. Summary and indexing are requested from
the configured server pipeline. Phone media is retained by default; Transfers settings can remove it after
receipt verification. The open meeting refreshes to its canonical server copy.

## Implemented

- Foreground mic or permitted playback capture, ongoing Stop notification.
- 16 kHz mono PCM WAV with atomic JSON checkpoints and interrupted-file recovery.
- Native TinyASR streaming partial/final text and a saved-audio pass.
- A bounded-memory WAV follower: slow inference accumulates visible disk-backed
  lag without dropping callback audio or shifting transcript timestamps.
- One local inference owner, verified/pinned model downloads and native license.
- Local meeting playback/title editing, live bookmarks and server bookmark export.
- Keystore-encrypted remembered sessions and password/browser login/logout.
- Native library views, pagination/group filter, contacts, search and Ask AI.
- Authenticated, size/hash-verified media downloads and resumable audio upload.
- Durable WorkManager jobs with per-meeting serialization and bounded retries.

## Remaining before feature parity

Parakeet v3 and Cohere Nano now support experimental CPU live/post transcription. Download them in Settings → Local models and select the live/post engine separately. Captions finalize at speech pauses or a 12-second chunk limit. Parakeet has segment timing rather than aligned words. Nemotron provides live and saved-meeting CPU speaker separation; it does not identify contacts. Speakers are anonymous labels, not recognized people. More language packs, voice profile sync,
separate microphone/playback tracks, arbitrary non-photo attachments, rich
editing, highlights, notes, live remote STT, account-synced UI preferences and
Opus recording remain open. This alpha does not implement automatic deletion
or upload of arbitrary desktop-library files.

Native inference currently shares the application process. A native failure
can interrupt recording. Recovery retains checkpointed audio, but automatic
restart after force-stop or reboot is not implemented. Post-call refinement
restarts from the beginning after interruption and preserves the old transcript
until it succeeds. Additional model downloads resume verified range requests; TinyASR downloads restart. New engines require device memory, thermal and real-time qualification.

The browser/desktop OAuth administration screen remains server-owned.
Mobile sign-in reuses the current desktop handoff. Verified Android App Links
are still planned. Sign-out removes the mobile token, but may leave the identity
provider's browser session active.

## Alpha 4 phone acceptance

1. Enable Live speakers with TinyASR/Cohere and record a two-speaker conversation.
   Confirm labels update before Stop, final words are retained, and audio has no
   gaps. Repeat with screen locked. Watch caption delay, heat and overload status.
2. Open camera/gallery during capture, select photos, stop and upload. Confirm
   photo orientation and timestamps in both phone and server meeting views.
3. Verify transcript follow-scroll, pause it and resume; navigate away and use
   Return to call. Confirm library tabs have no repeated recorder controls.
4. Select App audio, then choose the desired app in Meetily's Audio source picker.
   Alternate audio from that app and another app. The second app must be silent
   in the saved recording. Repeat with All permitted audio as the control.
2. Download Parakeet or Cohere Nano in Settings → Server connection. Choose each independently for
   live/post transcription. Test a short recording first, then screen lock and
   longer speech; monitor memory, warmth and caption delay.
3. Transcribe a saved two-speaker recording, download Nemotron and choose
   Identify speakers before sending it to the server. Confirm text/times stay
   intact, anonymous speakers appear, and upload retains those labels.
4. Interrupt a model download and transfer, reopen the app and retry. Verify the
   uploaded audio plays and originals remain on the phone.

Enable Live speakers on the dedicated Recording tab to run the low-latency
Nemotron preset alongside transcription. This is opt-in CPU processing. Turns
appear while recording and provisional anonymous labels may revise. A bounded-buffer reader follows the saved WAV and reports backlog time rather than permanently pausing when inference is slow. Stop drains captured audio before finalizing. Buffered speaker labels (~30 s algorithmic lookahead) are the default; Fast (~1 s) remains optional and may cost more CPU. Speaker names are not
recognized from voice profiles yet.

Recording is no longer repeated across library sections. The call screen follows
new transcript rows by default; Follow latest can be toggled while reviewing.
Camera and Add photo retain the recording timestamp from opening the picker.
Photos are decoded to at most 2048 pixels on the longest edge, orientation
corrected and stored as JPEG; the original photo remains in the source album.
Photo JPEGs and audio upload as separate checksummed assets, verified by key
rather than response order. Photo additions are rejected after upload freezes.

Settings has Server connection (password/browser sign-in and remembered session),
General (desktop palettes, name and storage), Transcription, Summaries and Local
models. Local Groups and Contacts can be created; meetings can be assigned to
groups. Tap a saved transcript speaker to name them before upload; local contacts
link meetings with that explicit name. Local Search is keyword-only. Summaries
and Ask AI can use an explicitly configured OpenAI-compatible endpoint; the API
key is encrypted and is not carried to a different endpoint URL. This sends
transcript context to that endpoint. On-device LLM inference/downloads remain
open. Server views continue to use the server library and configured AI.

The library selector does not choose processing locations. In Transcription, select live and post-call processing independently. In Summaries, select Meetily Server or the phone's AI endpoint. For phone STT + server LLM, choose This phone for both transcription phases and Meetily Server for summaries, then Send to server after processing.

Server contacts now use their names/details and show related meetings/actions. Groups have dashboards with recent meetings/actions; action completion uses revision checks. Android Back returns through previous screens before exiting at the library root.

Local groups/contacts are phone-owned in this alpha and are not yet migrated as
server workspace entities. Meeting speaker names, summaries, bookmarks and photo
timestamps are included in transfer. Server mode browses existing groups/contacts.
Simultaneous mic/app tracks and remote live transcription remain unimplemented.

## Build

Use JDK 17, Android SDK platform 35, build-tools 35.0.0, NDK 28.0.13004108 and
CMake 3.22.1. Gradle 8.11.1 is pinned in the wrapper. Native libraries are linked
with 16 KiB ELF page alignment.

Clone https://github.com/dkaraush/tinyasr separately and check out
82df8aaa266baacd80f54f80459028dd24e55b31. Add the aarch64-linux-android Rust target.
Set CARGO_TARGET_AARCH64_LINUX_ANDROID_LINKER to the NDK's
aarch64-linux-android29-clang tool, and build the library.

    cargo generate-lockfile --offline
    cargo build --locked --release --features c-api --target aarch64-linux-android

Then set ANDROID_HOME and JAVA_HOME and build this project.

    ./gradlew -PtinyasrRoot=/absolute/path/to/tinyasr -PtranscribeRoot=/absolute/path/to/transcribe -PsherpaAar=/absolute/path/to/sherpa.aar :app:assembleDebug :app:testDebugUnitTest :app:lintDebug

Windows automation is in scripts/build-windows.ps1. Pass -Sdk, -Java and
-NativeSource, -TranscribeSource and -SherpaAar. Use transcribe.cpp commit fcdf11ce393741db1bf7a84c9d3b6d74c6684866 and the official sherpa-onnx 1.12.40 AAR (see the workflow for its SHA-256). It checks the TinyASR revision and writes the APK/checksum/status
to H:/vibing/meetily/android by default. Tool caches and signing keys are local
and must never be committed.

## Qualification

The build must pass JVM URL/WAV and HTTP token-redirect tests, Android lint,
APK signature verification and native ELF page-size checks. These do not
establish mic routing, Bluetooth behavior, thermal performance, recognition
quality or background survival on real phones.

No connected Android device was available during initial implementation.
Test mic permission, recording with screen locked, Stop from notification,
source silencing, playback, model download/recognition, network loss and
same-account upload recovery on an actual phone before relying on recordings.

## Alpha 5 testing

Generate summary now sends only transcript context to the configured Meetily
server LLM; it does not require audio transfer. Deploy the matching server source
first. Transfers are a separate manual or opt-in automatic action in Settings.
Automatic upload can wait for charging, unmetered Wi-Fi and sufficient battery.
Transferred meetings open the editable server copy and refresh its generated
title/summary.

The bottom player supports ten-second skips, speed and timestamp/word seeking.
Transcript, Summary, Files and Actions have separate panels. Speaker labels open
contact selection; the saved-phone voice action sends short speech samples to
server-owned profiles. See docs/ANDROID_APP_PLAN.md for contracts, privacy/data
flow, test evidence and remaining physical-device acceptance.

## Alpha 6 acceptance

Deploy the matching PR7 server image before testing the new meeting browser.
In Transcription, enable Live Nemotron and Match names with server profiles;
choose fast mode to exercise automatic buffered recovery. Saved server profiles
and its voice model must be configured. Brief/overlapping speech alone is not
enough to identify someone. After a clear matched turn, the same anonymous
cluster's shorter turns should receive the name. Manual labels must remain intact.

Check Summary for formatted Markdown and explicit links, and Transcript for
word highlighting while playing, paused and seeking. All meetings shows twenty
newest meetings per page with group/tag/title filters and sorting. Check phone
and server libraries independently. Try a long call, screen lock, loss of network,
a speaker-mode transition and Stop while both model workers are behind.

## Alpha 7 testing

In Recording, choose Microphone or App audio; the last choice is saved. Audio
sources supports selecting several apps, and app audio can include the microphone.
Android 14+ requests default-display permission, while capture still records only
the selected permitted audio. Android's consent prompt cannot be removed.
Live transcription, live Nemotron and name matching are in Transcription settings.

Enable Keep screen on in the live view or General. Stop should open the current
meeting with completion progress, then follow its server title/summary after
upload. Check older desktop meetings' word clicks/highlights as well as new phone
meetings. Segments without real word times use segment playback and say so.

Transfers contains opt-in verified local audio/attachment deletion and cleanup of
previously uploaded meetings. Test with disposable meetings first: check server
playback/photos, local storage reclaimed, metadata retained, interrupted retry and
account isolation. Ask AI has a scrollable Markdown sheet with progress and Stop.
The same alpha 6 server API is used; this update adds no server routes.

## Alpha 8 testing

During app-audio recording, switch Record microphone on/off without stopping
app audio. Check audible source transitions, continuous timestamps, subsequent
speaker labeling and Stop. Hardware must only capture the microphone while on.
App-only recordings temporarily reserve source journals; unused copies are
removed after a successful Stop. Interrupted captures retain recovery files.

Settings is now the leading gear. Search/Ask AI share equal-size controls with a
sparkle icon, and group dashboards have their own scoped search/answer sheets.
Try the same query in two groups and verify neither returns the other's evidence.
Semantic/hybrid image and video results should show protected image/frame
previews. Unsupported formats show an explicit fallback. The launcher uses the
existing Meetily Ultra icon.

Use the existing alpha 6+ server; no new server route/deployment is needed.
Physical-device mic transitions, launcher appearance and preview rendering remain
acceptance tests. This APK is a development build, not a published release.

### Alpha 9 UI acceptance

Update the server to the same source commit for the mobile overview endpoint.
Test all three capture modes (App Audio requires selected apps), optional mic,
server/local switching during loading, compact meeting/group sections, contact
counts beyond the first twenty meetings, and the persistent waveform player.
The bottom status view can be minimized or closed without stopping work.
Meeting maintenance is under the circular sparkle button; title editing and
transfer controls are under its edit/transfer entry. Phone-only indexing and
Opus compression remain server-copy operations. Android projection permission
cannot be suppressed. This APK remains development signed and device acceptance
is separate from assembly, JVM tests and lint.

### Alpha 10 acceptance

Verify notification Pause/Resume and Stop with microphone, selected apps and all
phone audio, including stopping while paused. Paused wall time must not add
silence, source drift or stale audio on resume. Notification dismissal remains
OS-controlled on Android 14+; capture continues independently. Also test IME
Search/Send, separate meeting Search/Ask tools, search types (including None),
directory keyword filters, hidden recording sidecars, status auto-hide after
completion and rounded status corners in each theme. Alpha 9's server deployment
is sufficient; these changes do not require a desktop/server rebuild.
