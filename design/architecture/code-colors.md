# Colors of the code
- Status: applied

A diff has [the colors of GitHub](../feature/file-diff.md#colors-of-the-code). `syntax.rs`, in the core, gives
a kind to each word, and `code_colors.rs` gives the color of a kind, from the palette `@primer/primitives` of
GitHub.

- `syntect` finds the words, with the grammars of `bat` from `two-face`: syntect alone does not have Kotlin,
  Dart, TOML and TypeScript. Not tree-sitter: it is more precise, but each language is a library to add and to
  compile.
- The regex engine is `onig`, a C library linked statically, as libgit2. Not `fancy-regex`, the engine in
  Rust: it is 10 times slower on TypeScript.
- Not the themes of `two-face`: they have the light colors of GitHub only, and not the ones with more
  contrast.
- The worker reads all the file, not only the lines of the diff: a comment can start far above a change.
- The packages install the licenses of the grammars, `crates/gitkree/grammars/LICENSES.md`. A test writes this
  file again when the grammars change.
- syntect needs `bincode` 1, which has no maintainer: `osv-scanner.toml` accepts it until a date.
