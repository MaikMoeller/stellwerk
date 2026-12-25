#!/usr/bin/env bash
# Gibt den signierten Text aus sha256sum.txt.asc eines Syncthing-Releases aus, wenn der hinterlegte
# Schlüssel ihn unterschrieben hat; sonst nichts und Fehler. Die Prüfsummen liegen am selben Release
# wie die Archive, erst die Signatur sagt, von wem sie sind.
#
# .github/syncthing-release-key.asc ist https://syncthing.net/release-key.txt (im Repository
# syncthing/website unter static/). Wechselt Syncthing den Schlüssel, schlägt das hier fehl, und ein
# Mensch tauscht Datei und Fingerabdruck aus.
#
# Aufruf: scripts/verify-syncthing-sums.sh <sha256sum.txt.asc>
set -euo pipefail

fingerprint=FBA2E162F2F44657B38F0309E5665F9BD5970C47
key="$(dirname "$0")/../.github/syncthing-release-key.asc"

work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
export GNUPGHOME="$work/home"
mkdir -m 700 "$GNUPGHOME"
gpg --batch --quiet --import "$key"

# Nicht der Exitcode entscheidet: Seit 2024 unterschreibt auch der alte Schlüssel, der hier fehlt,
# und gpg meldet das als Fehler. Es zählt VALIDSIG mit unserem Fingerabdruck; BADSIG nie. Gelesen
# wird nur, was gpg als signierten Text ausgibt, nicht was in der Datei daneben steht.
gpg --batch --status-file "$work/status" --output "$work/text" --decrypt "$1" 2> "$work/log" || true
if ! grep -q "^\[GNUPG:\] VALIDSIG $fingerprint " "$work/status" \
  || grep -qE '^\[GNUPG:\] (BADSIG|EXPSIG|EXPKEYSIG|REVKEYSIG) ' "$work/status"; then
  echo "::error::sha256sum.txt.asc is not signed by Syncthing's release key $fingerprint" >&2
  cat "$work/log" >&2
  exit 1
fi
cat "$work/text"
