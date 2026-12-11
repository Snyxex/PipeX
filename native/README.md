# Internal Buffer parity check

From the repository root on Linux with Node 24, install the existing npm dependencies with
`npm ci` and use the Rust toolchain in `rust-toolchain.toml`. The synchronous
identity operation receives the same input and output budgets in either
direction and returns the original buffer. Only the smoke test loads the addon.

```sh
cargo fmt --all -- --check
cargo test --workspace --locked
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo build --locked -p pipex-napi
cp target/debug/libpipex_napi.so target/pipex_napi.node
node native/smoke.mjs
```

The smoke uses the built package entry point as the reference. Run
`npm run build` first if the package output is missing or stale.
