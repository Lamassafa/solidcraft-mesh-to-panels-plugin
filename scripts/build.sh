#!/usr/bin/env sh
# Builds the plugin into dist/<id>/, the package folder, and dist/<id>.zip, the file you install
# and release. The zip holds the package without its tests. <id> is plugin.json's "id", and the
# component is written under the "module" name plugin.json gives it.
set -eu
cd "$(dirname "$0")/.."

id=$(sed -n 's/^  "id": *"\([^"]*\)".*/\1/p' plugin.json)
module=$(sed -n 's/^    "module": *"\([^"]*\)".*/\1/p' plugin.json)
if [ -z "$id" ] || [ -z "$module" ]; then
  echo 'plugin.json has no "id" or "module" line' >&2
  exit 1
fi

cargo build --release --target wasm32-unknown-unknown --lib
rm -rf "dist/$id" "dist/$id.zip"
mkdir -p "dist/$id/tests"
wasm-tools component new target/wasm32-unknown-unknown/release/mesh_to_panels.wasm -o "dist/$id/$module"
cp plugin.json "dist/$id/"
# SolidCraft's test cases and their designs (the Rust tests in tests/ stay out).
cp tests/*.json "dist/$id/tests/"
# Files plugin.json refers to, such as the ribbon icon, go in assets/ and ship in the zip.
if [ -d assets ]; then cp -R assets "dist/$id/"; fi
(cd "dist/$id" && zip -qr "../$id.zip" . -x 'tests/*')

# In GitHub Actions, later steps read the id from PLUGIN_ID.
if [ -n "${GITHUB_ENV:-}" ]; then echo "PLUGIN_ID=$id" >> "$GITHUB_ENV"; fi
echo "Built dist/$id/ and dist/$id.zip"
