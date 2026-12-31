# TinyASR (vendored)

- Upstream: <https://github.com/dkaraush/tinyasr>
- Commit: `c2e03f26442ab2e4b9e14c3919a85eede2f86d84`
- License: Apache-2.0 (`LICENSE` here)

MIA uses it as an in-process speech engine (ADR-013). It is copied into the tree because a git
dependency would clone gigabytes of model files, and the `tinyasr` 0.1.0 published on crates.io
is GPL.

Only `src/`, `Cargo.toml` and `LICENSE` were copied. `src/` is unmodified. `Cargo.toml` differs from
upstream: no `[profile.release]` (profiles belong to the app), `crate-type` is `rlib` only, and the
`include` / `readme` packaging keys are gone (their files were not copied), and `[lints.rust]`
allows `dead_code` (one upstream warning).

To update: copy the same files from a reviewed commit, repeat the `Cargo.toml` edits, change the
commit above, and check the model revision pinned in `../../src/stt_catalog.rs`.
