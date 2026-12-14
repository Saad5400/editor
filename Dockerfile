# The editor's server for an application to run beside itself, with the files a page needs, and
# `editor-cli`, the program the application runs itself, with CLM's profile (static, so it runs in
# any Linux image).
# Build: docker build -t adalah-it/editor-server .
FROM rust:1-bookworm AS build
WORKDIR /src
COPY rust-toolchain.toml .
RUN rustup show && rustup target add x86_64-unknown-linux-musl
RUN cargo install wasm-bindgen-cli --version 0.2.130 --locked
COPY . .
RUN cargo build --release --locked -p ed-clm-server -p ed-clm-migrate \
    && cargo build --release --locked -p ed-bind-cli --features clm --target x86_64-unknown-linux-musl
RUN cargo xtask web

FROM debian:bookworm-slim
RUN apt-get update && apt-get install -y --no-install-recommends ca-certificates curl && rm -rf /var/lib/apt/lists/*
COPY --from=build /src/target/release/ed-clm-server /src/target/release/ed-clm-migrate /src/target/x86_64-unknown-linux-musl/release/editor-cli /usr/local/bin/
# What a browser fetches: publish both directories side by side under one path of the application.
COPY --from=build /src/shell /srv/editor/shell
COPY --from=build /src/dictionaries /srv/editor/dictionaries
RUN rm -f /srv/editor/shell/demo.html /srv/editor/shell/index.html /srv/editor/shell/plain.html /srv/editor/shell/element.html
# Rooms for browsers on 8090 (WebSocket), the application's own side on 8091.
ENV EDITOR_DOCUMENTS=/srv/editor/documents EDITOR_SECRET_FILE=/srv/editor/secret EDITOR_FONTS=/srv/editor/fonts
EXPOSE 8090 8091
VOLUME ["/srv/editor/documents"]
CMD ["sh", "-c", "exec ed-clm-server 0.0.0.0:8090 \"$EDITOR_DOCUMENTS\" \"$EDITOR_SECRET_FILE\" 0.0.0.0:8091 \"$EDITOR_FONTS\""]
