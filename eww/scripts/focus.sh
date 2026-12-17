#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# Copyright (c) 2026 Nori contributors
# Título da janela em foco ({"t":"..."}); reemite quando o foco muda ou o título muda (aba do navegador etc.).
# Sem jq: o JSON é montado aqui mesmo (um processo a menos por troca de janela = a barra acompanha na hora).
last=""
emit() {
  local id t j
  id=$(bspc query -N -n focused 2>/dev/null)
  t=""; [ -n "$id" ] && t=$(xdotool getwindowname "$id" 2>/dev/null)
  t=${t//\\/\\\\}; t=${t//\"/\\\"}; t=${t//$'\t'/ }; t=${t//$'\n'/ }; t=${t//$'\r'/ }
  j="{\"t\":\"$t\"}"
  [ "$j" != "$last" ] && { echo "$j"; last="$j"; }
}
emit
( while sleep 1; do emit; done ) & bg=$!
trap 'kill $bg 2>/dev/null' EXIT
bspc subscribe node_focus desktop_focus node_remove node_add | while read -r _; do emit; done
