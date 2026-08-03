#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")"
git rm -f --ignore-unmatch _make_clean_commit.sh || true
rm -f _make_clean_commit.sh
git add -A
# drop the helper script from index if still present
git reset HEAD -- _make_clean_commit.sh 2>/dev/null || true
tree=$(git write-tree)
parent=$(git rev-parse HEAD)
commit=$(git commit-tree "$tree" -p "$parent" -m "Remove temporary commit helper script.")
git update-ref refs/heads/main "$commit"
git reset --hard HEAD
echo "COMMIT=$commit"
git log -1 --format=%B
