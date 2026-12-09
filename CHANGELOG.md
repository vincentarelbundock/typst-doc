# Changelog

All notable changes to typst-doc are recorded here. The format follows
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and the project
follows [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## 0.0.5

### Fixed

- **Typst modules re-exported by name.** When an entry point imports a name
  that stands for a module rather than a binding (`#import "api.typ": grids`,
  where `api.typ` wrote `#import "grid/api.typ" as grids`), everything in that
  module is documented as `grids.name`. Before, the name was dropped and the
  module's contents left out. Plain re-exports, wildcards and `as` renames
  are followed on the way to the module.
- **One name per Typst binding.** A binding reachable by several paths (a
  module the package also imports for its own use, deeper down) is documented
  under the shortest one, whatever order the imports come in.

## 0.0.4

### Added

- **Python re-exports through `__all__`.** A name listed in an
  `__init__.py`'s literal `__all__` and imported from a submodule, private or
  not, is documented under the package's name (`mypkg.fit` rather than
  `mypkg._impl.fit`), methods included; listed names with no documented
  definition are skipped with a warning.

### Fixed

- **R method usage.** `\method{generic}{class}(args)`, `\S3method` and
  `\S4method` entries in `\usage` are shown as R shows them: a comment naming
  the class or signature, then the call as a user writes it (`print(x, ...)`,
  `x %*% y`, `x[i, j]`, `names(x) <- value`), instead of the generic and class
  run together (`printfoo(x, ...)`).
- **Inline code containing backticks.** Code such as `` `log(z)` <- ... `` is
  written with a fence of at least three backticks, padded with a space, so
  that Typst neither closes it early nor reads its first word as a language
  tag. It was invalid Typst before.

## 0.0.3

### Changed

- **`--output` writes only the manual.** A run no longer leaves
  `template-default.typ` and `example-data.typ` beside the topic files, so the
  output directory holds one file per entry plus `index.typ` and nothing that
  a later run will overwrite. The default template is now written only when
  `--template-starter` asks for it, and a complete example data block lives on
  the website instead of being emitted.

### Added

- **`--template-starter`.** Writes the default template to
  `template-default.typ` in the output directory, as a starting point for
  `--template`.

### Removed

- **`example-data.typ`.** The website carries a full data block, filled in
  with every field a topic can have, which is the same thing without a
  generated file to keep out of the way.

## 0.0.2

### Added

- **Every generated document is now data plus a template.** An entry binds its
  content to a fixed set of `doc-` variables (`doc-title`, `doc-params`,
  `doc-sections`, and the rest, each defined for every topic and empty where
  the topic has nothing), and a template below renders them. The template is
  inlined, not imported, so an entry still compiles on its own.
- **`--template FILE` replaces the rendering half.** With `--output`,
  `template-default.typ` and `example-data.typ` are written beside the manual;
  concatenated, they are a working document to preview a template against.
  Passing `template-default.typ` back reproduces the default output exactly.

### Removed

- **`--params`.** Table-versus-terms is now a few lines in a template, which is
  where every other styling decision lives too. This was the whole point of the
  change: presentation options belong in Typst, not in the CLI.

## 0.0.1

First release. Reads documentation from four sources and writes Typst markup:
R documentation (`.Rd`), Python modules and packages, Typst source documented
with `///` comments, and Unix manual pages written in man(7) or mdoc(7).

- **Output shape follows the output target.** Without `--output`, every entry
  is joined into one document on standard output. With it, each entry becomes
  its own `<topic>.typ` in that directory, alongside an `index.typ` that
  outlines and includes them all.
- **Directories are read the way each format nests**, descending into
  subdirectories in name order and skipping dot-prefixed entries. Python
  topics are named under the packages above them, so `fit` in `mypkg/core.py`
  is `mypkg.core.fit`.
- **Cross-references resolve from where they are written.** A link, an alias,
  or an author-written `@name` becomes a real link to the entry it names,
  preferring the nearest definition when a name is shared. A target the run
  does not define is left alone and reported.
- **A Typst package is read through its entry point.** `typst.toml` names it,
  and it names the API: each definition is documented under the path a user
  imports it by (`image`, `layout.image`), and what it does not export is
  treated as internal.
- **Every generated document parses as Typst**, checked in CI over a fixture
  corpus by `cargo run --example validate`.
