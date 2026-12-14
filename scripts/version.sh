#!/usr/bin/env bash
# The version of both apps, Papers Write and Papers Review, set to $1 (x.y.z) in
# every file that holds it: they are released together, from one tag.
#   scripts/version.sh 0.9.0 && git commit -am "Version 0.9.0"
set -euo pipefail

version=${1:?usage: scripts/version.sh x.y.z}
[[ $version =~ ^[0-9]+\.[0-9]+\.[0-9]+$ ]] || { echo "$version: not x.y.z" >&2; exit 1; }
cd "$(dirname "${BASH_SOURCE[0]}")/.."

# the version of the app: the first `version` of its package and of its Tauri
# configuration (2-space top level), and of its crate
for file in package.json apps/review/package.json src-tauri/tauri.conf.json apps/review/src-tauri/tauri.conf.json; do
  perl -0pi -e "s/^  \"version\": \"[^\"]*\"/  \"version\": \"$version\"/m" "$file"
done
for file in src-tauri/Cargo.toml apps/review/src-tauri/Cargo.toml; do
  perl -0pi -e "s/^version = \"[^\"]*\"/version = \"$version\"/m" "$file"
done

# the lock files: npm's (the root and the workspace), Cargo's (the crates of the apps)
node -e '
  const fs = require("fs");
  const lock = JSON.parse(fs.readFileSync("package-lock.json", "utf8"));
  lock.version = lock.packages[""].version = lock.packages["apps/review"].version = process.argv[1];
  fs.writeFileSync("package-lock.json", JSON.stringify(lock, null, 2) + "\n");
' "$version"
cargo update -q --workspace

grep -H '"version"' package.json apps/review/package.json src-tauri/tauri.conf.json apps/review/src-tauri/tauri.conf.json | grep -v "\"$version\"" &&
  { echo "a version not set" >&2; exit 1; }
echo "Papers Write and Papers Review: $version"
