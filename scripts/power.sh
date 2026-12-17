#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# Copyright (c) 2026 Nori contributors
# Menu de energia: o painel do serp (com a Nori). Se ele não abrir, cai num menu simples em rofi.
SERP="$HOME/.config/bspwm-serp"
"$SERP/bin/serp" power && exit 0
opts="󰌾  Bloquear\n󰍃  Sair\n󰜉  Reiniciar\n󰐥  Desligar"
choice="$(printf "$opts" | rofi -dmenu -i -p "" -theme "$SERP/rofi/power.rasi")"
case "$choice" in
  *Bloquear)  "$SERP/scripts/lock.sh" ;;
  *Sair)      bspc quit ;;
  *Reiniciar) systemctl reboot ;;
  *Desligar)  systemctl poweroff ;;
esac
