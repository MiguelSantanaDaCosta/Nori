#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# Copyright (c) 2026 Nori contributors
# Mede a central de controle (serp center) num X PRIVADO (Xvnc) com ferramentas SIMULADAS no PATH: nada da sua sessão é tocado.
# São dados simulados (os comandos de mentira só registram a chamada e podem demorar de propósito); NÃO é medição em hardware.
#   uso: tests/central_medicao.sh /caminho/do/serp [rótulo]      variáveis: DELAY (s de cada serviço, padrão 3) IDLE (s, 30) CYCLES (20)
# Saída: uma linha por medida, em formato de tabela (rótulo | medida | valor).
set -uo pipefail
BIN="${1:?uso: central_medicao.sh /caminho/do/serp [rótulo]}"; LABEL="${2:-$(basename "$(dirname "$BIN")")}"
DELAY="${DELAY:-3}"; IDLE="${IDLE:-30}"; CYCLES="${CYCLES:-20}"
for c in Xvnc xdotool; do command -v "$c" >/dev/null || { echo "falta $c (medição pulada)"; exit 77; }; done
W="$(mktemp -d)"; D=":56"; XP=""
cleanup() { [ -n "$XP" ] && kill "$XP" 2>/dev/null; sleep 0.3; rm -rf "$W"; }
trap cleanup EXIT
mkdir -p "$W/home" "$W/root/generated" "$W/tools" "$W/run"; chmod 700 "$W/run"
cp "$(dirname "$0")/../settings.example.toml" "$W/root/settings.toml"
LOG="$W/calls.log"; : > "$LOG"
# ferramentas de mentira: registram a chamada, esperam $FAKE_DELAY e devolvem uma saída plausível
mk() { printf '#!/bin/sh\necho "$(date +%%s.%%N) %s $*" >> "%s"\nsleep "$(cat %s/delay 2>/dev/null || echo 0)"\n%s\n' "$1" "$LOG" "$W" "$2" > "$W/tools/$1"; chmod +x "$W/tools/$1"; }
mk nmcli 'case "$*" in "radio wifi") echo enabled;; *) echo "yes:CasaTeste";; esac'
mk bluetoothctl 'case "$1" in show) echo "Powered: yes";; *) echo "Device AA:BB Fones";; esac'
mk wpctl 'echo "Volume: 0.50"'
mk pactl 'echo "[]"'
mk brightnessctl 'echo "intel,backlight,500,50%,1000"'
mk powerprofilesctl 'case "$1" in get) echo balanced;; list) printf "  performance:\n  balanced:\n  power-saver:\n";; esac'
mk playerctl 'true'
mk dunstctl 'case "$1" in is-paused) echo false;; history) echo "{\"type\":\"aa{sv}\",\"data\":[[]]}";; esac'
Xvnc "$D" -geometry 1366x768 -depth 24 -SecurityTypes None -localhost yes -rfbport 5956 >/dev/null 2>&1 & XP=$!
sleep 2
export DISPLAY="$D" HOME="$W/home" SERP_DIR="$W/root" XDG_RUNTIME_DIR="$W/run" SERP_NO_RELOAD=1 SERP_NO_THEMES=1 FAKE_DELAY="$DELAY"
unset XAUTHORITY WAYLAND_DISPLAY DBUS_SESSION_BUS_ADDRESS NORI_DEMO
export PATH="$W/tools:$PATH"
echo "$DELAY" > "$W/delay"
say() { printf '%-14s | %-52s | %s\n' "$LABEL" "$1" "$2"; }
now() { date +%s.%N; }
win() { xdotool search --classname serp-cc 2>/dev/null | head -1; }

