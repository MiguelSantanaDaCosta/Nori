#!/usr/bin/env bash
case "$1" in
  wifi) if nmcli radio wifi | grep -q enabled; then nmcli radio wifi off; else nmcli radio wifi on; fi ;;
  bt)   if bluetoothctl show | grep -q 'Powered: yes'; then bluetoothctl power off; else bluetoothctl power on; fi ;;
esac
