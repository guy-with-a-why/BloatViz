# BloatViz

BloatViz runs [bloaty](https://github.com/google/bloaty) on a binary and draws its symbols as an interactive treemap SVG. This fork explores ways to improve it.

The workspace has two crates:

- `bloatviz`: the CLI and library.
- `bloaty`: the `bloatviz_bloaty` crate, a typed wrapper that runs bloaty as a subprocess.

This file is for contributors and the agents they work with. Read it before your first change.

## Commands

```sh
mise install          # pinned tools; activated mise also sets BLOATY_PATH
just bloaty           # build the pinned bloaty
cargo test -p bloatviz <module::tests::name>
```

Every pull request passes this gate. Run it before you push, and run clippy, tests and docs again with `--no-default-features`.

```sh
cargo fmt --all --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --locked
RUSTDOCFLAGS='-D warnings' cargo doc --workspace --no-deps --locked
cargo deny --locked check
cargo llvm-cov --workspace --locked --fail-under-lines 80
```

- Never compile bloaty outside `just bloaty`. Unbounded parallel C++ builds freeze the host. The recipe caps jobs and memory with `BLOATY_JOBS` and `BLOATY_MEMORY`.
- Tests don't need bloaty, but running the tool does. Pass an output path under `target/`, or the SVG lands in the current directory.
- Coverage needs `rustup component add llvm-tools-preview` and `cargo install cargo-llvm-cov --locked`. Raise the line floor when coverage rises, never lower it. Add `--html` to see which lines miss.
- `BV_ERROR=1` prints the full error chain.
- After touching a workflow, run `actionlint` and `zizmor`.

## Architecture

`Args::run` in `bloatviz/src/cli.rs` drives the pipeline: extract (bloaty to TSV rows), generate (split names on `--split-on` into a namespace tree), colour, treemap layout, SVG.

- `generate.rs` writes `x-sv-*` attributes that `bloatviz/include/script.js` reads. Change both together.
- Tree nodes borrow `&str` from bloaty's output, which must outlive the generator.

## Docs and comments

- `README.md` and `bloatviz/doc/*.md` compile into rustdoc. Use absolute URLs only, and tag every code fence with a non-Rust language such as `sh` so it doesn't run as a doctest.
- `bloatviz/doc/arg-reference.md` is maintained by hand. Update it with `cli/arg_help.rs`.
- Every public item has a doc comment.
- A code comment says only what the code can't. History and rejected alternatives go in the pull request.

## Commits and pull requests

- Commits follow Conventional Commits, scoped by crate (`bloatviz`, `bloaty`) or area (`ci`, `docker`). One line each, one concern each.
- Dependencies, package metadata and lints live under `[workspace.*]`. Requirements are caret, and `Cargo.lock` is committed.
- Issues and pull requests live on [guy-with-a-why/BloatViz](https://github.com/guy-with-a-why/BloatViz), never upstream.
- A pull request addresses one concern in at most 400 lines. Split larger work into stacked pull requests on branches named `<issue>-<part>-<slug>`.
- No drive-by refactors, formatting sweeps or dependency bumps.
- Each review comment gets a reply naming the commit that addresses it.

## Using AI

AI speeds up work on this fork and helps explore what the tool could do. It doesn't lower the bar a change has to clear.

You own what you submit:

- Understand every line before you commit it. If you can't explain a line, rewrite it or remove it.
- Defend the change in review in your own words. "The model wrote it" is no answer.
- Run the gate yourself and read the result. An agent reporting a pass is no evidence.
- Back claims with evidence. A bug fix comes with a test that fails without it, and a size or speed claim with a measurement.
- Code from elsewhere, found or generated, needs a licence compatible with Apache-2.0. Say where it came from.

AI helps with finding your way around the code, drafting code, tests and docs, review passes and trying ideas on a branch.

Keep these to people:

- Decisions that are hard to reverse. Make them yourself and record the reasoning in the pull request.
- Review conversations. An agent may draft comments, but a person approves each one before it's posted and answers questions in their own words.
- Secrets and private data. Never put them in a prompt.

Agents working here:

- Push, open pull requests and post comments only on the contributor's go-ahead. Never merge.
- Keep to the task, and ask when a requirement is unclear.

Credit AI wherever it was used:

- A commit ends with a `Co-Authored-By: Claude <model> <noreply@anthropic.com>` trailer for each model that wrote it.
- A pull request description has one line naming the model and effort, such as `AI was used: Claude Opus 5.5 at high effort.` Name each if more than one worked on it.
- Model and effort change between sessions. Take them from the session that did the work, never from an earlier commit or pull request.
- No "Generated with" footer.
