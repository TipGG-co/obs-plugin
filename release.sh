#!/bin/sh
# Builds both installers on this Mac, pushes main, and publishes them as the GitHub release of Cargo.toml's version.
# A version with a suffix, such as 1.2.3-beta.1, becomes a pre-release.
set -eu
cd "$(dirname "$0")"
stop() { echo "$1" >&2; exit 1; }
version=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
tag=v$version

[ "$(git branch --show-current)" = main ] || stop "Switch to main first."
[ -z "$(git status --porcelain)" ] || stop "Commit your changes first."
[ -z "$(git ls-remote --tags origin "refs/tags/$tag")" ] || stop "$tag is already released. Set a new version in Cargo.toml."

cargo test --locked
./package.sh --installers
git push origin main
case "$version" in *-*) kind=--prerelease ;; *) kind=--latest ;; esac
# The file names carry no version, so a site can link /releases/latest/download/<name>.
gh release create "$tag" --target "$(git rev-parse HEAD)" --title "TipGG for OBS Studio $version" --generate-notes $kind \
  target/TipGG-OBS-macOS.pkg target/TipGG-OBS-Windows.exe
