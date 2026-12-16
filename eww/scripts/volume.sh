#!/usr/bin/env bash
# Emite {"v":NN,"l":nível 0-2,"m":bool} sempre que o PulseAudio/PipeWire muda.
emit() {
  local v; v=$(pamixer --get-volume 2>/dev/null || echo 0); [ -n "$v" ] || v=0
  local l=$(( v / 34 )); [ "$l" -gt 2 ] && l=2          # nível do ícone: 0 baixo, 1 médio, 2 alto
  jq -cn --argjson v "$v" --argjson l "$l" \
         --argjson m "$(pamixer --get-mute 2>/dev/null || echo false)" '{v:$v,l:$l,m:$m}'
}
emit
pactl subscribe | grep --line-buffered "sink" | while read -r _; do emit; done
