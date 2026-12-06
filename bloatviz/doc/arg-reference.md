# Full Command Line Argument Reference

In addition the following environment variables can be used by the program:

* `BV_ERROR` — Set `BV_ERROR=1` to receive more output on an error in `bloaty` 
* `BLOATY_PATH` — Overrides the path to the `bloaty` executable to use

## Bloaty Options

* `-b`, `--bloaty-path=PATH` — Specify a path to the bloaty executable. If not specified, `BLOATY_PATH` is used, then `bloaty` from your `PATH`.
* `-d`, `--source=SOURCE` — Set the information source. For the information on what each source means, check the [Bloaty docs](https://github.com/google/bloaty/blob/main/doc/using.md#data-sources.). \nAvailable Sources: (\* - Denotes requirement of debug symbols)
  * `armembers`
  * `compileunits` (\*)
  * `inlines` (\*)
  * `sections`
  * `segments`
  * `symbols` (\*)
  * `rawsymbols` (\*)
  * `shortsymbols` (\*)
  * `fullsymbols` (\*) — **Default**

  `symbols`, `shortsymbols` and `fullsymbols` read legacy Rust names: the hash goes, the escapes are decoded and instances that only differ by hash become one item.
* `--dump=FILE` — Dump Bloaty's raw output to a file
* `-f`, `--debug-file=FILE` — Where to find symbol information. Useful for debugging stripped binaries, with `BINARY` as the stripped binary you can specify `--debug-file=<path to unstripped binary>` in addition to use the symbol information. See the available sources above for which data requires this information.

## Style Options

* `-t`, `--theme=THEME` — Set the colour theme of the generated SVG. \nAvailable Themes:
  * `huebow` — **Default**
  * ```txt
    huebow                turbo
    viridis               inferno
    magma                 plasma
    cividis               warm
    cool                  cube-helix
    blue-green            blue-purple
    green-blue            orange-red
    purple-blue           purple-red
    red-purple            yellow-green-blue
    yellow-green          yellow-orange-brown
    yellow-orange-red     blues
    greens                greys
    oranges               purples
    reds                  brown-green
    purple-green          pink-green
    purple-orange         red-blue
    red-grey              red-yellow-blue
    red-yellow-green      spectral
    rainbow               sinebow
    ```
  * Append `-reversed` or `-rev` to the name to reverse the gradient direction
* `--map-colors=MAP` — Colour mappers define how nodes get mapped to a position on the colour gradient. Different mapping modes highlight different patterns in the data, so are useful under differing circumstances.
  * `none` — Performs no mapping
  * `rescale` — **Default** — Linearly rescales values such that the lowest value has the lowest colour in the gradient and the highest value has the highest colour.
  * `uniform` — Non-linearly remaps colors so that all differences between consecutive values are the same.
  * `square` — Performs a rescale (as above), then squares each value. This has the effect of increasing the contrast for the high values while decreasing it for the low ones.
  * `sqrt` — Performs a rescale (as above), then square roots each value. This has the opposite effect as squaring.
* `-c`, `--color-by=METHOD` — Change colouring method. This controls how a node is assigned a value, before the colour mapper is applied.
  * `random` — **Default** — Nodes are assigned uniform non-repeated random values from a set seed
  * `depth` — How deep in the tree a node is (count of parent namespaces)
  * `characters` — Number of characters in a symbol name
  * `special-characters` — Number of special characters in the node's name. ASCII punctuation, ASCII digits and all control characters are considered "special" characters
  * `vmsize` — Total VM size of the node and all its children
  * `filesize` — Total filesize of the node and all its children
  * `totalsize` — Total (VM + file) size of the node and all it's children
* `--no-name` — Do not include the diagram name
* `--auto-name` — Automatically include a name based on the target binary (**Default**)
* `--name=NAME` — Set a custom name value

## Namespace Options

* `-s`, `--size-by=SORT` — Change how nodes are sized
  * `totalsize` — **Default** — Total (VM + file) size of the node and its children
  * `vmsize` — Total VM size of the node and its children
  * `filesize` — Total filesize of the node and its children
* `-n`, `--split-on=SEP` — What to treat as a separator between namespaces. This can be repeated, where namespace splits are done in argument order. A separator inside `<…>` or right before generic arguments doesn't split, so `<Vec::<u8> as Debug>::fmt` splits on `::` into `<Vec::<u8> as Debug>` and `fmt`. A name whose brackets don't balance, such as `operator<`, splits on every separator. Typical values for different languages:
  * C symbols: project specific but `_` is frequently used
  * C++/Rust symbols: Typically `::`
  * Rust compileunits: `/`
  * By **default** no namespacing will occur, this will lead to a less readable flat format. 
* `-m`, `--max-depth=NUM` — Ignore symbols deeper than this
* `-N`, `--namespace=NS` — Include only listed namespaces. 
* `-X`, `--exclude=NS` — Ignore specific namespaces
* Both `--namespace` and `--exclude` can be specified multiple times. `NS` is split on `--split-on` and matches the names that begin with those whole segments, so `std` doesn't match `stdio_init`. An `NS` ending in `*` matches the names that start with the text before it. If `--namespace` is specified at least once, then only explicitly included namespaces will be searched. Exclusions take priority over inclusions, so any explicitly excluded namespace will not be included, even if their parents or children have been explicitly included.

## Audit

* `--audit` — Print a Markdown report of the binary's exploit mitigations instead of drawing it: position-independent code, RELRO, a non-executable stack, writable and executable segments, text relocations, RPATH and RUNPATH, the stack protector, `_FORTIFY_SOURCE` and control-flow protection (CET on x86-64, BTI and PAC on AArch64). Each gap gets a recommendation. When control-flow protection is off, the report lists the compile units with the most functions that don't start with a landing pad, from bloaty's `compileunits` and `rawsymbols` sources. Reads 64-bit ELF only.

## Positional Arguments

* `BINARY` — Binary to inspect
* `<OUT FILE>` — Where to save output diagram to. **By default** this is `<BINARY>.svg` or `out.svg` if target's name could not be determined. With `--audit`, this saves the report, which goes to standard output by default.

## Help

* `-h`, `--help` Prints help information. Pass twice for full descriptions.
