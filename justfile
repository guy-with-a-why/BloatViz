set shell := ["bash", "-euo", "pipefail", "-c"]

# google/bloaty main, 2026-11-05
bloaty_rev := "ccb49b0be3d5bc0dd156bcf16f1515726c395ec5"
bloaty_dir := justfile_directory() / "target" / "bloaty"

# Compile jobs. Empty means one per CPU, or one per GiB of free memory if that's fewer
bloaty_jobs := env("BLOATY_JOBS", "")

# The compile's memory cap, in systemd's MemoryMax syntax
bloaty_memory := env("BLOATY_MEMORY", "60%")

# List every recipe
default:
    @just --list

# Build bloaty at the pinned commit into target/bloaty/build/bloaty
bloaty:
    #!/usr/bin/env bash
    set -euo pipefail
    dir={{ quote(bloaty_dir) }}
    rev={{ quote(bloaty_rev) }}
    if [ -x "$dir/build/bloaty" ] && [ "$(cat "$dir/rev" 2>/dev/null)" = "$rev" ]; then
        echo "bloaty $rev is already built"
        exit 0
    fi
    if [ "$(git -C "$dir/src" rev-parse -q --verify HEAD 2>/dev/null)" != "$rev" ]; then
        rm -rf "$dir"
        git init -q "$dir/src"
        git -C "$dir/src" fetch -q --depth 1 https://github.com/google/bloaty.git "$rev"
        git -C "$dir/src" checkout -q FETCH_HEAD
    fi
    git -C "$dir/src" submodule update -q --init --depth 1 \
        third_party/abseil-cpp third_party/capstone third_party/demumble \
        third_party/protobuf third_party/re2 third_party/zlib third_party/zstd
    # The policy minimum lets CMake 4 configure the bundled zlib, which declares one below 3.5.
    # Bundled dependencies only, so every host builds the same bloaty.
    cmake -S "$dir/src" -B "$dir/build" -DCMAKE_BUILD_TYPE=Release \
        -DCMAKE_POLICY_VERSION_MINIMUM=3.5 -DBUILD_TESTING=OFF \
        -DBLOATY_PREFER_SYSTEM_ABSL=OFF -DBLOATY_PREFER_SYSTEM_CAPSTONE=OFF \
        -DBLOATY_PREFER_SYSTEM_PROTOBUF=OFF -DBLOATY_PREFER_SYSTEM_RE2=OFF \
        -DBLOATY_PREFER_SYSTEM_ZLIB=OFF -DBLOATY_PREFER_SYSTEM_ZSTD=OFF
    {{ quote(just_executable()) }} --justfile {{ quote(justfile()) }} _bloaty-compile
    echo "$rev" > "$dir/rev"
    "$dir/build/bloaty" --version

# Compile configured bloaty with bounded jobs, inside a memory-capped systemd scope where one is available
_bloaty-compile:
    #!/usr/bin/env bash
    set -euo pipefail
    jobs={{ quote(bloaty_jobs) }}
    if [ -z "$jobs" ]; then
        jobs={{ num_cpus() }}
        if [ -r /proc/meminfo ]; then
            free_kib=$(awk '/^MemAvailable:/ { print $2 }' /proc/meminfo)
            # Inside a container MemAvailable is the host's, so the container's limit bounds it too
            if [ -r /sys/fs/cgroup/memory.max ] && [ "$(cat /sys/fs/cgroup/memory.max)" != max ]; then
                limit_kib=$(( $(cat /sys/fs/cgroup/memory.max) / 1024 ))
                free_kib=$(( limit_kib < free_kib ? limit_kib : free_kib ))
            fi
            free_gib=$(( free_kib / 1048576 ))
            jobs=$(( free_gib < jobs ? free_gib : jobs ))
        fi
        jobs=$(( jobs < 1 ? 1 : jobs ))
    fi
    build=(cmake --build {{ quote(bloaty_dir / "build") }} --target bloaty --parallel "$jobs")
    if systemd-run --user --scope -q true 2>/dev/null; then
        echo "Compiling bloaty with $jobs jobs, capped at {{ bloaty_memory }} of memory"
        build=(systemd-run --user --scope -q -p MemoryMax={{ quote(bloaty_memory) }} -p MemorySwapMax=0 -- "${build[@]}")
    else
        echo "Compiling bloaty with $jobs jobs. There's no systemd user session to cap its memory."
    fi
    "${build[@]}" || {
        echo "bloaty failed to compile. If the compiler was killed, lower BLOATY_JOBS or raise BLOATY_MEMORY." >&2
        exit 1
    }
