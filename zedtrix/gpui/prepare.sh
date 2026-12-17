#!/bin/bash
set -euo pipefail
cd "$(dirname "$0")/../.."
revision=72729192efec27c9f1072f5fba3c272dc38ee2fa
overlay="$PWD/zedtrix/gpui"
dest="$PWD/.build/gpui"
fingerprint=$(git hash-object "$overlay"/{prepare.sh,gpui.patch,effect_pacing.rs,rain.rs,rain.metal})
if [[ -e "$dest" ]]; then
    if [[ -f "$dest/.zedtrix" && $(cat "$dest/.zedtrix") == "$fingerprint" ]]; then
        exit 0
    fi
    echo "Move .build/gpui aside to preserve local changes, then run this script again." >&2
    exit 1
fi

mkdir -p .build
stage=$(mktemp -d "$PWD/.build/gpui.XXXXXXXX")
trap 'rm -rf "$stage"' EXIT
git init -q "$stage"
git -C "$stage" fetch --quiet --depth=1 --no-tags https://github.com/zed-industries/gpui.git "$revision"
test "$(git -C "$stage" rev-parse FETCH_HEAD)" = "$revision"
git -C "$stage" checkout -q --detach FETCH_HEAD
git -C "$stage" apply "$overlay/gpui.patch"
mkdir -p "$stage/crates/gpui/src/scene"
cp "$overlay/effect_pacing.rs" "$stage/crates/gpui/src/scene/"
cp "$overlay"/rain.{rs,metal} "$stage/crates/gpui_apple/src/"
echo "$fingerprint" > "$stage/.zedtrix"
mv "$stage" "$dest"
