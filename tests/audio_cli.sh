#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# Copyright (c) 2026 Nori contributors
# `serp audio` contra backends de mentira (wpctl e pactl falsos com estado em arquivo): up/down/toggle/status/watch, limites 0–100,
# "subir tira o mudo", escolha do backend e erro explícito sem nenhum. Não toca no som do seu sistema.
set -uo pipefail
SRC="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
SERP="${SERP_BIN:-$SRC/serp/target/release/serp}"
T="$(mktemp -d)"; trap 'kill $(jobs -p) 2>/dev/null; rm -rf "$T"' EXIT
FAIL=0
t() { local name="$1"; shift; if "$@"; then printf '  ok   %s\n' "$name"; else printf '  FALHA %s\n' "$name"; FAIL=1; fi; }
export HOME="$T/home"; mkdir -p "$HOME" "$T/wp" "$T/pa" "$T/none"
ST="$T/state"
mk_wpctl() {
  cat > "$T/wp/wpctl" <<'S'
#!/bin/bash
f="@ST@"; read -r vol mute < "$f"
case "$1" in
  get-volume) if [ "$vol" -ge 100 ]; then v="1.00"; else v="$(printf '0.%02d' "$vol")"; fi; echo "Volume: $v$([ "$mute" = 1 ] && echo ' [MUTED]')" ;;
  set-volume) if [ "$3" = "1.00" ]; then v=100; else v=$((10#${3#0.})); fi; echo "$v $mute" > "$f" ;;
  set-mute) case "$3" in toggle) m=$((1-mute)) ;; *) m=$3 ;; esac; echo "$vol $m" > "$f" ;;
esac
S
  sed -i "s#@ST@#$ST#" "$T/wp/wpctl"; chmod +x "$T/wp/wpctl"
}
mk_pactl() {
  cat > "$T/pa/pactl" <<'S'
#!/bin/bash
f="@ST@"; read -r vol mute < "$f"
case "$1" in
  get-sink-volume) echo "Volume: front-left: 1 /  ${vol}% / 0 dB,   front-right: 1 /  ${vol}% / 0 dB" ;;
  get-sink-mute) echo "Mute: $([ "$mute" = 1 ] && echo yes || echo no)" ;;
  set-sink-volume) echo "${3%\%} $mute" > "$f" ;;
  set-sink-mute) case "$3" in toggle) m=$((1-mute)) ;; *) m=$3 ;; esac; echo "$vol $m" > "$f" ;;
  subscribe) last=""; while true; do cur=$(cat "$f"); [ "$cur" != "$last" ] && { echo "Event 'change' on sink #1"; last="$cur"; }; sleep 0.1; done ;;
esac
S
  sed -i "s#@ST@#$ST#" "$T/pa/pactl"; chmod +x "$T/pa/pactl"
}
# PATH de base SÓ com utilitários básicos (nunca o wpctl/pactl reais do sistema: o teste não pode mexer no seu som)
BASE="$T/tools"; mkdir -p "$BASE"
for x in bash sh cat sed sleep head grep env printf echo date dirname; do p="$(command -v $x)" && ln -sf "$p" "$BASE/$x"; done
S() { env PATH="$1:$BASE" "$SERP" audio "${@:2}"; }

# wpctl: o fake só entende 0.NN (suficiente para 0–99) e 1.00
mk_wpctl; mk_pactl
w() { echo "50 0" > "$ST"; S "$T/wp" "$@"; }
c1() { w up 10 && [ "$(cat $ST)" = "60 0" ] && S "$T/wp" down 25 && [ "$(cat $ST)" = "35 0" ] && S "$T/wp" down 99 && [ "$(cat $ST)" = "0 0" ] && S "$T/wp" up 5 && [ "$(cat $ST)" = "5 0" ]; }
t "wpctl: up/down com limite inferior em 0" c1
c2() { echo "98 0" > "$ST"; S "$T/wp" up 5 && [ "$(cat $ST)" = "100 0" ]; }
t "wpctl: nunca passa de 100" c2
c3() { echo "40 0" > "$ST"; S "$T/wp" toggle && [ "$(cat $ST)" = "40 1" ] && [ "$(S "$T/wp" status)" = "󰝟 mudo" ] && S "$T/wp" up 5 && [ "$(cat $ST)" = "45 0" ]; }
t "wpctl: toggle muda o mudo e subir o tira" c3
c4() {
  echo "70 0" > "$ST"; [ "$(S "$T/wp" status --json)" = '{"v":70,"l":2,"m":false}' ] || return 1
  echo "40 1" > "$ST"; [ "$(S "$T/wp" status --json)" = '{"v":40,"l":1,"m":true}' ]
}
t "wpctl: status --json no formato da barra" c4
c5() { S "$T/wp" up abc 2>/dev/null && return 1; S "$T/wp" up -- -5 2>/dev/null && return 1; local o; o="$(S "$T/wp" voar 2>&1)"; grep -q "uso:" <<<"$o"; }
t "argumentos inválidos dão erro" c5

# pactl
p() { echo "50 0" > "$ST"; S "$T/pa" "$@"; }
c6() { p up 10 && [ "$(cat $ST)" = "60 0" ] && S "$T/pa" toggle && [ "$(cat $ST)" = "60 1" ] && [ "$(S "$T/pa" status --json)" = '{"v":60,"l":1,"m":true}' ] && S "$T/pa" up 5 && [ "$(cat $ST)" = "65 0" ]; }
t "pactl: up, toggle, status e desmudar ao subir" c6

# watch com eventos (pactl subscribe) e com sondagem (só wpctl)
c7() { echo "30 0" > "$ST"; ( exec env PATH="$T/pa:$BASE" "$SERP" audio watch --json ) > "$T/w.out" & local pid=$!; sleep 0.6; S "$T/pa" up 10 >/dev/null; sleep 0.8; kill $pid 2>/dev/null; wait $pid 2>/dev/null; [ "$(head -1 "$T/w.out")" = '{"v":30,"l":0,"m":false}' ] && grep -q '"v":40' "$T/w.out"; }
t "watch (pactl subscribe): estado inicial e atualização" c7
c8() { echo "30 0" > "$ST"; ( exec env PATH="$T/wp:$BASE" "$SERP" audio watch --json ) > "$T/w2.out" & local pid=$!; sleep 0.5; S "$T/wp" up 20 >/dev/null; sleep 1.6; kill $pid 2>/dev/null; wait $pid 2>/dev/null; [ "$(head -1 "$T/w2.out")" = '{"v":30,"l":0,"m":false}' ] && grep -q '"v":50' "$T/w2.out"; }
t "watch (só wpctl): sondagem detecta a mudança" c8
c9() { local o; o="$(env PATH="$T/none" "$SERP" audio status 2>&1)"; grep -q "nem wpctl nem pactl" <<<"$o"; }
t "sem backend: erro explícito" c9
c10() { sleep 0.5; local left; left="$(ps -eo args | grep -c "[/]tmp/tmp[^ ]*/\(pa\|wp\)/\(pactl\|wpctl\)")"; [ "$left" = 0 ]; }
t "nenhum processo falso fica para trás (watch e pactl subscribe morrem juntos)" c10
exit $FAIL
