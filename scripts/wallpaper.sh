#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# Copyright (c) 2026 Nori contributors
# ImageMagick 6 (Debian/Ubuntu antigos) só tem `convert`
command -v magick >/dev/null 2>&1 || magick() { convert "$@"; }
# wallpaper.sh restore | pick   (a lógica de tema vive no `serp`)
#
# pick: seletor em grade com miniaturas arredondadas.
#   Enter  aplica o wallpaper (dissolve e as cores mudam junto)    Alt+R  sorteia um
#   Alt+S  alterna a ordem: por nome / mais recentes primeiro       Esc    fecha
SERP="$HOME/.config/bspwm-serp"
SERPBIN="$SERP/bin/serp"
DIR="$("$SERPBIN" get theme.wallpaper_dir 2>/dev/null)"; DIR="${DIR/#\~/$HOME}"; DIR="${DIR:-$HOME/Pictures/Wallpapers}"
THUMBS="$HOME/.cache/bspwm-serp/thumbs"; mkdir -p "$THUMBS"
SORTF="$HOME/.local/state/bspwm-serp/wallpaper-sort"
export THUMBS

is_video() { case "${1,,}" in *.mp4|*.mkv|*.webm|*.mov|*.avi|*.gif) return 0 ;; *) return 1 ;; esac; }
thumb_path() { printf '%s/%s.png' "$THUMBS" "$(md5sum <<<"v2:$1" | cut -c1-16)"; }

# miniatura quadrada de 360 px com os cantos arredondados (transparentes): o rofi desenha o ícone como está
round_to() {   # round_to <saída.png>   (a imagem de entrada vem pelos argumentos seguintes)
  local out="$1"; shift
  magick "$@" -thumbnail 360x360^ -gravity center -extent 360x360 \
    \( +clone -alpha extract -draw "fill black polygon 0,0 0,40 40,0 fill white circle 40,40 40,0" \
       \( +clone -flip \) -compose Multiply -composite \( +clone -flop \) -compose Multiply -composite \) \
    -alpha off -compose CopyOpacity -composite "png:$out" 2>/dev/null
}
gen_thumb() {
  local f="$1" t; t="$(thumb_path "$f")"
  [ -s "$t" ] && return 0
  case "${f,,}" in
    *.mp4|*.mkv|*.webm|*.mov|*.avi|*.gif)
      ffmpeg -loglevel error -y -ss 1 -i "$f" -frames:v 1 -f image2pipe -vcodec png - 2>/dev/null | round_to "$t" png:- ;;
    *) round_to "$t" -define jpeg:size=720x720 "${f}[0]" ;;
  esac
}
export -f gen_thumb thumb_path is_video round_to

list_files() {
  if [ "$1" = recent ]; then
    find "$DIR" -maxdepth 2 -type f \( -iname '*.jpg' -o -iname '*.jpeg' -o -iname '*.png' -o -iname '*.webp' -o -iname '*.mp4' -o -iname '*.mkv' -o -iname '*.webm' -o -iname '*.mov' -o -iname '*.gif' \) -printf '%T@ %p\n' | sort -rn | cut -d' ' -f2-
  else
    find "$DIR" -maxdepth 2 -type f \( -iname '*.jpg' -o -iname '*.jpeg' -o -iname '*.png' -o -iname '*.webp' -o -iname '*.mp4' -o -iname '*.mkv' -o -iname '*.webm' -o -iname '*.mov' -o -iname '*.gif' \) | sort
  fi
}

case "$1" in
  restore)
    "$SERPBIN" wallpaper restore ;;
  pick)
    mode="$(cat "$SORTF" 2>/dev/null)"; [ "$mode" = recent ] || mode=name
    current="$(cat "$HOME/.local/state/bspwm-serp/wallpaper" 2>/dev/null)"
    while true; do
      mapfile -t files < <(list_files "$mode")
      [ "${#files[@]}" -gt 0 ] || { notify-send -a serp "Wallpapers" "Nenhuma imagem ou vídeo em $DIR"; exit 1; }
      # miniaturas que faltam, todas de uma vez (a primeira abertura leva alguns segundos; depois é instantâneo)
      missing=(); for f in "${files[@]}"; do [ -s "$(thumb_path "$f")" ] || missing+=("$f"); done
      if [ "${#missing[@]}" -gt 0 ]; then
        [ "${#missing[@]}" -gt 12 ] && notify-send -a serp -t 4000 "Wallpapers" "Preparando ${#missing[@]} miniaturas (só na primeira vez)…"
        printf '%s\0' "${missing[@]}" | xargs -0 -P "$(nproc)" -I{} bash -c 'gen_thumb "$1"' _ {}
      fi
      menu="$(mktemp)"
      for f in "${files[@]}"; do
          n="$(basename "$f")"; n="${n%.*}"
          [ "$f" = "$current" ] && n="● $n"
          is_video "$f" && n="▶ $n"
          t="$(thumb_path "$f")"; [ -s "$t" ] || t="$f"
          printf '%s\0icon\x1f%s\n' "$n" "$t"
      done > "$menu"
      sel=0; act=()
      for i in "${!files[@]}"; do [ "${files[$i]}" = "$current" ] && { sel=$i; act=(-a "$i"); }; done
      label=$([ "$mode" = recent ] && echo "mais recentes" || echo "por nome")
      pick="$(rofi -pid "${XDG_RUNTIME_DIR:-/tmp}/rofi-wallpaper.pid" -dmenu -i -show-icons -format i -p "󰸉  Wallpapers" \
                -selected-row "$sel" "${act[@]}" -no-custom \
                -mesg "<b>${#files[@]}</b> wallpapers · <b>Enter</b> aplica · <b>Alt+R</b> aleatório · <b>Alt+S</b> ordem: $label · <b>Esc</b> fecha" \
                -kb-custom-1 "Alt+r" -kb-custom-2 "Alt+s" \
                -theme "$SERP/rofi/wallpaper.rasi" < "$menu")"
      rc=$?
      rm -f "$menu"
      case $rc in
        0)  [ -n "$pick" ] && "$SERPBIN" wallpaper set "${files[$pick]}"; break ;;
        10) "$SERPBIN" wallpaper random; break ;;
        11) [ "$mode" = recent ] && mode=name || mode=recent
            mkdir -p "$(dirname "$SORTF")"; echo "$mode" > "$SORTF" ;;
        *)  break ;;
      esac
    done ;;
  *) echo "uso: wallpaper.sh restore|pick" >&2; exit 1 ;;
esac
