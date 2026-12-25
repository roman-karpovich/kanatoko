#!/bin/sh
# Puts version 1 with some state on a local network. Every account here is
# generated for the example and exists only on that network.
#
# Usage: ./setup.sh [http://localhost:8000]
set -eu
cd "$(dirname "$0")"

url="${1:-http://localhost:8000}"
STELLAR_CONFIG_HOME="$(mktemp -d)"
export STELLAR_CONFIG_HOME
trap 'rm -rf "$STELLAR_CONFIG_HOME"' EXIT

stellar network add example \
  --rpc-url "$url/rpc" \
  --network-passphrase "Standalone Network ; February 2017"
stellar keys generate admin
stellar keys generate alice
stellar keys generate bob
admin="$(stellar keys address admin)"
alice="$(stellar keys address alice)"
bob="$(stellar keys address bob)"
curl --fail --silent --show-error --output /dev/null "$url/friendbot?addr=$admin"

points="$(stellar contract deploy --quiet --network example --source admin \
  --wasm wasm/points_v1.wasm -- --admin "$admin")"
for award in "$alice 1200" "$bob 300" "$alice 50"; do
  stellar contract invoke --quiet --network example --source admin \
    --id "$points" -- award --to "${award% *}" --amount "${award#* }"
done

cat <<ENV
export POINTS=$points
export ALICE=$alice
export BOB=$bob
ENV
