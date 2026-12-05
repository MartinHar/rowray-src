#!/usr/bin/env bash
# Updates the public download repository (README, LICENSE, SECURITY.md, issue templates,
# images, third-party licenses) from packaging/public-repo and the code repo.
# Usage: scripts/sync-public-repo.sh ["commit message"]
set -euo pipefail

PUBLIC="MartinHar/rowray"
root="$(cd "$(dirname "$0")/.." && pwd)"
dir="$(mktemp -d)"
trap 'rm -rf "$dir"' EXIT

git clone -q "https://github.com/$PUBLIC.git" "$dir/repo"
rsync -a --delete --exclude .git "$root/packaging/public-repo/" "$dir/repo/"
cp "$root/LICENSE" "$root/THIRD_PARTY_LICENSES.md" "$dir/repo/"
cd "$dir/repo"
# The public repo has downloads and docs only: refuse anything that looks like code.
code="$(find . -path ./.git -prune -o -type f \( -name '*.rs' -o -name 'Cargo.*' -o -name '*.toml' \
  -o -name '*.sh' -o -name '*.hbs' -o -name '*.lock' \) -print)"
if [ -n "$code" ]; then
  echo "Refusing to push: code files in the public repo:" >&2
  echo "$code" >&2
  exit 1
fi
git add -A
if git diff --cached --quiet; then
  echo "Public repo is up to date."
  exit 0
fi
git commit -q -m "${1:-docs: update downloads page}"
git push -q
echo "Pushed: https://github.com/$PUBLIC"
