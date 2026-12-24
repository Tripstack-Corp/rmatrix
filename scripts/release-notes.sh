#!/usr/bin/env bash
#
# Print the release notes for a version: its section of CHANGELOG.md, and a link
# to the full diff.
#
#   scripts/release-notes.sh v0.5.0
#   scripts/release-notes.sh --check
#
# release.yml publishes this as the body of the GitHub release. It used to let
# GitHub generate one from the merged PRs, so the page for 0.5.0 listed eight
# dependency bumps, and not that every seed had changed.
#
# It fails unless the version has an entry with a date, which is also what stops
# a tag pushed while the entry still says it is unreleased.
#
# --check is for CI. A heading this cannot read should break a pull request, not
# a release that is already half out.

set -euo pipefail

REPO="Tripstack-Corp/rmatrix"
root="$(cd "$(dirname "$0")/.." && pwd)"
changelog="$root/CHANGELOG.md"

fail() {
    echo "error: $*" >&2
    exit 1
}

# Every version with a date, newest first.
dated() {
    awk '$1 == "##" && NF == 3 && $3 ~ /^\([0-9][0-9][0-9][0-9]-[0-9][0-9]-[0-9][0-9]\)$/ { print $2 }' "$changelog"
}

# The body of one version's section, with each paragraph and list item on a line
# of its own. The changelog is wrapped by hand, and a release page, unlike a file
# on GitHub, shows every line break it is given.
section() {
    awk -v version="$1" '
        function flush() { if (held != "") print held; held = "" }
        /^## / { flush(); inside = ($2 == version); next }
        !inside { next }
        /^```/ { flush(); fenced = !fenced; print; next }
        fenced { print; next }
        /^[ \t]*$/ { flush(); if (printed) print ""; next }
        /^#/ || /^\|/ { flush(); print; printed = 1; next }
        /^[ \t]*([-*+]|[0-9]+\.) / { flush(); held = $0; printed = 1; next }
        held == "" { held = $0; printed = 1; next }
        { sub(/^[ \t]+/, ""); held = held " " $0 }
        END { flush() }
    ' "$changelog"
}

notes() {
    local version="$1" body previous
    if ! grep -qxF "$version" <<<"$(dated)"; then
        if awk -v v="$version" '$1 == "##" && $2 == v { found = 1 } END { exit !found }' "$changelog"; then
            fail "the CHANGELOG.md entry for $version has no date; date it before tagging"
        fi
        fail "CHANGELOG.md has no entry for $version"
    fi
    body="$(section "$version")"
    [ -n "$body" ] || fail "the CHANGELOG.md entry for $version is empty"
    printf '%s\n' "$body"

    # The next one down is the release before it. The first has none. This reads to
    # the end on purpose: exiting early kills `dated` with SIGPIPE if it is still
    # writing, and pipefail then ends the script without a word, now and again.
    previous="$(dated | awk -v v="$version" 'take { print; take = 0 } $0 == v { take = 1 }')"
    if [ -n "$previous" ]; then
        printf '\n**Full diff**: https://github.com/%s/compare/v%s...v%s\n' "$REPO" "$previous" "$version"
    fi
}

check() {
    local bad version current
    # Everything at this level is either a release or the one being written.
    bad="$(grep '^## ' "$changelog" | grep -vxE \
        '## (Unreleased|[0-9]+\.[0-9]+\.[0-9]+ \((unreleased|[0-9]{4}-[0-9]{2}-[0-9]{2})\))' || true)"
    [ -z "$bad" ] || fail "CHANGELOG.md headings that are neither 'Unreleased', 'X.Y.Z (unreleased)' nor 'X.Y.Z (YYYY-MM-DD)':
$bad"
    [ -n "$(dated)" ] || fail "CHANGELOG.md has no dated entry at all"
    for version in $(dated); do
        notes "$version" >/dev/null
    done
    current="$(awk -F '"' '/^version = / { print $2; exit }' "$root/Cargo.toml")"
    grep -qE "^## ${current//./\\.} \(" "$changelog" ||
        fail "Cargo.toml says $current, which has no entry in CHANGELOG.md"
    echo "ok: notes for $(dated | wc -l | tr -d ' ') releases, and an entry for $current"
}

case "${1:-}" in
    --check) check ;;
    "" | -*)
        echo "usage: $0 <tag> | --check" >&2
        exit 2
        ;;
    *) notes "${1#v}" ;;
esac
