#!/usr/bin/env bash
# Desktop mínimo: roda quando o rice não pode subir. Garante terminal + atalhos básicos.
D="$(dirname "$0")"
bspc monitor -d 1 2 3 4 5 6 7 8 9 10
bspc config border_width 2; bspc config window_gap 8
xsetroot -solid '#1e1e2e' 2>/dev/null
SHELL=/bin/sh sxhkd -c "$D/fallback-sxhkdrc" &
for t in ghostty kitty alacritty xterm; do command -v $t >/dev/null && { $t & break; }; done
notify-send -u critical "serp: modo de emergência" "$1" 2>/dev/null &
wait
