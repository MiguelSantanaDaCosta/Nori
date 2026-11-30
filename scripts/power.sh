#!/usr/bin/env bash
SERP="$HOME/.config/bspwm-serp"
opts="󰌾  Bloquear\n󰍃  Sair\n󰜉  Reiniciar\n󰐥  Desligar"
choice="$(printf "$opts" | rofi -dmenu -i -p "" -theme "$SERP/rofi/power.rasi")"
case "$choice" in
  *Bloquear)  "$SERP/scripts/lock.sh" ;;
  *Sair)      bspc quit ;;
  *Reiniciar) systemctl reboot ;;
  *Desligar)  systemctl poweroff ;;
esac
