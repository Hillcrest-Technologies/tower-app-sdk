# The App SDK's image: everything an App author needs on any machine with
# Docker - wasi-sdk 34 for C Apps, Rust with the wasm32-unknown-unknown
# target for Rust Apps, MicroPython 1.26.1 for wasm32 and mpy-cross for
# Python Apps (/opt/tower-py, agent-c/apps-sdk/python/build.sh's output),
# tower-app, and the router's own bus and App host
# (edge-runtime, edge-runtime-apps) built for Linux, which is what
# `tower-app run` runs an App under. tower-app on macOS and Windows runs
# `run` inside it (cli/src/docker.rs), and a partner's CI can run
# `tower-app check`, `build` and `pack` in it. Tower's App builder
# (tools/app-builder) builds and checks every version a partner sends in it,
# so it also carries clippy, cargo-audit and a snapshot of the RustSec
# advisory database (K6b2) - a partner's CI can run the same checks.
#
# Built from the repository's root - the runtime and the App host are
# agent-c's sources, and agent-c/build.sh reads the packages' VERSION files
# under apps/provisioning/ - with Dockerfile.dockerignore letting in only
# those (CI publishes the same build to Tower's private registry for its App
# builder; a partner builds it themselves):
#
#   docker build -t tower-app-sdk:0.3.4 -f agent-c/apps-sdk/docker/Dockerfile .
#
# The tag's version is tower-app's (cli/Cargo.toml): that is the tag
# `tower-app run` looks for. BOUNDARY: the edge-runtime here is built from
# the same checkout as tower-app, not from a published runtime release -
# the router an App meets runs whatever edge-runtime it was given.

