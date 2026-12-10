Meetily Cohere helper uses transcribe.cpp (MIT), pinned to
fcdf11ce393741db1bf7a84c9d3b6d74c6684866:
https://github.com/handy-computer/transcribe.cpp

Its bundled ggml and other components retain their upstream notices:
https://github.com/handy-computer/transcribe.cpp/blob/fcdf11ce393741db1bf7a84c9d3b6d74c6684866/THIRD-PARTY-LICENSES.md

Cohere Transcribe 2 / Nano model weights (optional separate downloads): Apache 2.0.
GGUF conversions by handy-computer; model catalog pins file revisions and SHA-256.

Meetily's optional alignment entry point is appended to a generated copy of the
pinned Cohere family source at build time (alignment-extension.cpp.inc). It reuses
the upstream encoder and alignment routines without changing the public upstream
ABI or modifying a supplied source checkout. The helper protocol advertises this
extension as experiments=1.
