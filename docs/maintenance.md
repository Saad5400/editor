# Maintenance and releases

For whoever looks after the repository: what to keep true, how to cut a release, and how the
docs site is built and published.

## Keep these true

| When you change | Also update |
| --- | --- |
| a command or question (name, arguments) | its doc comment above the constant; regenerate [Commands](commands.md): `cargo run -q -p ed-product-clm --example commands > docs/commands.md` |
| the shell's public surface (`mount` options, view methods, element attributes, events) | [JavaScript API](api.md) |
| a CSS variable | [Theming](theming.md) |
| an `editor-cli` verb or flag | [editor-cli](cli.md) |
| an HTTP endpoint or server flag | [Collaboration](collaboration.md) |
| a decision (a rule, a format, a layer) | a new ADR in `docs/adr/NNNN-title.md`: what was decided, the test that enforces it, what is not built yet. ADRs are history: add, do not rewrite |
| a crate or dependency | `LAYERS` in `tools/xtask/src/main.rs`, in the same commit |

`docs/archive/` holds the old work logs (status, backlog, parity audit). They are no longer
updated; open work is listed in each ADR's "Not built yet" section.

## Versions and compatibility

The project is before 1.0 and every crate is `0.0.0` with `publish = false`. Until a first
release, treat these as the public surface that needs care when changed:

- the snapshot byte format (stored documents must keep opening);
- command and question names and their arguments;
- the HTTP API's `/v1/` paths and the pass format (`v1`, `v2:<epoch>`);
- the `editor-cli` verbs, flags and exit codes;
- the `mount` options, `<ed-editor>` attributes and events, and the view methods in the API page.

A change that breaks one of them gets a line in the release notes saying how to move.

## Cutting a release

There is no release automation yet. By hand:

1. `cargo xtask all` passes (the gate, PDF and Word checks, three browsers, sync).
2. Write the release notes: what changed for embedders, for plugin authors, for operators.
3. Tag: `git tag -a vX.Y.Z -m "…"` and push the tag.
4. Build the artefacts: `cargo xtask web` (the shell and engine), the server and `editor-cli`
   release binaries (`--target x86_64-unknown-linux-musl`), the Docker image from `Dockerfile`.
5. Create a GitHub release from the tag with the notes and the binaries, and the `shell/`
   folder as a zip.

Planned (not built): an npm package of `shell/` and the engine, crates.io packages for `ed-api`
and the plugins, a `cargo xtask release`.

## The docs site

The site is [mdBook](https://rust-lang.github.io/mdBook/) over `docs/`, in two books: Arabic from
`docs/ar/` at the root, and English from `docs/` under `en/`. Every guide page has both; a change to
one is made to the other in the same commit. The decision records are English only. Plus the playground and
examples from `site/`, plus a built copy of the editor. One command builds all of it:

```bash
cargo install mdbook --version 0.5.4 --locked   # once; the version pages.yml uses
cargo xtask site                       # → target/site
python3 -m http.server -d target/site 8000
```

`cargo xtask site`:

1. builds the engine and spell checker (`cargo xtask web`), and runs `wasm-opt -Oz` on them when
   `wasm-opt` is installed (about 20 % smaller);
2. builds the Arabic book from `docs/ar/` with `site/book.toml`, then the English one from `docs/`
   with `site/book-en.toml` (adding every ADR to its contents) into `en/`; both share the look in
   `site/theme/`;
3. copies `site/playground/`, `site/examples/`, the shell, the fonts and the dictionaries, each
   with its licence file, next to the book.

Everything in `target/site` uses relative links, so it works at any path: the site root, a
sub-path such as `/editor/`, or a local folder.

### Deploy the docs

Publishing is automatic: `.github/workflows/pages.yml` builds the site on every push to `main`
(and on demand from the Actions tab) and deploys it to GitHub Pages at
<https://saad5400.github.io/editor/>. One-time setup: in the repository's **Settings → Pages**,
set **Source** to **GitHub Actions**.

To host it anywhere else, serve `target/site` as static files. Make sure `.wasm` is served as
`application/wasm`, and turn on gzip or brotli: the engine shrinks from about 4 MB to 1.4 MB.

### Pages, sizes and licences

- The site ships three OFL fonts from `fixtures/fonts/` (with their `*-OFL.txt`) and the
  dictionaries from `dictionaries/` (with `ar-COPYING.txt`, `ar-AUTHORS.txt`,
  `en_US-README.txt`). Keep the licence files next to anything you add.
- The playground loads spell checking (about 8 MB) only when the user ticks it.
- A new doc page goes in `docs/` and in `docs/SUMMARY.md`. A new example goes in
  `site/examples/` and in `docs/examples.md`.
