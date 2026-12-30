# Rust login server.
# Build from the repository root:
#   docker build -f login.Dockerfile -t l2-rust-login .

# The images are pinned by digest; the tag beside it only says which one it is.
FROM rust:1.96-alpine@sha256:a41f7740f8b45d45795624eec13a8b42263cc700f19f7e4e86e04d3dda08a479 AS builder
RUN apk add --no-cache musl-dev
WORKDIR /build
COPY Cargo.toml Cargo.lock ./
COPY crates ./crates
RUN cargo build --release --locked -p loginserver

FROM alpine:3.20@sha256:d9e853e87e55526f6b2917df91a2115c36dd7c696a35be12163d44e6e2a4b6bc AS runtime
RUN addgroup -S app_grp && adduser -S app -G app_grp
USER app
WORKDIR /home/app
# Same layout the binary expects: dist/login/config, dist/login/data.
# Not the rest of dist/: the game server's key and the database backups are there.
RUN mkdir -p dist/backup
COPY --chown=app:app_grp dist/login ./dist/login
COPY --chown=app:app_grp --from=builder /build/target/release/loginserver loginserver
EXPOSE 2106
# Only needed for a game server outside this container. Then LoginHostname must be
# this container's private address (docs/RUNNING.md, "Ports"); as shipped, the
# port listens on loopback.
EXPOSE 9014

# Config values are overridable via env: DIST_LOGIN_CONFIG_<FILE>_<KEY>
# (e.g. DIST_LOGIN_CONFIG_DATABASE_URL=jdbc:sqlite:./data/l2.db), matching the Java
# PropertiesParser env convention.
ENTRYPOINT ["./loginserver"]
