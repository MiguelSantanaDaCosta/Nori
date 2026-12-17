#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# Copyright (c) 2026 Nori contributors
# Simulações, num servidor X PRIVADO (Xvnc), do que o roteiro de validação física confere à mão:
#   1) bloqueio: uma área nova da tela (monitor plugado) fica coberta, nunca mostra o desktop;
#   2) central (Super+C) cabe em 1366×768 e em 1920×1080;
#   3) `serp display consolidate` preserva as janelas de um monitor que sumiu.
# NÃO substitui suspensão, HDMI real, PipeWire real: veja docs/manual/20-validacao-manual.md.
# Requer: Xvnc, bspwm, bspc, xdotool, xrandr, ImageMagick (import/magick), alacritty (só o caso 3).
set -uo pipefail
SRC="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
SERP="${SERP_BIN:-$SRC/serp/target/release/serp}"
for c in Xvnc bspwm bspc xdotool xrandr import magick; do command -v "$c" >/dev/null || { echo "pulado: falta $c"; exit 0; }; done
T="$(mktemp -d)"; D=":$((60 + $$ % 30))"
FAIL=0; XPID=""
t() { local name="$1"; shift; if "$@"; then printf '  ok   %s\n' "$name"; else printf '  FALHA %s\n' "$name"; FAIL=1; fi; }
cleanup() { [ -n "$XPID" ] && kill "$XPID" 2>/dev/null; jobs -p | xargs -r kill 2>/dev/null; rm -rf "$T"; }
trap cleanup EXIT
export HOME="$T/home" SERP_DIR="$T/root" SERP_NO_RELOAD=1 SERP_NO_THEMES=1 NORI_DEMO=1 DBUS_SESSION_BUS_ADDRESS=""
unset XAUTHORITY WAYLAND_DISPLAY
mkdir -p "$HOME" "$SERP_DIR"; cp "$SRC/settings.example.toml" "$SERP_DIR/settings.toml"
start_x() { Xvnc "$D" -geometry "$1" -depth 24 -SecurityTypes None -localhost yes -rfbport "$((5900 + ${D#:}))" >/dev/null 2>&1 & XPID=$!; sleep 1.5; export DISPLAY="$D"; }
stop_x() { kill "$XPID" 2>/dev/null; wait "$XPID" 2>/dev/null; XPID=""; sleep 0.5; }
px() { magick "$1" -format "%[pixel:p{$2,$3}]" info: 2>/dev/null; }   # cor de um pixel

# 1) bloqueio com a tela crescendo
c1() {
  start_x 1000x700; xsetroot -solid '#336699'
  "$SERP" lock >"$T/lock.log" 2>&1 & local lp=$!
  sleep 4
  import -window root "$T/l1.png"
  xrandr --fb 1500x700 >/dev/null 2>&1; sleep 1.2
  import -window root "$T/l2.png"
  local outside; outside="$(px "$T/l2.png" 1400 350)"
  kill "$lp" 2>/dev/null; stop_x
  # o desktop de teste é azul (#336699): a faixa nova NÃO pode ser dessa cor, e a tela inicial já estava coberta
  [ "$(px "$T/l1.png" 500 100)" != "srgb(51,102,153)" ] && [ "$outside" != "srgb(51,102,153)" ] && [ "$outside" != "srgb(0,0,0)" ]
}
t "bloqueio: área nova da tela fica coberta (nunca o desktop)" c1

# 2) central nas duas resoluções
center_fits() {
  local res="$1"; local h="${res#*x}"
  start_x "$res"
  "$SERP" center >"$T/cc.log" 2>&1 & local cp=$!
  local wid geo y hh
  for _ in $(seq 1 75); do wid="$(xdotool search --class SerpCC 2>/dev/null | head -1)"; [ -n "$wid" ] && break; sleep 0.2; done   # espera até 15 s (máquina carregada)
  sleep 0.3
  [ -n "$wid" ] || { kill "$cp" 2>/dev/null; stop_x; return 1; }
  geo="$(xdotool getwindowgeometry "$wid")"
  y="$(sed -n 's/.*Position: [0-9-]*,\([0-9-]*\).*/\1/p' <<<"$geo")"; hh="$(sed -n 's/.*Geometry: [0-9]*x\([0-9]*\).*/\1/p' <<<"$geo")"
  kill "$cp" 2>/dev/null; stop_x
  [ "$y" -ge 0 ] && [ "$((y + hh))" -le "$h" ]
}
t "central cabe em 1366×768" center_fits 1366x768
t "central cabe em 1920×1080" center_fits 1920x1080

# 3) monitor órfão no bspwm
c3() {
  command -v alacritty >/dev/null || return 0
  start_x 1920x1080
  printf '#!/bin/sh\nbspc monitor -d 1 2 3\n' > "$T/rc"; chmod +x "$T/rc"
  bspwm -c "$T/rc" >/dev/null 2>&1 & sleep 1.5
  bspc wm --add-monitor FAKE 800x600+1920+0; bspc monitor FAKE -d X1 X2
  for d in X1 X2; do bspc desktop "$d" -f; env -u GHOSTTY_RESOURCES_DIR TERM=alacritty alacritty >/dev/null 2>&1 & sleep 2.5; done
  local before after; before="$(bspc query -N -n .window | wc -l)"
  "$SERP" display consolidate; sleep 1
  after="$(bspc query -N -n .window | wc -l)"
  local mons; mons="$(bspc query -M --names | wc -l)"
  stop_x
  [ "$before" = 2 ] && [ "$after" = 2 ] && [ "$mons" = 1 ]
}
t "monitor que sumiu: janelas preservadas e monitor removido" c3
exit $FAIL
