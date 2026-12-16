#!/usr/bin/env bash
# launcher.sh [calc]: apps (drun) e, com Ctrl+Tab, a calculadora. `calc` abre direto na calculadora.
SERP="$HOME/.config/bspwm-serp"
pkill -x rofi && exit 0
if [ "$("$SERP/bin/serp" get launcher.calculator 2>/dev/null)" = true ]; then
  modi="drun,calc:$SERP/bin/serp calc rofi"
  [ "$1" = calc ] && show=calc || show=drun
  exec rofi -modi "$modi" -show "$show" -theme "$SERP/rofi/launcher.rasi"
fi
exec rofi -show drun -theme "$SERP/rofi/launcher.rasi"
