#!/bin/bash
# Tries the image on a mounted folder: bash tests/docker.sh IMAGE
set -euo pipefail
image=$1
folder=$(mktemp -d)
page=lastsafeday-page-$$
trap 'docker rm -f $page > /dev/null 2>&1; rm -rf "$folder"' EXIT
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

# The page, as the Dockerfile says, but on another port outside.
docker run -d --init --name $page --read-only --user "$(id -u):$(id -g)" -e TZ=Europe/Berlin -p 127.0.0.1:18080:8080 \
  -v "$mount:/documents" "$image" open lastsafeday-demo --no-browser --listen 0.0.0.0:8080 --host 127.0.0.1:18080 > /dev/null
for _ in $(seq 50); do docker logs $page 2>&1 | grep -q http && break; sleep 0.2; done
address=$(docker logs $page 2>&1 | grep -o 'http://[^ ]*')
curl -sf "$address" | grep -q 'Gym contract' || fail 'the page has the results'
[ "$(curl -s -o /dev/null -w '%{http_code}' -H 'Host: evil.example' "$address")" = 404 ] || fail 'another host name is refused'
curl -sf -H 'Origin: http://127.0.0.1:18080' -d 'title=Visa&date=2031-05-02' "${address}add" > /dev/null
[ -O "$folder/lastsafeday-demo/lastsafeday/added.json" ] || fail 'a reminder is saved for the user'
start=$SECONDS
docker stop $page > /dev/null
[ $((SECONDS - start)) -lt 8 ] || fail 'it stops when asked'

# The model gets the documents, so it must have no way out and no open port.
cd "$(dirname "$0")/.."
printf 'DOCUMENTS=%s\nTZ=Europe/Berlin\n' "$mount" > "$folder/.env"
plan=$(docker compose --env-file "$mount/.env" config --format json)
[ "$(jq -c '[(.services.ollama.networks | keys), .services.ollama.ports, .networks.inside.internal]' <<< "$plan")" = '[["inside"],null,true]' ] ||
  fail 'Ollama is cut off from the internet'
[ "$(jq -r '.services.lastsafeday.ports[].host_ip' <<< "$plan")" = 127.0.0.1 ] || fail 'only this computer reaches the page'
echo ok