# 1. tempo até a janela existir e resposta ao Esc, com TODOS os serviços demorando $DELAY s
: > "$LOG"
t0=$(now); "$BIN" center >/dev/null 2>&1 & P=$!
w=""; until [ -n "$w" ] || [ "$(echo "$(now) - $t0 > 60" | bc -l)" = 1 ]; do w="$(win)"; sleep 0.02; done
t1=$(now)
say "janela visível (serviços com ${DELAY}s cada)" "$(printf '%.2f' "$(echo "$t1 - $t0" | bc -l)") s"
sleep 0.15; xdotool key Escape; t2=$(now)
for _ in $(seq 1 600); do kill -0 "$P" 2>/dev/null || break; sleep 0.02; done
t3=$(now)
say "Esc → processo encerrado (após a janela)" "$(printf '%.2f' "$(echo "$t3 - $t2" | bc -l)") s"
wait "$P" 2>/dev/null

# 2. processos iniciados em IDLE s parado (serviços rápidos)
echo 0 > "$W/delay"; : > "$LOG"
"$BIN" center >/dev/null 2>&1 & P=$!
for _ in $(seq 1 100); do [ -n "$(win)" ] && break; sleep 0.05; done
sleep "$IDLE"; n_idle=$(wc -l < "$LOG")
say "processos iniciados em ${IDLE}s ocioso" "$n_idle"

# 3. durante um arraste de 5 s sobre o volume (wpctl leva 80 ms por chamada)
echo 0.08 > "$W/delay"; sleep 1; : > "$LOG"
w="$(win)"; eval "$(xdotool getwindowgeometry --shell "$w" 2>/dev/null)"; WX="${X:-0}"; WY="${Y:-0}"
# o deslizador de volume fica abaixo dos cartões: y ≈ 74 (cabeçalho) + 122 (mídia) + 3 linhas de cartões
VY=$((WY + 74 + 18 + 104 + 12 + 3 * 62 + 2 * 10 + 16 + 20)); x0=$((WX + 80))
xdotool mousemove "$x0" "$VY" mousedown 1
t0=$(now); i=0
while [ "$(echo "$(now) - $t0 < 5" | bc -l)" = 1 ]; do i=$((i + 1)); xdotool mousemove $((x0 + (i * 3) % 220)) "$VY"; sleep 0.01; done
xdotool mouseup 1; sleep 1
say "'wpctl set-volume' durante 5 s de arraste" "$(grep -c 'wpctl set-volume' "$LOG")  (movimentos do mouse: $i)"
say "total de processos no arraste (inclui leituras)" "$(wc -l < "$LOG")"
xdotool key Escape; for _ in $(seq 1 200); do kill -0 "$P" 2>/dev/null || break; sleep 0.02; done
wait "$P" 2>/dev/null

# 4. 20 ciclos de abrir/fechar com serviços lentos: o que sobra
echo 2 > "$W/delay"
for _ in $(seq 1 "$CYCLES"); do
  "$BIN" center >/dev/null 2>&1 & P=$!
  for _ in $(seq 1 100); do [ -n "$(win)" ] && break; sleep 0.02; done
  sleep 0.1; xdotool key Escape
  for _ in $(seq 1 300); do kill -0 "$P" 2>/dev/null || break; sleep 0.02; done
  kill "$P" 2>/dev/null; wait "$P" 2>/dev/null
done
sleep 1
left_serp=$(ps -u "$(id -u)" -o comm=,args= | awk -v b="$BIN" '$1=="serp" && index($0,"center") {n++} END {print n+0}')
left_tools=$(ps -u "$(id -u)" -o args= | awk -v d="$W/tools" 'index($0,d) {n++} END {print n+0}')
say "após ${CYCLES} aberturas/fechamentos: serp center vivos" "$left_serp"
say "após ${CYCLES} aberturas/fechamentos: comandos filhos vivos (1 s depois)" "$left_tools"
sleep $((DELAY + 1))
left_tools2=$(ps -u "$(id -u)" -o args= | awk -v d="$W/tools" 'index($0,d) {n++} END {print n+0}')
say "…e ${DELAY}+1 s depois" "$left_tools2"
