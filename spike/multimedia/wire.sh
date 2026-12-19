#!/usr/bin/env bash
# Throwaway spike (docs/specs/multimedia-spike.md): bring the Multimedia apps from
# "containers running" to "all connected", with no clicks. Safe to run again:
# every step checks first whether it already happened.
# Run from the folder that holds compose.yaml, as a user with sudo.
set -euo pipefail
cd "$(dirname "$0")"
DC="sudo docker compose"
log() { printf '\n== %s (%ss)\n' "$*" "$SECONDS"; }

# --- Secrets -----------------------------------------------------------------
# Generated once, kept in .env (mode 600). Never printed.
umask 077
touch .env
chmod 600 .env
ensure_secret() { grep -q "^$1=" .env || echo "$1=$(openssl rand -hex 16)" >> .env; }
for s in PROWLARR_API_KEY SONARR_API_KEY RADARR_API_KEY QBIT_PASSWORD JELLYFIN_PASSWORD; do
  ensure_secret "$s"
done
set -a; . ./.env; set +a
umask 022

# --- Folders -----------------------------------------------------------------
# Docker creates missing bind folders as root; Seerr runs as uid 1000 and then
# cannot write. Create them first, owned by 1000. One /data tree so hard links work.
log "Folders"
sudo mkdir -p config/{qbittorrent,prowlarr,sonarr,radarr,bazarr,jellyfin,seerr} \
  /data/torrents/{tv,movies} /data/media/{tv,movies}
