#!/usr/bin/env bash
# Prüft scripts/verify-syncthing-sums.sh mit den echten Prüfsummen von Syncthing v2.2.0 und einer
# fremden Signatur daneben. Aufruf ohne Argumente; braucht gpg, kein Netz.
set -euo pipefail

here=$(cd "$(dirname "$0")" && pwd)
real="$here/testdata/syncthing-v2.2.0-sha256sum.txt.asc"
work=$(mktemp -d)
export GNUPGHOME="$work/home"
trap 'gpgconf --kill all 2> /dev/null || true; rm -rf "$work"' EXIT
mkdir -m 700 "$GNUPGHOME"

evil="0000000000000000000000000000000000000000000000000000000000000000  syncthing-linux-amd64-v2.2.0.tar.gz"
gpg --batch --quiet --passphrase '' --quick-gen-key stranger@example.invalid rsa2048 2> /dev/null
gpg --batch --quiet --clearsign --output "$work/foreign" <<< "$evil"
cat "$real" "$work/foreign" > "$work/appended"
cat "$work/foreign" "$real" > "$work/prepended"
{ echo "$evil"; cat "$real"; } > "$work/unsigned-text"
sed '0,/^[0-9a-f]/s/^[0-9a-f]/x/' "$real" > "$work/changed"

fail() { echo "FAILED: $1" >&2; exit 1; }
verify() { "$here/verify-syncthing-sums.sh" "$1" 2> /dev/null; }

verify "$real" > "$work/expected" || fail "the real file is refused"
grep -q ' syncthing-linux-amd64-v2.2.0.tar.gz$' "$work/expected" || fail "the real file has no sums"
for refused in foreign changed; do
  if verify "$work/$refused" > "$work/out"; then fail "$refused is accepted"; fi
  [[ ! -s "$work/out" ]] || fail "$refused prints something"
done
# Ablehnen oder nur den echten Text ausgeben, nie die fremde Zeile
for mixed in appended prepended unsigned-text; do
  if verify "$work/$mixed" > "$work/out"; then
    cmp -s "$work/out" "$work/expected" || fail "$mixed prints more than the signed sums"
  elif [[ -s "$work/out" ]]; then
    fail "$mixed is refused but prints something"
  fi
done
echo "verify-syncthing-sums.sh: ok"
