#!/usr/bin/env bash
# Terminal flutuante com o `serp` aberto, como um "toggle": 1ª vez abre, depois esconde/mostra (continua rodando).
SERP="$HOME/.config/bspwm-serp"; S="$SERP/bin/serp"; CLASS=serp-settings
W=${SERP_TERM_W:-980}; H=${SERP_TERM_H:-620}

# o nome fica na INSTÂNCIA do WM_CLASS em alguns terminais e na CLASSE em outros: procura nos dois
id="$(xdotool search --classname "$CLASS" 2>/dev/null | head -n1)"
[ -n "$id" ] || id="$(xdotool search --class "$CLASS" 2>/dev/null | head -n1)"
if [ -n "$id" ]; then
  n="$(printf '0x%08x' "$id")"
  # escondida → mostra aqui e foca; em foco → esconde; em outro lugar/workspace → traz para o atual
  if [ -n "$(bspc query -N -n "$n.hidden" 2>/dev/null)" ]; then
    bspc node "$n" -d focused -g hidden=off -f
  elif [ -n "$(bspc query -N -n "$n.focused" 2>/dev/null)" ]; then
    bspc node "$n" -g hidden=on
  else
    bspc node "$n" -d focused -f
  fi
  exit 0
fi

term="$("$S" get terminal.command 2>/dev/null)"; term="${term:-ghostty}"
# posição centralizada no monitor em foco
read -r mx my mw mh < <(bspc query -T -m focused | jq -r '.rectangle | "\(.x) \(.y) \(.width) \(.height)"')
[ "$W" -gt "$mw" ] && W=$((mw - 40)); [ "$H" -gt "$mh" ] && H=$((mh - 40))
x=$((mx + (mw - W) / 2)); y=$((my + (mh - H) / 2))
# regra para casar pela classe E pela instância (cada terminal grava o nome em um dos dois); troca a anterior
for pat in "$CLASS" "*:$CLASS"; do
  bspc rule -r "$pat" >/dev/null 2>&1
  bspc rule -a "$pat" state=floating focus=on rectangle="${W}x${H}+${x}+${y}"
done
case "$(basename "$term")" in
  ghostty)         setsid -f "$term" --class="$CLASS" -e "$S" ;;
  kitty|alacritty) setsid -f "$term" --class "$CLASS" -e "$S" ;;
  foot)            setsid -f "$term" --app-id "$CLASS" "$S" ;;
  *)               setsid -f "$term" -name "$CLASS" -e "$S" ;;
esac
