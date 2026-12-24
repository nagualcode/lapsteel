#!/bin/bash
# Kauaitar · macOS uninstaller. The palm comes down.
rm -rf "$HOME/Library/Audio/Plug-Ins/Components/Kauaitar.component" \
       "$HOME/Library/Audio/Plug-Ins/VST3/Kauaitar.vst3" \
       "$HOME/Library/Audio/Plug-Ins/CLAP/Kauaitar.clap"
killall -9 AudioComponentRegistrar 2>/dev/null || true
echo "Kauaitar has gone back in its case. The tide has not noticed."
