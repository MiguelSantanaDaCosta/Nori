#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# Copyright (c) 2026 Nori contributors
# O que o terminal executa no lugar do shell quando "Uma sessão por terminal" (nori → Tmux) está ligado:
# uma sessão NOVA do tmux só deste terminal, que se destrói (com as janelas) quando o terminal fecha.
# Nunca deixa o terminal sem shell: se o serp ou o tmux faltarem, abre o shell normal.
SERP="$HOME/.config/bspwm-serp"
[ -x "$SERP/bin/serp" ] && exec "$SERP/bin/serp" tmux shell
exec "${SHELL:-/bin/sh}" -l
