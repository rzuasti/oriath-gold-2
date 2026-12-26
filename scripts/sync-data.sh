#!/usr/bin/env bash
# Copy EE2's English game data at a pinned commit into data/ and record its origin in data/PROVENANCE.
# Usage: scripts/sync-data.sh [commit]   (default: the EE2 pin in docs/architecture.md; keep the two in step)
set -euo pipefail
root="$(cd "$(dirname "$0")/.." && pwd)"
commit="${1:-a025aebee21c7cda8076186806df482bba791204}"
repo="Kvan7/Exiled-Exchange-2"
path="renderer/public/data/en"
files=(items.ndjson stats.ndjson)

if [[ ! "$commit" =~ ^[0-9a-f]{40}$ ]]; then
  echo "commit must be a full 40-character hash: $commit" >&2
  exit 1
fi

tmp="$(mktemp -d)"
trap 'rm -rf "$tmp"' EXIT
for file in "${files[@]}"; do
  curl --fail --silent --show-error --location --proto '=https' \
    "https://raw.githubusercontent.com/$repo/$commit/$path/$file" --output "$tmp/$file"
done

mkdir -p "$root/data"
{
  echo "# Written by scripts/sync-data.sh. Do not edit data/ by hand."
  echo "source: https://github.com/$repo (MIT)"
  echo "commit: $commit"
  echo "path: $path"
  echo "synced: $(date -u +%F)"
  echo "sha256:"
  (cd "$tmp" && sha256sum "${files[@]}" | sed 's/^/  /')
} > "$tmp/PROVENANCE"
mv "$tmp"/* "$root/data/"
echo "Synced EE2 ${commit:0:8} into data/."
