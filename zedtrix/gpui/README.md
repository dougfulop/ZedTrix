# GPUI changes for ZedTrix

[prepare.sh](prepare.sh) fetches the same [GPUI revision](https://github.com/zed-industries/gpui/tree/72729192efec27c9f1072f5fba3c272dc38ee2fa) pinned by Zed v1.33.0. It verifies the commit, applies [gpui.patch](gpui.patch) and copies the three new source files into an ignored checkout at `.build/gpui`. Cargo uses that checkout for `gpui` and `gpui_apple`. Their shared dependencies stay on the original Git revision so types match across the workspace.

The patch adds an animated surface to the ordered scene, input-aware frame scheduling, access to measured glyph masks, a battery query and Metal instance caching. The renderer reuses finished batches for animation-only frames and limits queued drawables while the effect runs. [effect_pacing.rs](effect_pacing.rs) handles input priority. [rain.rs](rain.rs) manages Metal resources and [rain.metal](rain.metal) draws glyphs and words.

Edit the tracked files here. After changing the patch, preparation script or copied sources, move the generated checkout aside and rerun `bash zedtrix/gpui/prepare.sh` from the repository root. The script preserves any edits in an existing checkout.

GPUI and these changes (December 16–17, 2026) use the [Apache License 2.0](../../LICENSE-APACHE).
