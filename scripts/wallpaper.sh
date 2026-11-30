#!/usr/bin/env bash
# wallpaper.sh restore | pick   (a lógica de tema vive no `serp`)
SERP="$HOME/.config/bspwm-serp"
SERPBIN="$SERP/bin/serp"
DIR="$("$SERPBIN" get theme.wallpaper_dir 2>/dev/null)"; DIR="${DIR/#\~/$HOME}"; DIR="${DIR:-$HOME/Pictures/Wallpapers}"
THUMBS="$HOME/.cache/bspwm-serp/thumbs"; mkdir -p "$THUMBS"

thumb() {
  local t; t="$THUMBS/$(md5sum <<<"$1" | cut -c1-16).png"
  [ -s "$t" ] || magick "$1[0]" -thumbnail 320x320^ -gravity center -extent 320x320 "$t" 2>/dev/null
  [ -s "$t" ] && printf '%s' "$t" || printf '%s' "$1"
}

case "$1" in
  restore)
    "$SERPBIN" wallpaper restore ;;
  pick)
    list="$(find "$DIR" -maxdepth 2 -type f \( -iname '*.jpg' -o -iname '*.jpeg' -o -iname '*.png' \) | sort)"
    [ -n "$list" ] || { notify-send "wallpaper" "nenhuma imagem em $DIR"; exit 1; }
    pick="$(while IFS= read -r f; do
              printf '%s\0icon\x1f%s\n' "$(basename "$f")" "$(thumb "$f")"
            done <<<"$list" | rofi -dmenu -i -show-icons -p "" -theme "$SERP/rofi/wallpaper.rasi")"
    [ -n "$pick" ] && "$SERPBIN" wallpaper set "$(grep -m1 -F "/$pick" <<<"$list")" ;;
  *) echo "uso: wallpaper.sh restore|pick" >&2; exit 1 ;;
esac
