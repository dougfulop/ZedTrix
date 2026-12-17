# Build ZedTrix on macOS

Start at the root of the ZedTrix checkout on an Apple silicon Mac. Install Xcode with its macOS SDK, CMake and the Rust toolchain pinned in [rust-toolchain.toml](../rust-toolchain.toml). Allow network access for the initial dependency download. Choose a destination without an existing ZedTrix.app.

```sh
bash zedtrix/bundle.sh "$PWD/dist"
open dist/ZedTrix.app
```

The script [prepares GPUI](gpui/README.md), builds the `zedtrix` binary with [the editor performance profile](performance.toml) and packages it as ZedTrix. It signs the bundle locally. The bundle has no Apple notarization. It uses separate settings and application data, leaves the stock Zed CLI alone and skips upstream app updates. Rebuild to update.

For development, run `bash zedtrix/gpui/prepare.sh` once **before** running Cargo or opening the workspace in a Rust language server. This makes the local Cargo patch available. Build with the bundled assets and shader settings using the script above.

## Checks

Run these from the checkout root after preparing GPUI.

```sh
cargo test --locked --config zedtrix/performance.toml -p client --lib telemetry
cargo test --locked --config zedtrix/performance.toml -p edit_prediction --lib data_collection
cargo test --locked --config zedtrix/performance.toml -p editor --lib zedtrix::
mkdir -p target
rustc --edition 2024 --test zedtrix/gpui/effect_pacing.rs -o target/zt-pacing
target/zt-pacing
```

In a trusted project, try [the example](README.md#see-the-effect). Verify that a new function appears in the rain, that removing its last occurrence removes it from the stream, and that **Names off** hides it. Switch windows to check the fade. Try Display Max while typing, selecting and scrolling. The rain yields to editor input for 150 ms after each interaction. Compare at the same window size with rain disabled.

## Upstream

This fork is based on [Zed v1.33.0](https://github.com/zed-industries/zed/tree/3b41dc26161f439597e42a189131869c46775d8c). Compare against this revision to see the fork's changes separately from later upstream development. The editor retains its [GPL license](../LICENSE-GPL) and individual crate notices.
