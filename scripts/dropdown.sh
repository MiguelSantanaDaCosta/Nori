#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# Copyright (c) 2026 Nori contributors
# Terminal suspenso (estilo Quake): um atalho faz ele descer do topo e subir de novo; o terminal continua rodando escondido.
#   1ª vez abre · de novo esconde · escondido/em outro workspace: traz para o atual
# Largura e altura: NORI_DROP_W (padrão 100%) e NORI_DROP_H (padrão 45%) do monitor em foco.
SERP="$HOME/.config/bspwm-serp"; S="$SERP/bin/serp"; CLASS=nori.dropdown   # com ponto: o ghostty ignora --class sem ponto (precisa ser um app-id válido)
PCT_W=${NORI_DROP_W:-100}; PCT_H=${NORI_DROP_H:-45}

geometry() {   # x y w h do monitor em foco, abaixo da barra e com uma folga
  read -r mx my mw mh < <(bspc query -T -m focused | jq -r '.rectangle | "\(.x) \(.y) \(.width) \(.height)"')
  gap="$("$S" get appearance.gap 2>/dev/null || echo 8)"; [[ "$gap" =~ ^[0-9]+$ ]] || gap=8
  top=0
  if [ "$("$S" get bar.enabled 2>/dev/null)" = true ] && [ "$("$S" get bar.position 2>/dev/null)" = top ]; then
    top=$(( $("$S" get bar.margin 2>/dev/null || echo 0) + $("$S" get bar.width 2>/dev/null || echo 28) ))
  fi
  w=$(( mw * PCT_W / 100 - 2 * gap )); h=$(( (mh - top) * PCT_H / 100 ))
  x=$(( mx + (mw - w) / 2 )); y=$(( my + top + gap ))
}

# a janela do terminal que o bspwm conhece (alguns terminais criam uma janela X auxiliar com o mesmo nome)
id=""
for cand in $(xdotool search --classname "$CLASS" 2>/dev/null) $(xdotool search --class "$CLASS" 2>/dev/null); do
  [ -n "$(bspc query -N -n "$(printf '0x%08x' "$cand")" 2>/dev/null)" ] && { id="$cand"; break; }
done
if [ -n "$id" ]; then
  n="$(printf '0x%08x' "$id")"
  geometry
  if [ -n "$(bspc query -N -n "$n.hidden" 2>/dev/null)" ]; then
    bspc node "$n" -d focused -g hidden=off -f
    bspc node "$n" -t floating; xdotool windowsize "$id" "$w" "$h" windowmove "$id" "$x" "$y"
  elif [ -n "$(bspc query -N -n "$n.focused" 2>/dev/null)" ]; then
    bspc node "$n" -g hidden=on                    # o picom anima o "hide"
  else
    bspc node "$n" -d focused -f; xdotool windowsize "$id" "$w" "$h" windowmove "$id" "$x" "$y"
  fi
  exit 0
fi

term="$("$S" get terminal.command 2>/dev/null)"; term="${term:-ghostty}"
geometry
# a regra casa pela classe E pela instância (cada terminal grava o nome num dos dois); sticky = acompanha você nos workspaces
for pat in "$CLASS" "*:$CLASS"; do
  bspc rule -r "$pat" >/dev/null 2>&1
  bspc rule -a "$pat" state=floating focus=on rectangle="${w}x${h}+${x}+${y}"
done
case "$(basename "$term")" in
  ghostty)         setsid -f "$term" --class="$CLASS" --gtk-single-instance=false >/dev/null 2>&1 ;;
  kitty|alacritty) setsid -f "$term" --class "$CLASS" >/dev/null 2>&1 ;;
  foot)            setsid -f "$term" --app-id "$CLASS" >/dev/null 2>&1 ;;
  *)               setsid -f "$term" -name "$CLASS" >/dev/null 2>&1 ;;
esac
