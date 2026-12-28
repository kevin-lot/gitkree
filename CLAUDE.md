# gitkree

@README.md
@.memory/MEMORY.md

- After a change, run `mise run local:check`.
- The packages are jobs of `release.yml`, not of `ci.yml` as the rule `github-actions-ci` asks: a pull request must not
  wait for them, nor for a free Mac.
- A change to the lanes comes with a test in `crates/gitkree-core/src/graph.rs`.
- The design docs are listed in [design/INDEX.md](design/INDEX.md).
