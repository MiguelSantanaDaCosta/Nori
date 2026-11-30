#!/usr/bin/env bash
SERP="$HOME/.config/bspwm-serp"
pkill -x rofi && exit 0
exec rofi -show drun -theme "$SERP/rofi/launcher.rasi"
