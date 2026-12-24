#!/bin/bash
# Kauaitar · macOS installer. Jardim Sonoro, 2026.
set -e
DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
AU="$HOME/Library/Audio/Plug-Ins/Components"
VST3="$HOME/Library/Audio/Plug-Ins/VST3"
CLAP="$HOME/Library/Audio/Plug-Ins/CLAP"
mkdir -p "$AU" "$VST3" "$CLAP"
echo "Kauaitar: putting eight strings on somebody's lap…"
for b in Kauaitar.component:"$AU" Kauaitar.vst3:"$VST3" Kauaitar.clap:"$CLAP"; do
  name="${b%%:*}"; dest="${b#*:}"
  if [ -d "$DIR/$name" ]; then
    rm -rf "${dest:?}/$name"
    cp -R "$DIR/$name" "$dest/"
    xattr -cr "$dest/$name" 2>/dev/null || true
    echo "  -> $dest/$name"
  fi
done
killall -9 AudioComponentRegistrar 2>/dev/null || true
echo "Done. Restart your DAW and mind the bar, it rolls."
