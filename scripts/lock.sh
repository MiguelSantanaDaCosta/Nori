#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# Copyright (c) 2026 Nori contributors
# Bloqueio temático (wallpaper desfocado + relógio). Fica em primeiro plano: o xss-lock precisa disso.
# Se o i3lock-color ou o serp falharem, cai na cor sólida do tema (nunca deixa a tela sem bloqueio).
SERP="$HOME/.config/bspwm-serp"
[ -x "$SERP/bin/serp" ] && "$SERP/bin/serp" lock && exit 0
bg="$(grep -oE '#[0-9a-fA-F]{6}' "$SERP/generated/lock-color" 2>/dev/null | head -n1)"
exec i3lock -n -c "${bg#\#}"
