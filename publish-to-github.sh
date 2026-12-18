#!/usr/bin/env bash
set -euo pipefail

# Publish this project's individual source files to the existing Linux branch.
# Run from the extracted waddon1-launcher directory on Bazzite/Linux.
REPO="https://github.com/waddon1/Waddon1-s-Modpack-Launcher.git"
BRANCH="Linux"
SOURCE_DIR="$(cd -- "$(dirname -- "$0")" && pwd)"
WORK_DIR="$(mktemp -d)"
cleanup() { rm -rf "$WORK_DIR"; }
trap cleanup EXIT

command -v git >/dev/null || { echo "Git is required. Install it first." >&2; exit 1; }
git clone --branch "$BRANCH" "$REPO" "$WORK_DIR/repo"

# Copy the project contents, not the enclosing ZIP folder. Keep the clone's .git.
cp -a "$SOURCE_DIR"/. "$WORK_DIR/repo"/
cd "$WORK_DIR/repo"
git add -A
if git diff --cached --quiet; then
  echo "No source changes to publish; the Linux branch already matches this folder."
  exit 0
fi
git -c user.name="Waddon1" -c user.email="14033361+waddon1@users.noreply.github.com" commit -m "Add launcher source and cross-platform fixes"
git push origin "$BRANCH"
echo "Published individual source files to https://github.com/waddon1/Waddon1-s-Modpack-Launcher/tree/Linux"
