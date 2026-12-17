#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# Copyright (c) 2026 Nori contributors
# Emite o estado dos workspaces 1-10 a cada evento do bspwm. Sem jq e com 2 chamadas ao bspc: a barra
# precisa acompanhar a troca na hora (cada processo a mais atrasava o destaque).
emit() {
  local f occ n st out="["
  f=$(bspc query -D -d focused --names)
  occ=" $(bspc query -D -d .occupied --names | tr '\n' ' ') "
  for n in 1 2 3 4 5 6 7 8 9 10; do
    if [ "$n" = "$f" ]; then st=focused
    elif [[ "$occ" == *" $n "* ]]; then st=occupied
    else st=empty; fi
    out+="{\"id\":\"$n\",\"state\":\"$st\"},"
  done
  echo "${out%,}]"
}
emit
bspc subscribe desktop node_add node_remove node_transfer node_state | while read -r _; do emit; done
