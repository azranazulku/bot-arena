# syntax=docker/dockerfile:1
# Builds the images of the server, the worker and the runner. See compose.yaml.

FROM rust:1-slim-trixie@sha256:996ea1f6b13cbc7c6af06cca5e109a178aadc9717bfcd58ca64240f9bbc15e7c AS rust
RUN apt-get update \
    && apt-get install --yes --no-install-recommends clang lld make \
    && rm -rf /var/lib/apt/lists/*
RUN rustup target add riscv32im-unknown-none-elf wasm32-unknown-unknown
WORKDIR /src
COPY Cargo.lock Cargo.toml ./
RUN cargo install wasm-bindgen-cli --locked \
    --version "$(grep -A1 'name = "wasm-bindgen"' Cargo.lock | sed -n 's/version = "\(.*\)"/\1/p')"
COPY bots bots
COPY crates crates
COPY sdk sdk
COPY web/scripts web/scripts
RUN web/scripts/assets.sh
# The directories become volumes, which take over the owner.
RUN --mount=type=cache,target=/usr/local/cargo/registry --mount=type=cache,target=/src/target \
    cargo build --release --locked -p server -p worker -p arena-runner \
    && mkdir -p /out/empty \
    && cp target/release/server target/release/worker target/release/arena-runner /out/

FROM node:24-trixie-slim@sha256:fc3d17e5f2086c620cceb5410af6a7b1e44e6e3079865fbd991101784c896fe6 AS web
WORKDIR /src/web
COPY web/package.json web/package-lock.json ./
RUN npm ci --no-audit --no-fund
COPY web ./
COPY --from=rust /src/web/generated generated
RUN npx ng build --configuration production,server

# The final images contain no shell and no other programs.
FROM gcr.io/distroless/cc-debian13:nonroot@sha256:147226966a55b5d45e282d5c504872f2b0abcc2ef2a3a7eba44f8e175f872bdd AS base

FROM base AS server
COPY --from=rust /out/server /server
COPY --from=rust /src/web/generated/bots /built-in-bots
COPY --from=web /src/web/dist/web/browser /web
COPY --from=rust --chown=10001:10000 /out/empty /bots
USER 10001:10000
ENTRYPOINT ["/server"]

FROM base AS worker
COPY --from=rust /out/worker /worker
USER 10002:10000
ENTRYPOINT ["/worker"]

FROM base AS runner
COPY --from=rust /out/arena-runner /arena-runner
COPY --from=rust --chown=10003:10000 /out/empty /run/arena
USER 10003:10000
ENTRYPOINT ["/arena-runner"]
