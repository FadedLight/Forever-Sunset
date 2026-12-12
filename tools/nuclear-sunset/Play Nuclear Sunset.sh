#!/bin/sh
# Start Nuclear Sunset on NVForever (this fork's Linux build). Edit the two lines below, or set
# MO2 and PROFILE in the environment, then run it:  ./"Play Nuclear Sunset.sh"
#   MO2     = your Nuclear Sunset Mod Organizer 2 folder (the one that holds ModOrganizer.exe)
#   PROFILE = the MO2 profile to play, exactly as MO2 shows it (a folder under MO2/profiles)
# NVForever only reads these folders; nothing runs under Wine or Proton and MO2 need not be open.
# Anything after the script's name is passed on to nvforever (for example --console).
: "${MO2:=$HOME/Games/NuclearSunset}"
: "${PROFILE:=D - Hikikomori NVR High}"

here=$(cd "$(dirname "$0")" && pwd)
export NVF_REPORTS=0
: "${NVF_PLAY_SCRIPT_FUNCTIONS:=$here/schemas/script/functions.json}"
export NVF_PLAY_SCRIPT_FUNCTIONS

if [ ! -d "$MO2/profiles/$PROFILE" ]; then
    echo "MO2 profile not found: $MO2/profiles/$PROFILE" >&2
    echo "Set MO2 and PROFILE at the top of this script, or in the environment." >&2
    exit 1
fi
cd "$here" || exit 1
exec "$here/nvforever" --esm-schema "$here/schemas/fnv" --nif-schema "$here/schemas/nif" \
    --data "$MO2/[NoDelete] Stock New Vegas/Data" --mo2 "$MO2" --profile "$PROFILE" "$@"
