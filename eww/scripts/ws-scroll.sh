#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# Copyright (c) 2026 Nori contributors
# Rolar sobre os workspaces da barra: para cima = anterior, para baixo = próximo (com deslize).
# Ignora rolagens muito próximas (touchpads mandam dezenas de eventos por gesto).
lock="${XDG_RUNTIME_DIR:-/tmp}/serp-ws-scroll"
now=$(date +%s%N); last=$(cat "$lock" 2>/dev/null || echo 0)
[ $(( (now - last) / 1000000 )) -lt 180 ] && exit 0
echo "$now" > "$lock"
case "$1" in
  up)   exec "$HOME/.config/bspwm-serp/bin/serp" ws prev ;;
  *)    exec "$HOME/.config/bspwm-serp/bin/serp" ws next ;;
esac
