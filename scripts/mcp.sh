#!/usr/bin/env bash
# Roept het MCP-endpoint van Pixelplein aan, voor de AI-moderator.
#
#   scripts/mcp.sh tools                      # welke tools er zijn
#   scripts/mcp.sh open_meldingen             # een tool zonder argumenten
#   scripts/mcp.sh lees_melding '{"id": 12}'  # een tool met argumenten (JSON)
#
# De sleutel komt uit PIXELPLEIN_AI_SLEUTEL. Staat die niet in de omgeving,
# dan gaat de vraag zonder sleutel: dat werkt als de proxy van de omgeving
# hem er als geheim bij zet. PIXELPLEIN_URL kiest een andere server.
set -euo pipefail

URL="${PIXELPLEIN_URL:-https://pixelplein.madebybob.dev}/mcp"
TOOL="${1:?gebruik: scripts/mcp.sh tools | TOOL [JSON-ARGUMENTEN]}"
ARGS="${2:-{\}}"

if [ "$TOOL" = tools ]; then
  BODY='{"jsonrpc":"2.0","id":1,"method":"tools/list"}'
else
  BODY=$(python3 -c 'import json,sys; print(json.dumps({"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":sys.argv[1],"arguments":json.loads(sys.argv[2])}}))' "$TOOL" "$ARGS")
fi

KOP=()
if [ -n "${PIXELPLEIN_AI_SLEUTEL:-}" ]; then
  KOP=(-H "Authorization: Bearer $PIXELPLEIN_AI_SLEUTEL")
fi

ANTWOORD=$(curl -sS --fail-with-body -X POST "$URL" -H 'Content-Type: application/json' "${KOP[@]}" --data "$BODY") || {
  echo "Het MCP-endpoint gaf een fout (sleutel goed? server bereikbaar?): $ANTWOORD" >&2
  exit 1
}

python3 -c '
import json, sys
v = json.loads(sys.argv[1])
if "error" in v:
    print("Fout:", v["error"].get("message")); sys.exit(1)
r = v["result"]
if "tools" in r:
    for t in r["tools"]:
        print("- " + t["name"] + ": " + t["description"])
else:
    print(("FOUT: " if r.get("isError") else "") + r["content"][0]["text"])
' "$ANTWOORD"
