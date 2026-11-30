#!/usr/bin/env bash
# rede / bluetooth / bateria num JSON só.
net=off
nmcli -t -f TYPE,STATE dev 2>/dev/null | grep -q '^wifi:connected' && net=wifi
[ "$net" = off ] && nmcli -t -f TYPE,STATE dev 2>/dev/null | grep -q '^ethernet:connected' && net=eth
bt=false
bluetoothctl show 2>/dev/null | grep -q 'Powered: yes' && bt=true
bat=100; chg=false; hasbat=false
b=$(ls -d /sys/class/power_supply/BAT* 2>/dev/null | head -n1)
if [ -n "$b" ]; then
  hasbat=true
  bat=$(<"$b/capacity")
  case "$(<"$b/status")" in Charging|Full) chg=true;; esac
fi
jq -cn --arg net "$net" --argjson bt "$bt" --argjson bat "$bat" --argjson chg "$chg" --argjson hasbat "$hasbat" \
  '{net:$net,bt:$bt,bat:$bat,chg:$chg,hasbat:$hasbat}'
