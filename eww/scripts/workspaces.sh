#!/usr/bin/env bash
# Emite um array JSON dos workspaces 1-10 a cada evento do bspwm.
emit() {
  local focused occ
  focused="$(bspc query -D -d focused --names)"
  occ="$(bspc query -D -d .occupied --names | jq -R . | jq -cs .)"
  jq -cn --arg f "$focused" --argjson occ "${occ:-[]}" '
    [range(1;11) | tostring as $n
     | {id: $n, state: (if $n == $f then "focused"
                        elif ($occ | index($n)) then "occupied"
                        else "empty" end)}]'
}
emit
bspc subscribe desktop node_add node_remove node_transfer | while read -r _; do emit; done
