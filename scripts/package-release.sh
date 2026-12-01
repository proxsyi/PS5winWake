#!/usr/bin/env bash
# Builds the user-facing release binaries for x86_64-pc-windows-gnu and
# packages them with the README into one zip, ready to attach to a
# GitHub Release.
#
# RELEASE_BINARIES below is an explicit, maintained list rather than
# "every .exe in target/" or "every .rs in src/bin/" — both of those were
# tried and both were wrong in different ways:
#   - target/ accumulates orphaned .exe files from since-deleted or
#     since-renamed source files that cargo never cleans up on its own.
#   - src/bin/ legitimately contains internal diagnostic/investigation
#     tools (diagnostic_*.rs, self_write_same_address.rs) alongside the
#     actual shipped tools — those were never meant to go in a release.
#
# When you add a new user-facing tool under src/bin/, add its name here
# too. The build step below still builds with no --bin filter (so
# `cargo build --release` catches compile errors in every binary, not
# just the shipped ones), but only RELEASE_BINARIES gets packaged.
RELEASE_BINARIES=(learn_ps5_target wake_ps5 uninstall)

set -euo pipefail

cd "$(dirname "$0")/.."

version=$(grep -m1 '^version' Cargo.toml | sed -E 's/version = "(.*)"/\1/')
target=x86_64-pc-windows-gnu

echo "Cleaning $target release output (avoids packaging stale/orphaned binaries)..."
cargo clean --release --target "$target"

echo "Building everything for $target (version $version)..."
cargo build --release --target "$target"

bin_dir="target/$target/release"
binaries=()
for name in "${RELEASE_BINARIES[@]}"; do
    exe_path="$bin_dir/$name.exe"
    if [ ! -f "$exe_path" ]; then
        echo "Expected $exe_path to exist after a full build but it doesn't." >&2
        echo "(Is \"$name\" still a real binary under src/bin/?)" >&2
        exit 1
    fi
    binaries+=("$exe_path")
done

echo "Binaries to package:"
printf '  %s\n' "${binaries[@]}"

stage_dir=$(mktemp -d)
trap 'rm -rf "$stage_dir"' EXIT

cp "${binaries[@]}" "$stage_dir/"
cp README.md "$stage_dir/"

zip_name="ps5winwake-v${version}-windows-x64.zip"
rm -f "$zip_name"
(cd "$stage_dir" && zip -r "$OLDPWD/$zip_name" .)

echo
echo "Packaged: $zip_name"
shasum -a 256 "$zip_name"
