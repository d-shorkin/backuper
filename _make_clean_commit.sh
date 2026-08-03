#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")"
git add -A
tree=$(git write-tree)
commit=$(git commit-tree "$tree" -m "Initial commit: Backuper - portable Windows backup app (Tauri 2).")
git update-ref refs/heads/main "$commit"
git symbolic-ref HEAD refs/heads/main
git reset --hard HEAD
echo "COMMIT=$commit"
git log -1 --format=fuller
echo "----BODY----"
git log -1 --format=%B
echo "----END----"
