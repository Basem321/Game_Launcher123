# Standalone relay image (Linux). Build from the repository root:
#   docker build -f crates/relay/Dockerfile -t radial-relay .
# Secrets are never baked into the image; mount a private data directory:
#   docker run -d --name radial-relay -p 41820:41820/udp \
#     -v /srv/radial-relay:/data radial-relay
FROM rust:1-bookworm AS build
WORKDIR /src
COPY . .
RUN cargo build --release -p radial-relay --bin radial-relay

FROM debian:bookworm-slim
RUN useradd --system --home-dir /nonexistent --shell /usr/sbin/nologin radial-relay \
    && install -d -o radial-relay -g radial-relay -m 0700 /data
COPY --from=build /src/target/release/radial-relay /usr/local/bin/radial-relay
USER radial-relay
EXPOSE 41820/udp
VOLUME ["/data"]
ENTRYPOINT ["/usr/local/bin/radial-relay"]
CMD ["serve", "--data-dir", "/data"]
