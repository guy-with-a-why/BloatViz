# BloatViz

BloatViz shows what takes up space in a binary. It runs [bloaty](https://github.com/google/bloaty), groups the symbols it reports into namespaces and draws them as an interactive treemap in one SVG.

<img src="https://raw.githubusercontent.com/guy-with-a-why/BloatViz/main/bloatviz/doc/images/bloatviz.png" height="500" alt="Treemap of BloatViz's own binary, grouped by namespace" />

Open the [SVG](https://github.com/guy-with-a-why/BloatViz/blob/main/bloatviz/doc/images/bloatviz.svg) in a browser to use it. Click a box to zoom in, hover for its sizes and press Ctrl+F to search with a regex. GitHub's preview is static.

## Install

BloatViz needs Rust and a recent `bloaty`. Packaged bloaty is v1.1 from 2020, which can't demangle Rust v0 names, so build it from source.

```sh
git clone https://github.com/guy-with-a-why/BloatViz.git
cd BloatViz
mise install
just bloaty
cargo install --locked --path bloatviz
```

[mise](https://mise.jdx.dev/) installs the CMake and [just](https://just.systems/) versions pinned in `mise.toml`. The steps assume mise is [activated](https://mise.jdx.dev/getting-started.html#activate-mise) in your shell, which puts `just` on your `PATH` and points `BLOATY_PATH` at the built bloaty inside the repository. `just bloaty` builds a pinned bloaty commit into `target/bloaty/build/bloaty`, which needs git and a C++ compiler. It runs one compile job per CPU and, on Linux, no more than one per GiB of free memory. Under a systemd user session it also caps the compile at 60% of RAM. `BLOATY_JOBS` and `BLOATY_MEMORY` override these. Outside the repository, set `BLOATY_PATH`, pass `--bloaty-path` or put `bloaty` on your `PATH`.

`docker build . -o out` builds both instead and writes `bloatviz`, its debug info and `bloaty` to `out/`.

## Usage

```sh
bloatviz --source=shortsymbols --split-on=:: target/release/myapp
```

This writes `myapp.svg` to the current directory. The options most binaries need:

- `--source` picks what bloaty reports. `shortsymbols` groups C++ template instances. Symbol sources need debug info, so pass `--debug-file` for a stripped binary. `symbols`, `shortsymbols` and `fullsymbols` drop the hashes of legacy Rust names, decode their escapes and merge instances that only differ by hash.
- `--split-on` splits names into namespaces. Use `::` for Rust and C++. Repeat it to split further.
- `-N` and `-X` keep or drop namespaces by whole segments. End one with `*` to match a prefix, as in `-N '[section*'`.
- `--size-by`, `--color-by`, `--theme` and `--map-colors` change how boxes are sized and coloured.

`bloatviz --help --help` and the [argument reference](https://github.com/guy-with-a-why/BloatViz/blob/main/bloatviz/doc/arg-reference.md) cover every option. The [walkthrough](https://github.com/guy-with-a-why/BloatViz/blob/main/bloatviz/doc/diagram-walkthrough.md) builds a full diagram step by step.

BloatViz is tested mainly on `x86_64-unknown-linux-gnu`. On macOS, generate debug info with `dsymutil` and pass the `.dSYM` with `--debug-file`.

## Audit

`--audit` prints a Markdown report of the binary's exploit mitigations instead of drawing it. Pass an output path to save it.

```sh
bloatviz --audit target/release/myapp
```

It checks position-independent code, RELRO, a non-executable stack, writable and executable segments, text relocations, RPATH and RUNPATH, the stack protector, `_FORTIFY_SOURCE` and control-flow protection: CET on x86-64, BTI and PAC on AArch64. Each gap comes with a fix, with Rust flags when the binary is Rust. The linker turns CET or BTI off for the whole binary when one object lacks it, so the report names the compile units with the most functions that don't start with a landing pad. It reads 64-bit ELF only.

## Contributing

Read [AGENTS.md](https://github.com/guy-with-a-why/BloatViz/blob/main/AGENTS.md) before your first change. It covers the commands, the conventions and how to use AI here.

## Licence

Apache 2.0. See [LICENSE](https://github.com/guy-with-a-why/BloatViz/blob/main/LICENSE) and [NOTICE](https://github.com/guy-with-a-why/BloatViz/blob/main/NOTICE).

BloatViz builds on [bloaty](https://github.com/google/bloaty), SVG work from [flamegraph-rs](https://github.com/flamegraph-rs/flamegraph) and [inferno](https://github.com/jonhoo/inferno) and the layout from [treemap-rs](https://github.com/bacongobbler/treemap-rs).
