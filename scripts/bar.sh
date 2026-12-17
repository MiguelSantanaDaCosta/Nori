#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# Copyright (c) 2026 Nori contributors
# (re)inicia o eww deste rice: barra e canvas (widgets atrás das janelas), conforme as configurações.
SERP="$HOME/.config/bspwm-serp"
SERPBIN="$SERP/bin/serp"
E=(eww -c "$SERP/eww")
want_bar=$("$SERPBIN" get bar.enabled 2>/dev/null)
want_canvas=$("$SERPBIN" get canvas.enabled 2>/dev/null)
bar_mon=$("$SERPBIN" get bar.monitor 2>/dev/null)
cv_mon=$("$SERPBIN" get canvas.monitor 2>/dev/null)

# índices de monitor como o eww/GDK os numera (ordem do xrandr --listmonitors)
primary_idx() { xrandr --listmonitors 2>/dev/null | awk 'NR>1 && /\+\*/ {gsub(":","",$1); print $1; exit}'; }
all_idx()     { xrandr --listmonitors 2>/dev/null | awk 'NR>1 {gsub(":","",$1); print $1}'; }
targets() {
  case "$1" in
    all) all_idx ;;
    primary|"") p=$(primary_idx); echo "${p:-0}" ;;
    *) echo "$1" ;;
  esac
}
"${E[@]}" kill 2>/dev/null; sleep 0.3
# o bspwm não devolve o padding reservado por docks que sumiram: zera antes de reabrir a barra
for m in $(bspc query -M 2>/dev/null); do
  for side in top right bottom left; do bspc config -m "$m" "${side}_padding" 0; done
done
[ "$want_bar" = true ] || [ "$want_canvas" = true ] || exit 0
"${E[@]}" daemon >/dev/null 2>&1
# Espera o daemon responder antes de abrir. `eww open` sem daemon pronto sobe um SEGUNDO servidor e os
# dois travam. O GTK só inicia quando o X está utilizável (com o VT do X em segundo plano ele
# bloqueia até você voltar), então a espera é generosa: ~90 s.
ok=""
for _ in $(seq 1 360); do
  if timeout 2 "${E[@]}" ping >/dev/null 2>&1; then ok=1; break; fi
  sleep 0.25
done
[ -n "$ok" ] || exit 1
if [ "$want_bar" = true ]; then
  for i in $(targets "$bar_mon"); do "${E[@]}" open topbar --screen "$i" --id "bar$i"; done
fi
if [ "$want_canvas" = true ]; then
  for i in $(targets "${cv_mon/all/primary}"); do "${E[@]}" open canvas --screen "$i" --id "canvas$i"; done
  # janela nova entra no topo da pilha: manda o canvas para o fundo (atrás das janelas)
  sleep 0.4
  for w in $(xdotool search --name 'Eww - canvas' 2>/dev/null); do xdotool windowlower "$w"; done
fi
