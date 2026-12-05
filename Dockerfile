####################
# Setup base image #
####################

# Always specify versions for both cargo-chef and Rust explicitly, and only update
# this line with new versions after testing them. Rust matches rust-toolchain.toml.
FROM lukemathwalker/cargo-chef:0.1.73-rust-1.91.1-bookworm@sha256:ac22e8377f914b774d0d3a27cb60ab93b9115d39ef3f72e01f2dfbb55433b3eb AS chef

WORKDIR /app/bloatviz

##########################################
# Detect whether to rebuild dependencies #
##########################################

FROM chef AS planner

# Only copy across the files cargo-chef needs at this stage
COPY Cargo.toml Cargo.lock ./
COPY bloaty/Cargo.toml bloaty/
COPY bloatviz/Cargo.toml bloatviz/
COPY rust-toolchain.toml ./

RUN cargo chef prepare --recipe-path recipe.json

################
# Build bloaty #
################

FROM chef AS bloaty

# Checksums from the release's SHASUMS256.txt
ARG MISE_VERSION=2026.11.7
ARG TARGETARCH
RUN case "$TARGETARCH" in \
      amd64) arch=x64 sum=8f5426d9971eaf713b37509749174ca69cf2f08b8b25e389168dcfcab9cd1a4d ;; \
      arm64) arch=arm64 sum=e4392a51b1b99107b3dd0c8c1b1efa737b614e15950af34921067ce829929af8 ;; \
      *) echo "No mise build for $TARGETARCH" >&2; exit 1 ;; \
    esac && \
    curl -fsSL -o /usr/local/bin/mise \
      "https://github.com/jdx/mise/releases/download/v${MISE_VERSION}/mise-v${MISE_VERSION}-linux-${arch}" && \
    echo "${sum}  /usr/local/bin/mise" | sha256sum -c - && \
    chmod +x /usr/local/bin/mise

COPY mise.toml justfile ./
ENV MISE_TRUSTED_CONFIG_PATHS=/app/bloatviz/mise.toml
# Docker has no systemd scope to cap the compile, so --build-arg BLOATY_JOBS=N lowers its jobs
ARG BLOATY_JOBS
# The cache keeps mise's tools between builds
RUN --mount=type=cache,target=/root/.local/share/mise \
    mise install && mise exec -- just bloaty && strip target/bloaty/build/bloaty

######################
# Build dependencies #
######################

FROM chef AS builder

COPY --from=planner /app/bloatviz/recipe.json recipe.json
# Build dependencies - if the Cargo.toml files have not changed between runs,
# then this will remain cached (and not rerun)
RUN --mount=type=cache,target=/usr/local/cargo/registry \
    cargo chef cook --release --recipe-path recipe.json

#####################
# Build application #
#####################

COPY . .
RUN --mount=type=cache,target=/usr/local/cargo/registry \
    cargo build --release --locked --package bloatviz -vv

RUN mkdir /out && \
    cp /app/bloatviz/target/release/bloatviz /out && \
    # Produce a file containing only debug symbols
    strip /out/bloatviz --only-keep-debug -o /out/bloatviz.debuginfo && \
    chmod -x /out/bloatviz.debuginfo && \
    # Strip the executable
    strip /out/bloatviz

####################
# Export artifacts #
####################

FROM scratch AS export
COPY --from=builder /out/bloatviz /out/bloatviz.debuginfo /
COPY --from=bloaty /app/bloatviz/target/bloaty/build/bloaty /
