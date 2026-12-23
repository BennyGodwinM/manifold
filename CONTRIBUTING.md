# Contributing

Read [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md) first: it is the contract every crate is built
against. [docs/ROADMAP.md](docs/ROADMAP.md) says which stage is under way.

## Build

Rust 1.95 or newer. On the `x86_64-pc-windows-gnullvm` toolchain, once:

```powershell
rustup component add llvm-tools
powershell -ExecutionPolicy Bypass -File tools\make-import-libs.ps1
```

Then `cargo run -p mf-app`. On Linux, install the packages listed in
[the CI workflow](.github/workflows/ci.yml).

## Quality gates

A change must pass all of these:

```powershell
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
.\dev.ps1 site    # if anything in docs/ changed
.\dev.ps1 deny    # needs cargo-deny; CI runs it too
```

`MF_GPU_TESTS=off` skips the renderer's GPU tests on machines whose driver cannot run them.

- Check geometry against closed-form answers, and every body with `Body::check`.
- For a change to the window, run the real app and look at it (`--shot <file.png>`).
- Every user action is a command; every tolerance, colour, binding and default is a setting.
- No `unsafe`. `unwrap`, `expect` and `panic!` only in tests. Library crates return errors.
- Say in the guide and README only what works.

## Golden files are never regenerated

`crates/*/tests/golden/` holds files saved by each released schema version. They prove that old
files still load. Never regenerate, edit or delete one. A format change needs a new schema
version, a migration and a new golden file beside the old ones.

## No copied code, no CAD kernels

All CAD code here is written for this project. Do not copy code from other projects, and do not
add a CAD kernel, constraint solver, triangulator or STEP parser crate. General-purpose crates
are allowed if their licence is permissive and `cargo deny` accepts them.

## Pull requests

Keep a change to one topic, say what you tested, and add a line to
[CHANGELOG.md](CHANGELOG.md) if users will notice it. Contributions are under the
[MIT licence](LICENSE). Report security problems as described in [SECURITY.md](SECURITY.md).
