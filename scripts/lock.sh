#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# Copyright (c) 2026 Nori contributors
# Bloqueio temático (wallpaper desfocado + relógio). Fica em primeiro plano: o xss-lock precisa disso.
# Se o serp falhar, cai no i3lock com a cor sólida do tema (nunca deixa a tela sem bloqueio).
#
# xss-lock -l entrega o descritor XSS_SLEEP_LOCK_FD: o sistema só suspende quando TODAS as cópias dele forem fechadas.
# O serp fecha a dele (e cria $NORI_LOCK_READY) assim que a tela está protegida; este script fecha a sua cópia nesse momento,
# e não só quando o bloqueio termina. Se o serp falhar antes, o i3lock sobe e só então a cópia é solta.
SERP="$HOME/.config/bspwm-serp"
FD="${XSS_SLEEP_LOCK_FD:-}"
case "$FD" in ''|*[!0-9]*) FD="" ;; esac
release() { [ -n "$FD" ] && { eval "exec $FD>&-"; FD=""; unset XSS_SLEEP_LOCK_FD; }; return 0; }

if [ -x "$SERP/bin/serp" ]; then
  ready="${XDG_RUNTIME_DIR:-/tmp}/nori-lock-ready.$$"
  rm -f "$ready"
  NORI_LOCK_READY="$ready" "$SERP/bin/serp" lock &
  pid=$!
  while kill -0 "$pid" 2>/dev/null && [ ! -e "$ready" ]; do sleep 0.05; done
  [ -e "$ready" ] && release
  wait "$pid"; rc=$?
  rm -f "$ready"
  [ "$rc" -eq 0 ] && exit 0
fi

# plano B: i3lock simples com a cor do tema
bg="$(grep -oE '#[0-9a-fA-F]{6}' "$SERP/generated/lock-color" 2>/dev/null | head -n1)"
if ! command -v i3lock >/dev/null 2>&1; then
  echo "nori-lock: nem o serp nem o i3lock estão disponíveis: NÃO há bloqueador de tela" >&2
  command -v notify-send >/dev/null 2>&1 && notify-send -u critical "Nori" "Sem bloqueador de tela (instale o i3lock)" || true
  exit 127
fi
# o i3lock NÃO herda o descritor (senão ele o seguraria até o desbloqueio)
if [ -n "$FD" ]; then eval "i3lock -n -c '${bg#\#}' $FD>&- &"; else i3lock -n -c "${bg#\#}" & fi
pid=$!
sleep 0.4                     # dá tempo de o i3lock cobrir a tela antes de liberar a suspensão
kill -0 "$pid" 2>/dev/null || { echo "nori-lock: o i3lock não iniciou" >&2; exit 1; }
release
wait "$pid"
