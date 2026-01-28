
**BloatViz: A Size Visualiser for Binaries**

BloatViz helps you understand *what actually takes up space* in your binaries by turning symbol size data into **interactive, zoomable SVG visualisations**.

It builds on the excellent output of [bloaty](https://github.com/google/bloaty), adding **namespace awareness**, hierarchical grouping, and a much more intuitive visual representation than spreadsheet-style symbol dumps.

## ✨ Why BloatViz?

Bloaty provides accurate per-symbol size data, but:

* It has no notion of namespaces or hierarchy
* Large symbol tables are difficult to interpret in tabular form

BloatViz parses Bloaty’s output and produces **interactive treemaps** that make it easy to:

* Identify size hotspots
* Explore namespace structure
* Focus optimization efforts where they matter most

## 📸 Showcase

<img src="https://github.com/CoreTechSecurity/BloatViz/blob/main/bloatviz/doc/images/bloatviz.png" height="500px" alt="Example treemap showing BloatViz output" />

> Note: This example is not interactive when rendered in Markdown: see [the source svg](https://github.com/CoreTechSecurity/BloatViz/blob/main/bloatviz/doc/images/bloatviz.svg) for a more accurate interactive representation (you may have to download the file locally).

## 🚀 Features

* **Interactive SVG output**
  * Zoom into namespaces by clicking
  * Hover for detailed symbol information
  * Regex-based search and highlighting

* **Highly customizable visuals**
  * 38 colour gradient themes
  * 7 colouring strategies:
    * random
    * total size
    * vmsize
    * filesize
    * depth
    * character count
    * special character count
  * 5 colour mapping modes:
    * no mapping
    * linear
    * uniform
    * square
    * sqrt

* **Flexible namespace handling**

  * Custom split characters (`::`, `_`, `/`, etc.)
  * Ordered multi-level splitting
  * Include or exclude specific namespaces
  * Depth limits to reduce noise

* **Full integration with Bloaty**

  * Supports all major Bloaty sources:
    * sections
    * segments
    * raw symbols
    * short demangled symbols
    * full demangled symbols
  * Optional static linking of Bloaty (no external dependency)

## 📦 Requirements

* Rust toolchain (via [rustup](https://rustup.rs/))
* *If building with the default `static` feature;* A C++ compiler (⚠️ **clang** preferred, see [known issues](#-known-issues)) 
* *If built without the `static` feature;* `bloaty` binary available in `PATH`
   * or see the [usage](#-command-line-usage) section*

## 🧰 Command-Line Usage

```sh
bloatviz [OPTIONS...] BINARY [OUT_FILE]
```

Run `bloatviz --help` for a summary, or `bloatviz --help --help` for detailed documentation.

### Bloaty Options

* `--bloaty-path=PATH` - Specify a path to the bloaty executable (**Default:** internal, if built with the `static` feature).
* `--source=SOURCE` - Specify the information source type.
* `--dump=FILE` - Dump `bloaty` raw output to a file.
* `--debug-file=FILE` - Separate file containing debug information for the binary.

### Style Options

* `--theme=THEME` - Set the colour theme of the generated svg (**Default:** `huebow`).
* `--map-colors=MAP` - Specify a colour mapper (**Default:** `none`).
* `--color-by=METHOD` - Change the coloring method (**Default**: `random`).
* `--no-name` - Do not include a diagram name.
* `--auto-name` - (**Default**) Set a diagram name based on the binary name.
* `--name=NAME` - Set a custom diagram name.

### Namespace Options

* `--size-by=SORT` - Change how nodes are sized (**Default**: `totalsize`).
* `--split-on=SEP` (`-n`) - How to split namespaces from symbols (**Default**: no namespace splitting), supports multiple e.g. `-n=:: -n=_` to split first by `::` and then by `_`.
* `--max-depth=NUM` - Ignore symbols deeper than this.
* `--namespace=NS` (`-N`) - Include only listed namespaces.
* `--exclude=NS` (`-X`) - Ignore specific namespaces.

## 🔧 Building and Installation

### Build dependencies

First ensure that you have installed Rust with [`rustup`](https://rustup.rs/).

By default, BloatViz statically links Bloaty. This requires the ability to build the Bloaty project. To build without the `static` feature pass the `--no-default-features` flag to cargo.  

##### Linux (Ubuntu 22.04)

```sh
sudo apt install libclang-dev cmake pkg-config zlib1g-dev libcapstone-dev
```

##### macOS

```sh
mise use cmake@3.31.10
brew install capstone pkgconf zlib
```

Ensure Xcode command-line tools are installed.

##### Compilation

A C++ compiler is required.

⚠️ **clang is strongly recommended** (see [Known Issues](#known-issues)).

---

### Install directly from GitHub with `cargo`

The easiest way to build and install BloatViz is through `cargo` directly:

```sh
cargo install --git https://github.com/CoreTechSecurity/BloatViz.git
```

This installs `bloatviz` directly into your `$PATH`.

---

### Install from local source

This project has primarily been tested against `x86_64-unknown-linux-gnu`. Other platforms may require extra steps to build.

If you would like to build fully locally, then first clone the repository with submodules:

```sh
git clone https://github.com/CoreTechSecurity/BloatViz.git --recursive
```

Or, if you've already cloned the repository, initialise after cloning:

```sh
git submodule update --init --recursive
```

#### ***Build with `cargo`***

Build and run the executable:

```sh
cargo run [--release] -- [ARGS...]
```

Install the executable (an optional step):
```sh
cargo install --path bloatviz
```

#### ***Build with `docker`***

```sh
docker build . -o out
```

This produces:

* The stripped executable
* A separate debug info file

## ⚠️ Known Issues

* **Using `g++` may produce invalid debug information**
  This can cause Bloaty to fail with:

  > `Overflow in vm range`

* This issue appears most often when the `static` feature is enabled.

* **Solution:** build with `clang` (used by the Docker build by default).

## 🧪 Examples: Visualizing BloatViz with BloatViz

> ℹ️ SVGs are not interactive in GitHub previews.
> Download and open them locally in a browser.

BloatViz SVGs support:
* Hover tooltips (symbol name, type, file size, VM size)
* Click-to-zoom navigation
* Reset zoom button (top-left)
* Regex search & highlighting (top-right)

To demonstrate BloatViz itself, we've generated the following example:

```sh
./out/bloatviz \
  --name='BloatViz: Run on itself (meta!)' \
  --theme=red-yellow-blue \
  --color-by=characters \
  --map-colors=sqrt \
  -N google -N bloaty -N std -N core -N re2 -N absl -N bloatviz -N "_" -N "[section" \
  --split-on=:: \
  --split-on=_ \
  --debug-file=out/bloatviz.debuginfo \
  --source=shortsymbols \
  out/bloatviz \
  bloatviz.svg
```

<img src="https://github.com/CoreTechSecurity/BloatViz/blob/main/bloatviz/doc/images/bloatviz.svg" height="500px" alt="Example SVG generated by BloatViz" />

***Note: macOS uses different stripping and debug symbols; the above can be achieved using `dsymutil` to generate the debug information and using the generated `.dSYM DWARF` file as the source of the binary debug information.***

## 📜 Attribution

BloatViz builds upon the following open-source projects:

* [Bloaty McBloatface](https://github.com/google/bloaty) — Binary size analysis
* [flamegraph-rs](https://github.com/flamegraph-rs/flamegraph) and [inferno](https://github.com/jonhoo/inferno) — SVG inspiration
* [`treemap`](https://crates.io/crates/treemap) (modified) — Visualisation layout