sudo chown -R 1000:1000 config /data/torrents /data/media
sudo chmod 700 config/*

$DC up -d --quiet-pull 2>/dev/null

wait_http() { # url [header]
  for _ in $(seq 1 90); do
    code=$(curl -s --connect-timeout 3 --max-time 10 -o /dev/null -w '%{http_code}' ${2:+-H "$2"} "$1" || true)
    [[ $code =~ ^(200|204|302|401)$ ]] && return 0
    sleep 2
  done
  echo "timeout waiting for $1" >&2; return 1
}

# --- qBittorrent: password and save paths ------------------------------------
# No env var for the WebUI password. It is a PBKDF2-SHA512 hash in qBittorrent.conf,
# which qBittorrent rewrites while running, so stop it before editing.
log "qBittorrent"
QCONF=config/qbittorrent/qBittorrent/qBittorrent.conf
wait_http http://localhost:8080
if ! sudo grep -q 'WebUI\\Password_PBKDF2' "$QCONF"; then
  hash=$(QBIT_PASSWORD="$QBIT_PASSWORD" python3 -c '
import hashlib, os, base64
salt = os.urandom(16)
dk = hashlib.pbkdf2_hmac("sha512", os.environ["QBIT_PASSWORD"].encode(), salt, 100000)
print("@ByteArray(%s:%s)" % (base64.b64encode(salt).decode(), base64.b64encode(dk).decode()))')
  $DC stop qbittorrent >/dev/null 2>&1
  sudo sed -i \
    -e 's#^Session\\DefaultSavePath=.*#Session\\DefaultSavePath=/data/torrents/#' \
    -e 's#^Session\\TempPath=.*#Session\\TempPath=/data/torrents/incomplete/#' \
    -e 's#^Downloads\\SavePath=.*#Downloads\\SavePath=/data/torrents/#' \
    -e 's#^Downloads\\TempPath=.*#Downloads\\TempPath=/data/torrents/incomplete/#' \
    "$QCONF"
  printf 'WebUI\\Username=admin\nWebUI\\Password_PBKDF2="%s"\n' "$hash" | sudo tee -a "$QCONF" >/dev/null
  $DC start qbittorrent >/dev/null 2>&1
  wait_http http://localhost:8080
  echo "password set"
else
  echo "already set"
fi

# --- Servarr helpers ---------------------------------------------------------
# API keys are injected with <APP>__AUTH__APIKEY, so we know them up front.
api() { # method app-port api-version key path [json]
  curl -sf --connect-timeout 3 --max-time 30 -X "$1" -H "X-Api-Key: $4" -H 'Content-Type: application/json' \
    "http://localhost:$2/api/$3/$5" ${6:+--data "$6"}
}

# Build a payload from the app's own schema: robust to field changes between versions.
# schema_payload <schema json> <implementation> <jq program that sets fields>
schema_payload() {
  jq -c --arg impl "$2" "map(select(.implementation==\$impl))[0] | $3" <<<"$1"
}
setf='def setf($n; $v): .fields |= map(if .name==$n then .value=$v else . end);'

wire_arr() { # name port key rootfolder category
  local name=$1 port=$2 key=$3 root=$4 cat=$5
  log "$name"
  wait_http "http://localhost:$port/api/v3/system/status" "X-Api-Key: $key"

  if api GET "$port" v3 "$key" rootfolder | jq -e --arg p "$root" 'any(.[]; .path==$p)' >/dev/null; then
    echo "root folder: already there"
  else
    api POST "$port" v3 "$key" rootfolder "{\"path\":\"$root\"}" >/dev/null && echo "root folder: added"
  fi

  if api GET "$port" v3 "$key" downloadclient | jq -e 'any(.[]; .name=="qBittorrent")' >/dev/null; then
    echo "download client: already there"
  else
    local schema payload catfield
    schema=$(api GET "$port" v3 "$key" downloadclient/schema)
    catfield=$([[ $name == sonarr ]] && echo tvCategory || echo movieCategory)
    payload=$(schema_payload "$schema" QBittorrent "$setf
      .name=\"qBittorrent\" | .enable=true
      | setf(\"host\"; \"qbittorrent\") | setf(\"port\"; 8080)
      | setf(\"username\"; \"admin\") | setf(\"password\"; \"$QBIT_PASSWORD\")
      | setf(\"$catfield\"; \"$cat\")")
    api POST "$port" v3 "$key" downloadclient "$payload" >/dev/null && echo "download client: added"
  fi
}

wire_arr sonarr 8989 "$SONARR_API_KEY" /data/media/tv tv
wire_arr radarr 7878 "$RADARR_API_KEY" /data/media/movies movies

# --- Prowlarr -> Sonarr and Radarr (app sync) --------------------------------
log "prowlarr"
wait_http http://localhost:9696/api/v1/system/status "X-Api-Key: $PROWLARR_API_KEY"
papps=$(api GET 9696 v1 "$PROWLARR_API_KEY" applications)
pschema=$(api GET 9696 v1 "$PROWLARR_API_KEY" applications/schema)
for pair in "Sonarr sonarr 8989 $SONARR_API_KEY" "Radarr radarr 7878 $RADARR_API_KEY"; do
  set -- $pair
  if jq -e --arg n "$1" 'any(.[]; .name==$n)' <<<"$papps" >/dev/null; then
    echo "$1: already there"
  else
    payload=$(schema_payload "$pschema" "$1" "$setf
      .name=\"$1\" | .syncLevel=\"fullSync\"
      | setf(\"prowlarrUrl\"; \"http://prowlarr:9696\")
      | setf(\"baseUrl\"; \"http://$2:$3\") | setf(\"apiKey\"; \"$4\")")
    api POST 9696 v1 "$PROWLARR_API_KEY" applications "$payload" >/dev/null && echo "$1: added"
  fi
done

# --- Bazarr -> Sonarr and Radarr ---------------------------------------------
# Bazarr makes its own API key on first start (no env var). Read it from its
# config, then use its settings API (form fields), which rewrites config.yaml.
log "bazarr"
wait_http http://localhost:6767
BCONF=config/bazarr/config/config.yaml
for _ in $(seq 1 30); do sudo test -s "$BCONF" && break; sleep 2; done
BAZARR_KEY=$(sudo awk '/^auth:/{a=1} a&&/apikey:/{print $2; exit}' "$BCONF")
bstatus=$(curl -s -H "X-API-KEY: $BAZARR_KEY" http://localhost:6767/api/system/status)
if [[ $(jq -r '.data.sonarr_version // ""' <<<"$bstatus") != "" && $(jq -r '.data.radarr_version // ""' <<<"$bstatus") != "" ]]; then
  echo "already connected"
else
  curl -sf -X POST -H "X-API-KEY: $BAZARR_KEY" http://localhost:6767/api/system/settings \
    -F settings-general-use_sonarr=true -F settings-general-use_radarr=true \
    -F settings-sonarr-ip=sonarr -F settings-sonarr-port=8989 -F "settings-sonarr-apikey=$SONARR_API_KEY" \
    -F settings-radarr-ip=radarr -F settings-radarr-port=7878 -F "settings-radarr-apikey=$RADARR_API_KEY"
  echo "connected"
fi

# --- Jellyfin: first-run wizard and libraries --------------------------------
log "jellyfin"
JF=http://localhost:8096
JAUTH='MediaBrowser Client="odiseus-spike", Device="vm", DeviceId="odiseus-spike", Version="0.1"'
wait_http "$JF/System/Info/Public"
if [[ $(curl -s "$JF/System/Info/Public" | jq -r .StartupWizardCompleted) != true ]]; then
  curl -sf "$JF/Startup/User" >/dev/null   # must be read before it can be set
  curl -sf -X POST -H 'Content-Type: application/json' "$JF/Startup/Configuration" \
    --data '{"UICulture":"es-ES","MetadataCountryCode":"ES","PreferredMetadataLanguage":"es"}'
  curl -sf -X POST -H 'Content-Type: application/json' "$JF/Startup/User" \
    --data "{\"Name\":\"admin\",\"Password\":\"$JELLYFIN_PASSWORD\"}"
  curl -sf -X POST -H 'Content-Type: application/json' "$JF/Startup/RemoteAccess" \
    --data '{"EnableRemoteAccess":true,"EnableAutomaticPortMapping":false}'
  curl -sf -X POST "$JF/Startup/Complete"
  echo "wizard done"
else
  echo "wizard already done"
fi
JTOKEN=$(curl -sf -X POST -H 'Content-Type: application/json' -H "Authorization: $JAUTH" \
  "$JF/Users/AuthenticateByName" --data "{\"Username\":\"admin\",\"Pw\":\"$JELLYFIN_PASSWORD\"}" | jq -r .AccessToken)
JH="Authorization: $JAUTH, Token=\"$JTOKEN\""
libs=$(curl -sf -H "$JH" "$JF/Library/VirtualFolders")
for lib in "Movies movies /data/media/movies" "Shows tvshows /data/media/tv"; do
  set -- $lib
  if jq -e --arg n "$1" 'any(.[]; .Name==$n)' <<<"$libs" >/dev/null; then
    echo "library $1: already there"
  else
    curl -sf -X POST -H "$JH" -H 'Content-Type: application/json' \
      "$JF/Library/VirtualFolders?name=$1&collectionType=$2&refreshLibrary=false" \
      --data "{\"LibraryOptions\":{\"PathInfos\":[{\"Path\":\"$3\"}]}}"
    echo "library $1: added"
  fi
done

# --- Seerr -> Jellyfin, Sonarr, Radarr ---------------------------------------
log "seerr"
SR=http://localhost:5055/api/v1
JAR=$(mktemp); trap 'rm -f "$JAR"' EXIT
wait_http "$SR/status"
sj() { curl -sf -b "$JAR" -c "$JAR" -H 'Content-Type: application/json' "$@"; }
if [[ $(curl -s "$SR/settings/public" | jq -r .initialized) == true ]]; then
  echo "already initialized"
else
  # The first Jellyfin login creates the Seerr admin and stores the Jellyfin server.
  # Sending the server again later is refused ("hostname already configured"),
  # so a rerun logs in with the credentials only.
  if ! sj -X POST "$SR/auth/jellyfin" --data "{\"username\":\"admin\",\"password\":\"$JELLYFIN_PASSWORD\"}" >/dev/null 2>&1; then
    sj -X POST "$SR/auth/jellyfin" --data "{\"username\":\"admin\",\"password\":\"$JELLYFIN_PASSWORD\",
      \"hostname\":\"jellyfin\",\"port\":8096,\"useSsl\":false,\"urlBase\":\"\",
      \"email\":\"admin@odiseus.local\",\"serverType\":2}" >/dev/null
  fi
  for id in $(sj -X POST "$SR/settings/jellyfin/library/sync" | jq -r '.[] | select(.enabled|not) | .id'); do
    sj -X PUT "$SR/settings/jellyfin/library/$id" --data '{"enabled":true}' >/dev/null
  done
  echo "jellyfin libraries enabled"

  # Quality profile and root folder come from each app; take the first ones.
  for pair in "sonarr 8989 $SONARR_API_KEY /data/media/tv" "radarr 7878 $RADARR_API_KEY /data/media/movies"; do
    set -- $pair
    if sj "$SR/settings/$1" | jq -e 'length > 0' >/dev/null; then echo "$1: already there"; continue; fi
    prof=$(api GET "$2" v3 "$3" qualityprofile | jq '.[0] | {id, name}')
    body=$(jq -nc --arg n "$1" --arg k "$3" --arg d "$4" --argjson port "$2" --argjson p "$prof" '{
      name: $n, hostname: $n, port: $port, apiKey: $k, useSsl: false, baseUrl: "",
      activeProfileId: $p.id, activeProfileName: $p.name, activeDirectory: $d,
      is4k: false, isDefault: true, syncEnabled: true, preventSearch: false,
      minimumAvailability: "released", enableSeasonFolders: true, seriesType: "standard", animeSeriesType: "anime"}')
    sj -X POST "$SR/settings/$1" --data "$body" >/dev/null && echo "$1: added"
  done
  sj -X POST "$SR/settings/initialize" >/dev/null
  echo "initialized"
fi

log "done"
