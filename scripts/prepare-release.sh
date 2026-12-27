#!/usr/bin/env bash
# Choose the version for a GitHub Release and, on a merge to main, bump files
# so the built app matches that version.
#
# Tag push (v*): use the tag. It must already match app/Cargo.toml.
# Push to main: skip "Release v*" commits (the bump this script writes).
#   If app/Cargo.toml is already ahead of the latest v* tag, ship that version.
#   Otherwise bump the patch number.
#
# Writes skip, version and tag to GITHUB_OUTPUT when that variable is set.
set -euo pipefail

root=$(cd "$(dirname "$0")/.." && pwd)
cd "$root"

out() {
  local key=$1 value=$2
  echo "$key=$value"
  if [ -n "${GITHUB_OUTPUT:-}" ]; then
    echo "$key=$value" >> "$GITHUB_OUTPUT"
  fi
}

cargo_version() {
  sed -n 's/^version *= *"\(.*\)"/\1/p' app/Cargo.toml | head -1
}

latest_tag_version() {
  git tag -l 'v*' --sort=-v:refname | head -1 | sed 's/^v//'
}

bump_patch() {
  local ver=${1%%-*}
  local major minor patch
  IFS=. read -r major minor patch <<<"$ver"
  if [ -z "${major:-}" ] || [ -z "${minor:-}" ] || [ -z "${patch:-}" ]; then
    echo "Cannot bump version '$1'" >&2
    exit 1
  fi
  echo "$major.$minor.$((patch + 1))"
}

write_version() {
  local version=$1
  python3 - "$version" <<'PY'
import datetime, pathlib, re, sys
version = sys.argv[1]
root = pathlib.Path(".")

toml = root / "app" / "Cargo.toml"
text = toml.read_text(encoding="utf-8")
text2, n = re.subn(r'(?m)^version\s*=\s*"[^"]+"', f'version = "{version}"', text, count=1)
if n != 1:
    raise SystemExit("Could not set version in app/Cargo.toml")
toml.write_text(text2, encoding="utf-8", newline="\n")

lock = root / "app" / "Cargo.lock"
ltext = lock.read_text(encoding="utf-8")
ltext2, n = re.subn(r'(name = "quickfind"\r?\nversion = )"[^"]+"', rf'\1"{version}"', ltext, count=1)
if n != 1:
    raise SystemExit("Could not set quickfind version in app/Cargo.lock")
lock.write_text(ltext2, encoding="utf-8", newline="\n")

changelog = root / "CHANGELOG.md"
if changelog.exists():
    ctext = changelog.read_text(encoding="utf-8")
    heading = f"## {version}\n"
    if heading not in ctext:
        today = datetime.datetime.now(datetime.timezone.utc).strftime("%d %B %Y").lstrip("0")
        block = f"## Unreleased\n\n## {version}\n\n{today}\n"
        if "## Unreleased\n" in ctext:
            ctext = ctext.replace("## Unreleased\n", block, 1)
        else:
            ctext = ctext.rstrip() + "\n\n" + block
        changelog.write_text(ctext, encoding="utf-8", newline="\n")
PY
}

if [[ "${GITHUB_REF:-}" == refs/tags/v* ]]; then
  version=${GITHUB_REF_NAME#v}
  cargo=$(cargo_version)
  if [ "$version" != "$cargo" ]; then
    echo "Tag v$version does not match app/Cargo.toml version $cargo. Run scripts/release.ps1 $version to bump and tag." >&2
    exit 1
  fi
  out skip false
  out version "$version"
  out tag "v$version"
  exit 0
fi

if [[ "${GITHUB_REF:-}" != refs/heads/main ]]; then
  echo "prepare-release.sh runs on a v* tag or on main (got ${GITHUB_REF:-unset})." >&2
  exit 1
fi

msg=$(git log -1 --pretty=%s)
if [[ "$msg" == Release\ v* ]]; then
  echo "Skipping release: HEAD is the version bump commit."
  out skip true
  out version ""
  out tag ""
  exit 0
fi

current=$(cargo_version)
if git rev-parse -q --verify "refs/tags/v$current" >/dev/null; then
  version=$(bump_patch "$current")
else
  version=$current
fi

latest=$(latest_tag_version)
if [ -n "$latest" ] && git rev-parse -q --verify "refs/tags/v$version" >/dev/null; then
  echo "Tag v$version already exists." >&2
  exit 1
fi

echo "Preparing release $version (Cargo.toml was $current, latest tag ${latest:-none})."
write_version "$version"
out skip false
out version "$version"
out tag "v$version"
