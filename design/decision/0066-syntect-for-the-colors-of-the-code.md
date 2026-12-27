# 0066. syntect for the colors of the code
- Date: 2026-12-27
- Status: accepted

## Context
A diff had no color for its code. The user wants the colors of GitHub, in many languages.

## Decision
- `syntect` finds the words, with the grammars of `bat` from `two-face`: syntect alone does not have Kotlin, Dart, TOML
  and TypeScript.
- The regex engine is `onig`, the default one of syntect. It is a C library, linked statically like libgit2.
- The core gives a kind to each word, and `code_colors.rs` gives the color of a kind, from the palette
  `@primer/primitives` of GitHub.
- The worker reads all the file, not only the lines of the diff: a comment can start far above a change.

## Other options
- tree-sitter: more precise, but each language is a library to add and to compile.
- `fancy-regex`, the engine in Rust: the first TypeScript file of 160 lines has its colors after 2 s, not 0.2 s.
- The themes of `two-face`: they have the light colors of GitHub only, and not the ones with more contrast.

## Consequences
- The app contains about 1 MB of grammars. Their licenses are in `crates/gitkree/grammars/LICENSES.md`, which the
  packages install. A test writes this file again when the grammars change.
- syntect needs `bincode` 1, which has no maintainer: `osv-scanner.toml` accepts it until 2027-03-05.
