#!/bin/bash
# Publishes the version in Cargo.toml: GitHub tests and builds it, this Mac signs and uploads it.
#   tools/publish.sh "What changed | Qué cambió" "Something else | Otra cosa"
# The arguments are the notes the app shows before updating, one sentence each, in English and Spanish.
# The GitHub release notes come from that version's section in CHANGELOG.md. See docs/releasing.md.
set -euo pipefail
cd "$(dirname "$0")/.."
repo=IfritisZ/openOBD
fail() { echo "$1" >&2; exit 1; }
[ $# -gt 0 ] || fail 'Say what changed: tools/publish.sh "One sentence per change | Una frase por cambio"'
for note in "$@"; do [[ $note == *" | "* ]] || fail "Missing the Spanish half, after \" | \": $note"; done
[ -z "$(git status --porcelain)" ] || fail "There are uncommitted changes."
git fetch -q origin
[ "$(git rev-parse HEAD)" = "$(git rev-parse origin/main)" ] || fail "This copy and origin/main differ: push or pull first."
version=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
notes=$(awk -v v="$version" '/^## /{on = index($0, "## [" v "]") == 1; next} on' CHANGELOG.md)
[ -n "${notes//[[:space:]]/}" ] || fail "CHANGELOG.md has no section for $version."
if gh release view "v$version" -R $repo >/dev/null 2>&1; then fail "$version is already published."; fi
if ! git ls-remote --exit-code origin "refs/tags/v$version" >/dev/null; then
  git tag "v$version" 2>/dev/null || true
  git push -q origin "v$version"
fi
commit=$(git rev-list -n1 "v$version")
[ "$commit" = "$(git rev-parse HEAD)" ] || fail "v$version already points to another commit. Raise the version number."

echo "Building $version on GitHub…"
run=""
for _ in $(seq 20); do
  run=$(gh run list -R $repo -w build.yml -b "v$version" -c "$commit" -L1 --json databaseId --jq '.[0].databaseId // empty')
  [ -n "$run" ] && break
  sleep 3
done
[ -n "$run" ] || fail "GitHub did not start building."
gh run watch "$run" -R $repo --exit-status --interval 15 >/dev/null || fail "Failed: gh run view $run -R $repo --log-failed"

folder=$(mktemp -d)
gh run download "$run" -R $repo -D "$folder/parts"
mv "$folder"/parts/*/openOBD-* "$folder/"
# Installed copies up to 0.16.0 require these exact words, from when the project was called Jeep Diag:
# the first line, "nota", "archivo" and the ".firma" extension. Do not translate them.
manifest="$folder/version.txt"
{
  echo "jeep-diag 1"
  echo "version $version"
  # Versions up to 0.17.0 only know "nota", in Spanish, and skip "note".
  for note in "$@"; do echo "nota ${note##* | }"; echo "note ${note%% | *}"; done
  for pair in "macos openOBD-mac-update.tar.gz" "windows openOBD-windows.exe" "linux openOBD-linux"; do
    read -r system name <<<"$pair"
    echo "archivo $system $name $(stat -f %z "$folder/$name") $(shasum -a 256 "$folder/$name" | cut -d' ' -f1)"
  done
} > "$manifest"
security find-generic-password -s "Jeep Diag firma" -w | cargo run -q --locked --example sign -- sign "$manifest"
cargo run -q --locked --example sign -- check "$manifest"
{ cat CREDITS.md; echo; python3 -I tools/licenses.py; } > "$folder/LICENSES.txt"
printf '%s\n' "$notes" > "$folder/notes.md"
gh release create "v$version" -R $repo --verify-tag --title "openOBD $version" --notes-file "$folder/notes.md" \
  "$folder"/openOBD-* "$manifest" "$manifest.firma" "$folder/LICENSES.txt"
