# Meetily Ultra Android alpha

Native Kotlin/Compose test application for Android 10+ ARM64 phones.
Version 0.5.0-alpha.2 is an initial implementation of the Android plan.

## Try the APK

Install the development-signed ARM64 APK. Open Account and download TinyASR.
The approximately 35 MB download contains the English/Russian/Ukrainian model
and VAD. Choose a language explicitly, enable Live transcript and record with
Microphone. Stop saves audio and flushes the current sentence. Open a saved
meeting to play audio, rename it, or transcribe the complete saved audio.

Choose an app in Meetily's Audio source picker to restrict playback capture to its UID. The Android screen-sharing prompt grants permission; it does not choose the audio source. Shared-UID packages cannot be separated, and missing/reinstalled selections fail closed. All permitted audio is an explicit separate choice.

App audio uses Android's playback capture permission and records permitted
media only. It does not override another application's capture policy and
does not promise access to cellular or VoIP call audio.

Enter your Meetily Server HTTPS address in Account. Password and system-browser
OAuth sign-in use the existing server APIs. Browser sign-in uses the current
loopback ticket protocol and must finish on this phone before the app process
is removed. It has not been qualified across browser/OEM combinations.

Switch between This phone and Meetily Server in Account. Server mode browses
meetings, groups and contacts, plays downloaded meeting audio, opens attachments,
and searches with keyword/hybrid/semantic modes. Ask AI uses the server's LLM.
A configured embedding endpoint is needed for server semantic search.

On a saved local meeting choose Send to server. The transfer is bound to the
original server/account, resumes acknowledged chunks and verifies the final
audio size/hash. Existing TinyASR text is included. If no text exists, the
server is requested to transcribe it. Summary and indexing are requested from
the configured server pipeline. Local recordings are retained in this alpha.
Back out and refresh after processing to view the server result.

## Implemented

- Foreground mic or permitted playback capture, ongoing Stop notification.
- 16 kHz mono PCM WAV with atomic JSON checkpoints and interrupted-file recovery.
- Native TinyASR streaming partial/final text and a saved-audio pass.
- A bounded inference queue that never blocks file capture. Overflow stops new
  live decoding so subsequent timestamps cannot shift across dropped input.
- One local inference owner, verified/pinned model downloads and native license.
- Local meeting playback/title editing, live bookmarks and server bookmark export.
- Keystore-encrypted remembered sessions and password/browser login/logout.
- Native library views, pagination/group filter, contacts, search and Ask AI.
- Authenticated, size/hash-verified media downloads and resumable audio upload.
- Durable WorkManager jobs with per-meeting serialization and bounded retries.

## Remaining before feature parity

Parakeet v3 and Cohere Nano now support experimental CPU live/post transcription. Download them in Account and select the live/post engine separately. Captions finalize at speech pauses or a 12-second chunk limit. Parakeet has segment timing rather than aligned words. Nemotron provides a separate saved-meeting CPU speaker pass; it does not identify contacts. Live speakers are
source labels, not recognized people. More language packs, voice profile sync,
separate microphone/playback tracks, attachments added on the phone, rich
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

## Alpha 2 phone acceptance

1. Select App audio, then choose the desired app in Meetily's Audio source picker.
   Alternate audio from that app and another app. The second app must be silent
   in the saved recording. Repeat with All permitted audio as the control.
2. Download Parakeet or Cohere Nano in Account. Choose each independently for
   live/post transcription. Test a short recording first, then screen lock and
   longer speech; monitor memory, warmth and caption delay.
3. Transcribe a saved two-speaker recording, download Nemotron and choose
   Identify speakers before sending it to the server. Confirm text/times stay
   intact, anonymous speakers appear, and upload retains those labels.
4. Interrupt a model download and transfer, reopen the app and retry. Verify the
   uploaded audio plays and originals remain on the phone.

Nemotron is post-call only in this alpha. Voice-profile matching, simultaneous
mic/app tracks and remote live transcription remain unimplemented.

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
