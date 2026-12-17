#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# Copyright (c) 2026 Nori contributors
# "Artista — Título" da faixa atual (vazio se não houver player).
st=$(playerctl status 2>/dev/null)
[ "$st" = "Playing" ] || [ "$st" = "Paused" ] || { echo ""; exit 0; }
a=$(playerctl metadata artist 2>/dev/null); t=$(playerctl metadata title 2>/dev/null)
[ -n "$a" ] && echo "$a — $t" || echo "$t"
