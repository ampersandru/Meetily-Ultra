# Android dependencies

TinyASR source is pinned to 82df8aaa266baacd80f54f80459028dd24e55b31 from
https://github.com/dkaraush/tinyasr and linked through its public C API.
Copyright and Apache-2.0 terms are retained in the bundled license asset.

The English/Russian/Ukrainian language pack and Silero VAD package are fetched
from TelegramMessenger/TinyASR at revision
688bb321efd4609a4ff1378647faba0a6ce4e48e. Their compressed SHA-256 hashes are
pinned in Models.kt. Models download separately after user selection.

AndroidX, Compose, Kotlin, OkHttp and WorkManager are declared in the Gradle build.
This development APK uses the Android SDK debug signer. Production distribution
requires a separately managed release signing key.

Additional CPU runtimes:
- sherpa-onnx 1.12.40 official Android AAR, Apache-2.0, with ONNX Runtime
  under MIT. Bundled license assets retain their notices.
- handy-computer/transcribe.cpp fcdf11ce393741db1bf7a84c9d3b6d74c6684866,
  MIT, including bundled ggml and third-party notices.

EngineModels.kt pins repository revisions, file sizes and SHA-256 for optional
Parakeet v3 int8 (CC BY 4.0), Cohere Transcribe Nano Q8 (Apache-2.0) and
Nemotron-3 Diarization Q8 (OpenMDW-1.1). These models are user downloads, not
bundled APK assets. Model sources are named in the source catalog.
