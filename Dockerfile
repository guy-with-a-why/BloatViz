####################
# Setup base image #
####################

# Always specify versions for both cargo-chef and Rust explicitly, and only update
# this line with new versions after testing them
FROM lukemathwalker/cargo-chef:0.1.73-rust-1.91-bookworm AS chef

RUN apt-get update && apt-get install -y libclang-dev cmake libcapstone-dev zlib1g-dev pkg-config

WORKDIR /app/bloatviz

##########################################
# Detect whether to rebuild dependencies #
##########################################

FROM chef AS planner

# Only copy across the files cargo-chef needs at this stage
COPY Cargo.toml Cargo.lock ./
COPY bloaty-sys/Cargo.toml bloaty-sys/
COPY bloaty/Cargo.toml bloaty/
COPY bloatviz/Cargo.toml bloatviz/
COPY rust-toolchain.toml ./

RUN cargo chef prepare --recipe-path recipe.json

######################
# Build dependencies #
######################

FROM chef AS builder

COPY --from=planner /app/bloatviz/recipe.json recipe.json
# Build dependencies - if the Cargo.toml files have not changed between runs,
# then this will remain cached (and not rerun)
RUN cargo chef cook --release --recipe-path recipe.json

#####################
# Build application #
#####################

# Default to clang for the build
# See "Known issues" in the repository README for why clang is preferred over g++
ARG CPP_COMPILER_PACKAGE="clang"
RUN apt install -y ${CPP_COMPILER_PACKAGE}

COPY . .
RUN cargo build --release --package bloatviz -vv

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
