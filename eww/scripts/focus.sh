#!/usr/bin/env bash
# Título da janela em foco ({"t":"..."}); reemite quando o foco muda ou o título muda (aba do navegador etc.).
last=""
emit() {
  local id t j
  id=$(bspc query -N -n focused 2>/dev/null)
  t=""; [ -n "$id" ] && t=$(xdotool getwindowname "$id" 2>/dev/null)
  j=$(jq -cn --arg t "$t" '{t:$t}')
  [ "$j" != "$last" ] && { echo "$j"; last="$j"; }
}
emit
( while sleep 1.5; do emit; done ) & bg=$!
trap 'kill $bg 2>/dev/null' EXIT
bspc subscribe node_focus desktop_focus node_remove | while read -r _; do emit; done
