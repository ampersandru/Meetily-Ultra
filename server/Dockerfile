FROM rust:1.98-bookworm AS builder
WORKDIR /src
COPY server/ server/
COPY server-client/ server-client/
RUN cargo build --locked --release --manifest-path server/Cargo.toml

FROM debian:bookworm-slim
RUN groupadd --gid 10001 meetily && useradd --uid 10001 --gid meetily --no-create-home meetily \
    && mkdir /data && chown meetily:meetily /data
COPY --from=builder /src/server/target/release/meetily-server /usr/local/bin/meetily-server
USER 10001:10001
ENV MEETILY_DATA_DIR=/data MEETILY_BIND=0.0.0.0:8179
VOLUME ["/data"]
EXPOSE 8179
ENTRYPOINT ["/usr/local/bin/meetily-server"]
