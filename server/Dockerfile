FROM node:24-bookworm AS web
WORKDIR /web-src
RUN npm install --global pnpm@11.9.0
COPY frontend/package.json frontend/pnpm-lock.yaml frontend/pnpm-workspace.yaml ./
RUN PNPM_CONFIG_ENABLE_GLOBAL_VIRTUAL_STORE=false pnpm install --frozen-lockfile
COPY frontend/ ./
RUN NEXT_TELEMETRY_DISABLED=1 pnpm run build

FROM rust:1.98-bookworm AS builder
WORKDIR /src
COPY server/ server/
COPY server-client/ server-client/
COPY speech/ speech/
COPY frontend/src-tauri/src/diarization/dsp.rs frontend/src-tauri/src/diarization/dsp.rs
COPY frontend/src-tauri/src/embeddings/ranking.rs frontend/src-tauri/src/embeddings/ranking.rs
COPY frontend/src-tauri/src/embeddings/formatting.rs frontend/src-tauri/src/embeddings/formatting.rs
RUN cargo build --locked --release --manifest-path server/Cargo.toml

FROM debian:bookworm-slim
RUN apt-get update && apt-get install -y --no-install-recommends ffmpeg tesseract-ocr poppler-utils antiword python3-venv libgomp1 ca-certificates && rm -rf /var/lib/apt/lists/*
RUN python3 -m venv /opt/ort && /opt/ort/bin/pip install --no-cache-dir onnxruntime==1.22.0
ENV ORT_DYLIB_PATH=/opt/ort/lib/python3.11/site-packages/onnxruntime/capi/libonnxruntime.so.1.22.0
RUN groupadd --gid 10001 meetily && useradd --uid 10001 --gid meetily --no-create-home meetily \
    && mkdir -p /data/sqlite-tmp && chown -R meetily:meetily /data
COPY --from=builder /src/server/target/release/meetily-server /usr/local/bin/meetily-server
COPY --from=builder /src/speech/tinyasr/LICENSE-TinyASR.txt /usr/share/doc/meetily/TinyASR-LICENSE.txt
COPY --from=web /web-src/out /web
USER 10001:10001
ENV MEETILY_DATA_DIR=/data MEETILY_SQLITE_TMPDIR=/data/sqlite-tmp SQLITE_TMPDIR=/data/sqlite-tmp MEETILY_BIND=0.0.0.0:8179 MEETILY_WEB_DIR=/web
VOLUME ["/data"]
EXPOSE 8179
ENTRYPOINT ["/usr/local/bin/meetily-server"]
