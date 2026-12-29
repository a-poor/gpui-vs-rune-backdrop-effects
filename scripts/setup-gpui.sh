#!/bin/sh
# Fetches gpui v0.3.0 into vendor/gpui and applies the backdrop-filter patch.
set -eu

root=$(cd "$(dirname "$0")/.." && pwd)
dest="$root/vendor/gpui"

if [ -e "$dest" ]; then
    echo "$dest already exists. Remove it to start over." >&2
    exit 1
fi

git clone --depth 1 --branch v0.3.0 https://github.com/zed-industries/gpui.git "$dest"
git -C "$dest" apply "$root/patches/gpui-0.3.0-backdrop-filter.patch"
echo "Patched gpui is ready in $dest"