# --- build: the router's binaries for this machine, and tower-app ----------
FROM rust:1.99.1-slim-trixie AS build
RUN apt-get update -qq \
 && apt-get install -y -qq --no-install-recommends gcc libc6-dev file \
    make bzip2 curl ca-certificates \
 && rm -rf /var/lib/apt/lists/*
COPY agent-c /src/agent-c
# The four VERSION files build.sh reads, one by one: a COPY of the whole
# apps/provisioning finds nothing under buildah, which filters out a
# directory the ignore file lets in only a file below.
COPY apps/provisioning/edge_light/VERSION /src/apps/provisioning/edge_light/VERSION
COPY apps/provisioning/autoramp/VERSION /src/apps/provisioning/autoramp/VERSION
COPY apps/provisioning/edge_runtime/VERSION /src/apps/provisioning/edge_runtime/VERSION
COPY apps/provisioning/mbserver/VERSION /src/apps/provisioning/mbserver/VERSION
WORKDIR /src/agent-c
# build.sh's own host targets: edge-runtime (the bus) and edge-runtime-apps
# (mod_apps.c on the WAMR release build.sh pins and checks by digest).
RUN bash build.sh runtime && bash build.sh apps
RUN cd apps-sdk && cargo build --release --locked -p tower-app-cli

# --- the App builder's checks: cargo-audit and the RustSec database ----------
# K6b2 (2026-12-06): tools/app-builder runs `cargo audit` on a Rust App's
# Cargo.lock inside the build's sandbox, which has no network, so the
# advisory database is a snapshot taken HERE, when the image is built, and
# read with --no-fetch. A rebuilt image is a fresher database; the builder
# names the snapshot's commit and date in the check's detail, so a reviewer
# can see how old it was. ADVISORY_DB_REF pins it when a build must be
# reproduced; the default is the database's main branch as it is today.
FROM rust:1.99.1-slim-trixie AS audit
ARG CARGO_AUDIT_VERSION=0.23.0
ARG ADVISORY_DB_REF=main
RUN apt-get update -qq \
 && apt-get install -y -qq --no-install-recommends git ca-certificates pkg-config libssl-dev \
 && rm -rf /var/lib/apt/lists/*
RUN cargo install --locked --root /opt/cargo-audit "cargo-audit@${CARGO_AUDIT_VERSION}"
RUN git clone --quiet https://github.com/rustsec/advisory-db.git /opt/rustsec/advisory-db \
 && git -C /opt/rustsec/advisory-db checkout --quiet "$ADVISORY_DB_REF" \
 && git -C /opt/rustsec/advisory-db log -1 --format='%H %cs' > /opt/rustsec/SNAPSHOT

# --- wasi-sdk 34, for the image and for the Python stage -----------------------
FROM rust:1.99.1-slim-trixie AS wasi
# wasi-sdk 34 for the image's own architecture (MR !575 review #6: an
# x86_64 clang in an arm64 image cannot run). BuildKit sets TARGETARCH. The
# x86_64 digest is the one agent-c/apps-sdk/build.sh names; the arm64 one
# was taken from the release's arm64-linux tarball on 2026-12-04. Any other
# architecture stops the build here, naming it.
ARG TARGETARCH
ARG WASI_SDK_RELEASE=https://github.com/WebAssembly/wasi-sdk/releases/download/wasi-sdk-34
RUN case "${TARGETARCH:-amd64}" in \
      amd64) WASI_ARCH=x86_64 WASI_SDK_SHA256=b761e3a0721dbae9c09a0059e5fdb2bf917d1b4a8a7b430fb3b5aafb0984b2c4 ;; \
      arm64) WASI_ARCH=arm64 WASI_SDK_SHA256=f7e243dff54d60bcc576e94d6166b69f410f2500ae4a9ceef34315be10e77971 ;; \
      *) echo "no wasi-sdk 34 for $TARGETARCH" >&2; exit 1 ;; \
    esac \
 && apt-get update -qq \
 && apt-get install -y -qq --no-install-recommends curl ca-certificates \
 && curl -fsSL "$WASI_SDK_RELEASE/wasi-sdk-34.0-$WASI_ARCH-linux.tar.gz" -o /tmp/wasi-sdk.tar.gz \
 && echo "$WASI_SDK_SHA256  /tmp/wasi-sdk.tar.gz" | sha256sum -c --strict - \
 && mkdir /opt/wasi-sdk \
 && tar xzf /tmp/wasi-sdk.tar.gz -C /opt/wasi-sdk --strip-components=1 \
 && rm /tmp/wasi-sdk.tar.gz

# --- Python Apps: MicroPython for wasm32, and mpy-cross ------------------------
# python/build.sh fetches the MicroPython release it pins and checks its
# digest, builds mpy-cross for this architecture and libtowerpy.a for
# wasm32, and links no App: `tower-app build` links each one from what it
# leaves in /opt/tower-py.
FROM wasi AS python
RUN apt-get update -qq \
 && apt-get install -y -qq --no-install-recommends gcc libc6-dev make python3 xz-utils \
 && rm -rf /var/lib/apt/lists/*
COPY agent-c/apps-sdk/python /src/apps-sdk/python
COPY agent-c/apps-sdk/tower.h /src/apps-sdk/tower.h
RUN WASI_SDK=/opt/wasi-sdk bash /src/apps-sdk/python/build.sh /opt/tower-py

# --- the image ----------------------------------------------------------------
FROM rust:1.99.1-slim-trixie
# curl stays in the image: `tower-app submit` sends the bundle through it
# (cli/src/submit.rs), and purging it left submit in the image ending on
# "curl is not installed here" (MR !646's review).
RUN apt-get update -qq \
 && apt-get install -y -qq --no-install-recommends curl ca-certificates \
 && rm -rf /var/lib/apt/lists/* \
 && rustup target add wasm32-unknown-unknown \
 && rustup component add clippy
COPY --from=wasi /opt/wasi-sdk /opt/wasi-sdk
COPY --from=python /opt/tower-py /opt/tower-py
COPY --from=build /src/agent-c/dist/edge-runtime-host /usr/local/bin/edge-runtime
COPY --from=build /src/agent-c/dist/edge-runtime-apps-host /usr/local/bin/edge-runtime-apps
COPY --from=build /src/agent-c/dist/wamr-LICENSE /usr/local/share/tower-app/wamr-LICENSE
COPY --from=build /src/agent-c/apps-sdk/target/release/tower-app /usr/local/bin/tower-app
# The builder's checks (tools/app-builder/builder.py, INSPECT): cargo-audit
# and the database it reads, which `cargo audit --db` opens as a git
# checkout - its .git comes along.
COPY --from=audit /opt/cargo-audit/bin/cargo-audit /usr/local/cargo/bin/cargo-audit
COPY --from=audit /opt/rustsec /opt/rustsec
ENV WASI_SDK=/opt/wasi-sdk \
    TOWER_PY=/opt/tower-py \
    TOWER_RUNTIME_DIR=/usr/local/bin
WORKDIR /work
CMD ["tower-app", "--help"]
