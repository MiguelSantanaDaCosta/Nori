#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# Copyright (c) 2026 Nori contributors
# rede / bluetooth / bateria num JSON só.
net=off; sig=0
nmcli -t -f TYPE,STATE dev 2>/dev/null | grep -q '^wifi:connected' && net=wifi
# força do sinal (0-100) da rede em uso, para o ícone mudar de nível
[ "$net" = wifi ] && sig=$(nmcli -t -f IN-USE,SIGNAL dev wifi 2>/dev/null | awk -F: '$1=="*"{print $2; exit}')
sig=${sig:-0}
ssid=""
[ "$net" = wifi ] && ssid=$(nmcli -t -f ACTIVE,SSID dev wifi 2>/dev/null | sed -n 's/^yes://p' | head -n1)
sl=$(( sig / 25 )); [ "$sl" -gt 3 ] && sl=3      # nível do ícone do wifi: 0-3
[ "$net" = off ] && nmcli -t -f TYPE,STATE dev 2>/dev/null | grep -q '^ethernet:connected' && net=eth
bt=false; btc=0
bluetoothctl show 2>/dev/null | grep -q 'Powered: yes' && bt=true
# dispositivos conectados (fones, mouse…): o ícone muda quando há algum
[ "$bt" = true ] && btc=$(bluetoothctl devices Connected 2>/dev/null | grep -c '^Device')
bat=100; bl=10; chg=false; hasbat=false
b=$(ls -d /sys/class/power_supply/BAT* 2>/dev/null | head -n1)
if [ -n "$b" ]; then
  hasbat=true
  bat=$(<"$b/capacity")
  bl=$(( bat / 10 )); [ "$bl" -gt 10 ] && bl=10    # nível do ícone da bateria: 0-10
  case "$(<"$b/status")" in Charging|Full) chg=true;; esac
fi
# não incomodar (dunst) e caffeine (estado do serp): só viram ícone na barra enquanto estiverem ligados
dnd=false; [ "$(dunstctl is-paused 2>/dev/null)" = true ] && dnd=true
caf=false; cp="$(head -n1 "$HOME/.local/state/bspwm-serp/caffeine" 2>/dev/null)"
[ -n "$cp" ] && kill -0 "$cp" 2>/dev/null && caf=true
jq -cn --argjson dnd "$dnd" --argjson caf "$caf" --arg net "$net" --arg ssid "$ssid" --argjson sig "$sig" --argjson sl "$sl" --argjson bl "$bl" --argjson btc "$btc" --argjson bt "$bt" --argjson bat "$bat" --argjson chg "$chg" --argjson hasbat "$hasbat" \
  '{dnd:$dnd,caf:$caf,net:$net,ssid:$ssid,sig:$sig,sl:$sl,bl:$bl,btc:$btc,bt:$bt,bat:$bat,chg:$chg,hasbat:$hasbat}'
