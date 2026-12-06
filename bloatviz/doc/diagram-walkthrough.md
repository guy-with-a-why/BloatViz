# Walkthrough: Creating a Visualisation of BloatViz with BloatViz

To show off some of the command line options of BloatViz let's try and create a visualisation of the actual release binary itself!

These commands run the Docker build's output in `out/`, so set `BLOATY_PATH=out/bloaty` first.

To begin lets just run the tool on the binary, with a command like:

```bash
$ ./out/bloatviz out/bloatviz bloatviz-1.svg
```

This will read in the binary at `out/bloatviz` and generate an svg diagram at `bloatviz-1.svg`. The output we get looks like this:

 ![Initial output of BloatViz - Not too pretty...](https://github.com/CoreTechSecurity/BloatViz/blob/main/bloatviz/doc/images/stage-1.svg " =685x617")
 
 Well it's not that pretty to look at, and also has surprisingly little detail with only the sections being described (probably because the docker built binary is stripped!)

## Adding Symbol Information

First lets add in more symbol information with the debug symbols. The `--debug-file` or `-f` switch allows us to enter a path to the debug information of the binary. We can also set the data source which `bloaty` uses with `--source` or `-d`.

```bash
$ ./out/bloatviz --debug-file=out/bloatviz.debuginfo --source=shortsymbols out/bloatviz bloatviz-2.svg
```

The `shortsymbols` option corresponds to the [short demangle mode](https://raw.githubusercontent.com/coretechsecurity/bloatviz/refs/heads/main/bloatviz/doc/https://github.com/google/bloaty/blob/main/doc/using.md#data-sources) for `bloaty` which can be handy because it groups all generic template instantiations together, regardless of their parameters.

 ![Debug output of BloatViz - More to work with but still not very pretty](https://github.com/CoreTechSecurity/BloatViz/blob/main/bloatviz/doc/images/stage-2.svg " =685x617")

Now we have much more output to work with! Although the diagram is much more of a jumbled mess than before!

## Organising by Namespace

To fix this we need to structure the symbols by namespaces. We can use the `--split-on` or `-n` switches to do this. Typically for C we'd want `-n=_`, for C++/Rust we'd use `-n=::`. You can specify multiple options here and they'll be split in the order of the arguments. e.g. `-n=:: -n=:` splits first by `::` and then by `:`.

```bash
 ./out/bloatviz --split-on=:: --split-on=_ --debug-file=out/bloatviz.debuginfo --source=shortsymbols ./out/bloatviz bloatviz-3.svg
```

Since `bloatviz` uses a mix of C/C++ and Rust, lets use `::` and then `_` for our namespacing.

 ![Namespaced output of BloatViz - More organised but still very noisy!](https://github.com/CoreTechSecurity/BloatViz/blob/main/bloatviz/doc/images/stage-3.svg " =685x617")
 
 This has definitely organised our output much better! Although the colouring is still random, and there's lots of noise from things from perhaps we don't want to look at?

## Filtering the Output

We can filter the output to the namespaces of interest using the `--namespace` or `-N` switch to specifically include certain namespace(s), in addition we can exclude any using the `--exclude` or `-X` switch. Each one matches whole namespaces, and a trailing `*` matches a prefix instead, so `-N "_*"` keeps every name that starts with an underscore.

```bash
./out/bloatviz \
  -N google -N bloaty -N std -N core -N re2 -N absl -N bloatviz -N "_*" -N insn \
  --split-on=:: --split-on=_ \
  --debug-file=out/bloatviz.debuginfo \
  --source=shortsymbols ./out/bloatviz bloatviz-4.svg
```

Here I've just listed out a few interesting namespaces to look at, note that the `-X` option overrides the `-N` option, so we can exclude nested namespaces of included ones as well.

 ![Filtered BloatViz Output - More interesting, but not that visually pleasing still!](https://github.com/CoreTechSecurity/BloatViz/blob/main/bloatviz/doc/images/stage-4.svg " =685x617")
 
 Now we can look more in detail at some of the more interesting namespaces. Although the diagram is still a jumble of random colours, we could perhaps make it more visually pleasing to look at.

## Colouring the Output

We can make the output diagram more visually appealing by colouring it! There are 3 colouring options in BloatViz:

* `--theme` or `-t` — Controls the actual colours used
* `--color-by` or `-c` — Controls how to colour each node
* `--map-colors` — Controls how to distribute the values across the theme gradient

```bash
$ ./out/bloatviz \
  --theme=red-yellow-blue \
  --color-by=characters \
  --map-colors=sqrt \
  -N google -N bloaty -N std -N core -N re2 -N absl -N bloatviz -N "_*" \
  --split-on=:: --split-on=_ \
  --debug-file=out/bloatviz.debuginfo \
  --source=shortsymbols \
  ./out/bloatviz bloatviz-5.svg
```

There are many options for the theme, colour by and colour map, see the help output for full details. The `red-yellow-blue mode` is hopefully self explanatory, the `characters` mode colours by the length of the symbol name, and the `sqrt` mapping rescales the gradient to the range of values and then square roots the values. 

![Coloured output of BloatViz](https://github.com/CoreTechSecurity/BloatViz/blob/main/bloatviz/doc/images/stage-5.svg " =856x770")

## Naming the Diagram

We can customise the name of the diagram put at the top with the `--name` option, remove it completely with `--no-name`. The default option is `--auto-name` which generates based on the name of the binary.

```bash
$ ./out/bloatviz \
  --name='BloatViz: Run on itself (meta!)' \
  --theme=red-yellow-blue \
  --color-by=characters \
  --map-colors=sqrt \
  -N google -N bloaty -N std -N core -N re2 -N absl -N bloatviz -N "_*" \
  --split-on=:: --split-on=_ \
  --debug-file=out/bloatviz.debuginfo \
  --source=shortsymbols \
  ./out/bloatviz bloatviz-5.svg
```

 ![](https://github.com/CoreTechSecurity/BloatViz/blob/main/bloatviz/doc/images/stage-6.svg " =813x732")

and there we it, our final diagram! Of course there are plenty of other options for all the configuration switches, so feel free to experiment with what works best for you.

## Additional Command Line Options

You might find the following helpful:

* `--help` Print help information, use it twice for full argument descriptions.
* `--bloaty-path` path to a `bloaty` executable
* `--dump` dump the raw `bloaty` output to a given file
* `--max-depth` filter out nodes more than this deep in the tree
* `--size-by` How to size the nodes in the diagram
