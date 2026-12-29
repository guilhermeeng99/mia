#!/bin/bash
# Run from a clean checkout after pushing app changes to the local build branch.
set -euo pipefail
cd "$(dirname "$0")/.."
repo=guilhermeeng99/mia
app=/Applications/MIA.app
process='^/Applications/MIA\.app/Contents/MacOS/mia( |$)'
requirement='identifier "com.guilhermeeng99.mia" and certificate root = H"bd91646e7a3dd8b37c3eb3a203d6ffc3f572e261"'

fail() { echo "$*" >&2; exit 1; }
verify_bundle() {
  codesign --verify --strict --deep -R="$requirement" "$1" || return 1
  [[ "$(/usr/libexec/PlistBuddy -c 'Print :CFBundleShortVersionString' "$1/Contents/Info.plist")" == "$version" ]]
}

# Documentation and installer-only commits do not trigger another app build.
find_build() {
  local runs sha
  runs=$(gh api "repos/$repo/actions/runs?per_page=100" --jq .workflow_runs)
  while read -r id sha; do
    git merge-base --is-ancestor "$sha" HEAD 2>/dev/null || continue
    git diff --quiet "$sha" HEAD -- app .github/workflows/local-macos.yml || continue
    echo "$id"
    return
  done < <(jq -r '.[] | select(.name=="Local macOS" and .path==".github/workflows/local-macos.yml") | "\(.id) \(.head_sha)"' <<< "$runs")
  fail "No matching build. Push the app changes to the local build branch first."
}

install_bundle() {
  local backup
  backup=$(mktemp -d "$HOME/Library/Application Support/MIA-backup-$version.XXXXXX")
  echo "Backup: $backup"
  if pgrep -f "$process" >/dev/null; then
    pkill -TERM -f "$process"
    sleep 2
    if pgrep -f "$process" >/dev/null; then fail "Quit MIA and retry."; fi
  fi
  mv "$app" "$backup/MIA.app"
  if ditto "$tmp/MIA.app" "$app" && verify_bundle "$app" && open "$app" &&
     sleep 4 && pgrep -f "$process" >/dev/null; then
    echo "Installed signed MIA $version"
    return
  fi
  if [[ -e "$app" ]]; then mv "$app" "$backup/failed.app"; fi
  mv "$backup/MIA.app" "$app"
  open "$app"
  fail "Installation failed. Restored previous MIA."
}

[[ "$(uname -sm)" == "Darwin arm64" && -d "$app" && ! -L "$app" ]] || fail "Requires MIA installed on Apple Silicon."
[[ -z "$(git status --porcelain -- app .github/workflows/local-macos.yml)" ]] || fail "Commit app changes first."
run=$(find_build)
echo "https://github.com/$repo/actions/runs/$run"
gh run watch "$run" -R "$repo" --exit-status --interval 20 --compact
version=$(gh release view -R "$repo" --json tagName -q .tagName)
version=${version#v}
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
gh run download "$run" -R "$repo" -n mia-local-macos -D "$tmp"
ditto -x -k "$tmp/MIA.zip" "$tmp"
verify_bundle "$tmp/MIA.app" || fail "Unexpected version or signature."
install_bundle
