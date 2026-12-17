#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# Copyright (c) 2026 Nori contributors
# Chamado pelo dunst a cada notificação (script =): $1 app, $2 resumo, $3 corpo, $4 ícone, $5 urgência.
# Toca o som configurado em nori → Sons (notificação / crítica / bateria). Nunca atrasa nem trava o dunst.
exec "$HOME/.config/bspwm-serp/bin/serp" sound notify "$@" >/dev/null 2>&1 &
