#!/usr/bin/env bash
# Publish docs/wiki/ to the GitHub wiki repository (a separate repo: <repo>.wiki.git).
# Usage: scripts/sync-wiki.sh [--dry-run]
# Idempotent: with nothing changed it commits and pushes nothing. The wiki repo exists only after
# the first page was created in the web UI (Settings > Features > Wikis, then "Create the first page").
set -euo pipefail
WIKI_URL="${WIKI_URL:-https://github.com/ajoakim/Ar-C-Engine.wiki.git}"
dry=0
case "${1:-}" in
  --dry-run) dry=1 ;;
  "") ;;
  *) echo "usage: $0 [--dry-run]" >&2; exit 2 ;;
esac
src="$(cd "$(dirname "$0")/.." && pwd)/docs/wiki"
[ -d "$src" ] || { echo "missing $src" >&2; exit 1; }
tmp="$(mktemp -d)"
trap 'rm -rf "$tmp"' EXIT
if ! git clone --quiet "$WIKI_URL" "$tmp/wiki" 2>"$tmp/err"; then
  cat "$tmp/err" >&2
  echo "cannot clone $WIKI_URL: enable Settings > Features > Wikis and create a first page in the web UI" >&2
  exit 1
fi
cd "$tmp/wiki"
# Mirror: remove tracked files the source no longer has, then copy the source over.
git ls-files -z | xargs -0 -r rm -f --
cp -R "$src"/. .
git add -A
if git diff --cached --quiet; then
  echo "wiki already up to date"
  exit 0
fi
git status --short
if [ "$dry" = 1 ]; then
  echo "dry run: nothing committed or pushed"
  exit 0
fi
git commit --quiet -m "Sync wiki from docs/wiki"
git push --quiet origin HEAD
echo "wiki pushed"
