#!/usr/bin/env bash
# Emite {"v":NN,"m":bool} sempre que o PulseAudio/PipeWire muda.
emit() {
  jq -cn --argjson v "$(pamixer --get-volume 2>/dev/null || echo 0)" \
         --argjson m "$(pamixer --get-mute 2>/dev/null || echo false)" '{v:$v,m:$m}'
}
emit
pactl subscribe | grep --line-buffered "sink" | while read -r _; do emit; done
