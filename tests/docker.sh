#!/bin/bash
# Tries the image on a mounted folder: bash tests/docker.sh IMAGE
set -euo pipefail
image=$1
folder=$(mktemp -d)
trap 'rm -rf "$folder"' EXIT
# Docker on Windows wants its own form of the path.
mount=$(cygpath -w "$folder" 2>/dev/null || echo "$folder")
export MSYS_NO_PATHCONV=1

run() { docker run --rm --read-only --network none --user "$(id -u):$(id -g)" -v "$mount:/documents" "$@"; }
fail() { echo "Not true: $1"; exit 1; }

run "$image" demo | grep -q 'READY   Gym contract .*cancel by 30 Dec 2026' || fail 'the demo works'
[ -f "$folder/lastsafeday-demo/lastsafeday/report.html" ] || fail 'the report is in the folder'
[ -O "$folder/lastsafeday-demo/lastsafeday/report.html" ] || fail 'the report belongs to the user'

# A day is never the same in these two places, so UTC would be wrong in one.
for zone in Pacific/Kiritimati Pacific/Pago_Pago; do
  run -e TZ=$zone "$image" check lastsafeday-demo/facts.json > /dev/null
  there=$(date -d "$(TZ=UTC date -d "$([ $zone = Pacific/Kiritimati ] && echo '14 hours' || echo '-11 hours')" +%F)" '+%-d %b %Y')
  grep -q "Checked on $there" "$folder/lastsafeday-demo/lastsafeday/report.html" || fail "it knows the day in $zone"
done

if said=$(run "$image" check lastsafeday-demo/facts.json 2>&1); then fail 'it stops without a time zone'; fi
echo "$said" | grep -q 'TZ=' || fail 'it says how to set the time zone'
echo ok
