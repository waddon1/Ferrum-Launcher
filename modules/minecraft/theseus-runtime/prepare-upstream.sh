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

# app-lib's build script reads its production API endpoint definitions from
# this local dotenv file; keep the generated copy inside the ignored checkout.
cp "$UPSTREAM_DIR/packages/app-lib/.env.prod" "$UPSTREAM_DIR/packages/app-lib/.env"

git -C "$UPSTREAM_DIR" apply --check "$PATCH_FILE"
git -C "$UPSTREAM_DIR" apply "$PATCH_FILE"

STATE_SOURCE="$UPSTREAM_DIR/packages/app-lib/src/state/mod.rs"
RUN_SOURCE="$UPSTREAM_DIR/packages/app-lib/src/api/instance/run.rs"
DISCORD_SOURCE="$UPSTREAM_DIR/packages/app-lib/src/state/discord.rs"
grep -Fq 'telemetry = 0, discord_rpc = 0, personalized_ads = 0' "$STATE_SOURCE"
grep -Fq 'DELETE FROM app_analytics WHERE id = 0' "$STATE_SOURCE"
grep -Fq 'let analytics = None;' "$STATE_SOURCE"
if grep -Fq 'let analytics = app_analytics::init' "$STATE_SOURCE" \
    || grep -Fq 'discord_rpc.clear_to_default' "$STATE_SOURCE" \
    || grep -Fq 'FriendsSocket::socket_loop' "$STATE_SOURCE" \
    || grep -Fq 'client.connect()' "$DISCORD_SOURCE" \
    || grep -Fq 'analytics::add_event' "$RUN_SOURCE" \
    || grep -Fq '"analytics/' "$RUN_SOURCE"; then
    echo "Ferrum privacy patch verification failed; refusing to build Theseus." >&2
    exit 1
fi

echo "Prepared Theseus $UPSTREAM_REV; telemetry and Discord/social integrations are disabled."
