#!/bin/bash
# Lapsteel · macOS uninstaller. The palm comes down.
rm -rf "$HOME/Library/Audio/Plug-Ins/Components/Lapsteel.component" \
       "$HOME/Library/Audio/Plug-Ins/VST3/Lapsteel.vst3" \
       "$HOME/Library/Audio/Plug-Ins/CLAP/Lapsteel.clap"
killall -9 AudioComponentRegistrar 2>/dev/null || true
echo "Lapsteel has gone back in its case. The tide has not noticed."
