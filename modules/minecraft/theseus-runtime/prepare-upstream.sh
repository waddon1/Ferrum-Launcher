#!/usr/bin/env bash
set -euo pipefail

SCRIPT_DIR="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd)"
UPSTREAM_DIR="$SCRIPT_DIR/vendor/theseus"
UPSTREAM_URL="https://github.com/modrinth/code.git"
UPSTREAM_REV="40db6f53103793ff08b8b725e09094a7091bba91"
PATCH_FILE="$SCRIPT_DIR/patches/0001-ferrum-disable-telemetry-and-discord.patch"

if ! command -v git >/dev/null 2>&1; then
    echo "git is required to prepare the pinned Theseus source" >&2
    exit 1
fi

if [[ ! -d "$UPSTREAM_DIR/.git" ]]; then
    mkdir -p "$SCRIPT_DIR/vendor"
    git clone --filter=blob:none --no-checkout "$UPSTREAM_URL" "$UPSTREAM_DIR"
fi

git -C "$UPSTREAM_DIR" fetch --depth=1 origin "$UPSTREAM_REV"
git -C "$UPSTREAM_DIR" checkout --detach "$UPSTREAM_REV"
git -C "$UPSTREAM_DIR" reset --hard "$UPSTREAM_REV"
git -C "$UPSTREAM_DIR" clean -fdx

if [[ "$(git -C "$UPSTREAM_DIR" rev-parse HEAD)" != "$UPSTREAM_REV" ]]; then
    echo "Theseus source does not match the pinned revision" >&2
    exit 1
fi

git -C "$UPSTREAM_DIR" apply --check "$PATCH_FILE"
git -C "$UPSTREAM_DIR" apply "$PATCH_FILE"

echo "Prepared Theseus $UPSTREAM_REV with Ferrum telemetry and Discord disabled."
