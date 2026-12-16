#!/usr/bin/env bash
# launcher.sh [modo]: apps (drun) e, com Ctrl+Tab, calculadora, janelas, ssh, emoji, arquivos e web.
#   modos: calc · janelas · servidores · emoji · arquivos · web   (sem argumento abre nos apps)
SERP="$HOME/.config/bspwm-serp"; S="$SERP/bin/serp"
pkill -x rofi && exit 0
modi="drun"
[ "$("$S" get launcher.calculator 2>/dev/null)" = true ] && modi+=",calc:$S calc rofi"
if [ "$("$S" get launcher.extra_modes 2>/dev/null)" = true ]; then
  modi+=",janelas:$S launch win,servidores:$S launch ssh,emoji:$S launch emoji,arquivos:$S launch files,web:$S launch web"
fi
show="${1:-drun}"
case ",$modi," in *",$show:"*|*",$show,"*) ;; *) show=drun ;; esac
exec rofi -modi "$modi" -show "$show" -theme "$SERP/rofi/launcher.rasi"
