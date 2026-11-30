#!/usr/bin/env bash
# bloqueio simples usando a cor de fundo do tema
SERP="$HOME/.config/bspwm-serp"
bg="$(grep -oE '#[0-9a-fA-F]{6}' "$SERP/generated/lock-color" 2>/dev/null | head -n1)"
exec i3lock -n -c "${bg#\#}"
