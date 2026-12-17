#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# Copyright (c) 2026 Nori contributors
# ImageMagick 6 (Debian/Ubuntu antigos) só tem `convert`
command -v magick >/dev/null 2>&1 || magick() { convert "$@"; }
# Capturas (estilo Serpantinum): shot.sh [area|full|window] [--edit] [--video]
#   area   congela a tela e abre o overlay (selecionar/mover/redimensionar + barra: foto, vídeo, editar, QR)
#   full   tela inteira      window   janela em foco      stop   para a gravação
# Se uma gravação estiver em andamento, qualquer chamada a este script a PARA (como o original).
# Opções em `serp` → Capturas.
SERP="$HOME/.config/bspwm-serp"; S="$SERP/bin/serp"
STATE="$HOME/.local/state/bspwm-serp"; mkdir -p "$STATE"
PIDF="$STATE/recording.pid"; RECF="$STATE/recording"      # RECF = arquivo de saída (existe só gravando)
g() { "$S" get "screenshot.$1" 2>/dev/null; }

mode=area; edit=false; video=false
for a in "$@"; do case "$a" in
  area|full|window|stop) mode="$a" ;; --edit) edit=true ;; --video) video=true ;;
  *) echo "uso: shot.sh [area|full|window|stop] [--edit] [--video]"; exit 2 ;; esac; done

dir="$(g dir)"; dir="${dir/#\~/$HOME}"; dir="${dir:-$HOME/Pictures/Screenshots}"
vdir="$(g video_dir)"; vdir="${vdir/#\~/$HOME}"; vdir="${vdir:-$HOME/Videos}"
save="$(g save)"; copy="$(g copy)"; notify="$(g notify)"; cursor="$(g cursor)"; delay="$(g delay)"
on_release="$(g on_release)"; remember="$(g remember)"; fps="$(g video_fps)"
[ "$save" = true ] || [ "$copy" = true ] || save=true

say() { [ "$notify" = true ] && notify-send -a "$1" "${@:2}" 2>/dev/null; }
# notificação com ação "abrir pasta" (clicar abre a pasta; roda desacoplada)
say_open() { # $1 app  $2 título  $3 corpo  $4 ícone  $5 pasta
  [ "$notify" = true ] || return 0
  ( act="$(notify-send -a "$1" -i "$4" -h "string:image-path:$4" -A "default=Abrir pasta" -t 8000 "$2" "$3" 2>/dev/null)"
    [ -n "$act" ] && xdg-open "$5" >/dev/null 2>&1 ) >/dev/null 2>&1 &
  disown
}

# ── gravação em andamento: parar ────────────────────────────────────────────
stop_recording() {
  local pid out; pid="$(cat "$PIDF" 2>/dev/null)"; out="$(cat "$RECF" 2>/dev/null)"
  kill -INT "$pid" 2>/dev/null
  for _ in $(seq 1 50); do kill -0 "$pid" 2>/dev/null || break; sleep 0.1; done
  rm -f "$PIDF" "$RECF"
  if [ -s "$out" ]; then
    local th="$STATE/thumb.png"; ffmpeg -loglevel quiet -y -ss 0.5 -i "$out" -frames:v 1 "$th" 2>/dev/null
    say_open "Gravador de tela" "Gravação salva" "${out/#$HOME/~}" "${th:-video-x-generic}" "$(dirname "$out")"
  else
    say "Gravador de tela" -u critical "Erro" "Falha ao salvar o vídeo."
  fi
  "$S" hooks run recording-stop >/dev/null 2>&1
}
if [ -s "$PIDF" ] && kill -0 "$(cat "$PIDF")" 2>/dev/null; then stop_recording; exit 0; fi
rm -f "$PIDF" "$RECF"
[ "$mode" = stop ] && { echo "nenhuma gravação em andamento"; exit 0; }

tmp="$(mktemp --suffix=.png)"; full="$(mktemp --suffix=.png)"; trap 'rm -f "$tmp" "$full"' EXIT
curs=(-u); [ "$cursor" = true ] && curs=()
[ "${delay:-0}" -gt 0 ] && sleep "$delay"

# ── gravação de vídeo de uma região ─────────────────────────────────────────
record() { # x y w h desk mic
  local x=$1 y=$2 w=$3 h=$4 desk=$5 mic=$6 out
  w=$((w / 2 * 2)); h=$((h / 2 * 2))                       # encoders exigem dimensões pares
  mkdir -p "$vdir"; out="$vdir/$(date +%F_%H-%M-%S).mp4"
  local aud=(); [ "$desk" = 1 ] && aud+=(-a default_output); [ "$mic" = 1 ] && aud+=(-a default_input)
  if [ "$SERP_REC_BACKEND" != ffmpeg ] && command -v gpu-screen-recorder >/dev/null; then
    gpu-screen-recorder -w region -region "${w}x${h}+${x}+${y}" -f "${fps:-60}" "${aud[@]}" -c mp4 -cursor "$([ "$cursor" = true ] && echo yes || echo no)" -o "$out" >/dev/null 2>&1 &
  else
    local ain=(); [ "$desk" = 1 ] && ain=(-f pulse -i "$(pactl get-default-sink 2>/dev/null).monitor")
    ffmpeg -loglevel error -f x11grab -framerate "${fps:-30}" -video_size "${w}x${h}" -i "${DISPLAY:-:0}+${x},${y}" "${ain[@]}" -c:v libx264 -preset ultrafast -pix_fmt yuv420p "$out" >/dev/null 2>&1 &
  fi
  local pid=$!; echo "$pid" > "$PIDF"; echo "$out" > "$RECF"; disown
  sleep 0.8
  if ! kill -0 "$pid" 2>/dev/null; then rm -f "$PIDF" "$RECF"; say "Gravador de tela" -u critical "Erro" "O gravador não iniciou."; return 1; fi
  say "Gravador de tela" "Gravação iniciada" "Use o atalho de captura de novo para parar."
  "$S" hooks run recording-start >/dev/null 2>&1
}

# ── QR code ─────────────────────────────────────────────────────────────────
scan_qr() { # arquivo
  local txt; txt="$(zbarimg --raw -q "$1" 2>/dev/null | head -c 4000)"
  if [ -z "$txt" ]; then say "Captura de tela" "QR code" "Nenhum QR code encontrado."; return; fi
  printf '%s' "$txt" | xclip -selection clipboard
  ( act="$(notify-send -a "Captura de tela" -A "default=Abrir" -t 10000 "QR code (copiado)" "$txt" 2>/dev/null)"
    case "$txt" in http*|https*) [ -n "$act" ] && xdg-open "$txt" >/dev/null 2>&1 ;; esac ) >/dev/null 2>&1 &
  disown
}

# ── OCR: copia o texto da área (idioma: português + inglês se o tesseract tiver o "por") ──
scan_ocr() { # arquivo
  local langs="eng" hint=""
  tesseract --list-langs 2>/dev/null | grep -qx por && langs="por+eng" || hint=$'\n(para português: instale o pacote tesseract-data-por)'
  local txt; txt="$(magick "$1" -colorspace Gray -resize 200% -normalize png:- 2>/dev/null | tesseract - - -l "$langs" --psm 6 2>/dev/null | sed -e 's/[[:space:]]*$//' | cat -s)"
  txt="${txt#"${txt%%[![:space:]]*}"}"
  if [ -z "$txt" ]; then say "Captura de tela" "Texto" "Nenhum texto encontrado nessa área.$hint"; return; fi
  printf '%s' "$txt" | xclip -selection clipboard
  say "Captura de tela" "Texto copiado ($(printf '%s' "$txt" | wc -w) palavras)" "$(printf '%s' "$txt" | head -c 240)$hint"
}

geom_file="$STATE/last-geometry"
case "$mode" in
  full) maim "${curs[@]}" "$tmp" || exit 1; action=capture ;;
  window)
    id="$(xdotool getactivewindow 2>/dev/null)" || exit 1
    maim "${curs[@]}" -i "$id" "$tmp" || exit 1; action=capture ;;
  area)
    maim "${curs[@]}" "$full" || exit 1
    oargs=(--image "$full" --colors "$SERP/generated/palette.json")
    [ "$on_release" = true ] && oargs+=(--on-release)
    [ "$video" = true ] && oargs+=(--video)
    [ "$(g video_desktop_audio)" = true ] && oargs+=(--desk 1) || oargs+=(--desk 0)
    [ "$(g video_mic)" = true ] && oargs+=(--mic 1)
    command -v gpu-screen-recorder >/dev/null || command -v ffmpeg >/dev/null && oargs+=(--can-record)
    command -v zbarimg >/dev/null && oargs+=(--can-qr)
    command -v tesseract >/dev/null && oargs+=(--can-ocr)
    command -v satty >/dev/null && oargs+=(--can-edit)
    [ "$remember" = true ] && [ -s "$geom_file" ] && oargs+=(--geom "$(cat "$geom_file")")
    res="$(python3 "$SERP/scripts/shot_overlay.py" "${oargs[@]}" 2>/dev/null)" || exit 0     # Esc = cancelou
    read -r action x y w h extra <<<"$res"
    [ -z "$action" ] && exit 0
    echo "$x $y $w $h" > "$geom_file"
    if [ "$action" = record ]; then
      desk=1; mic=0; [[ "$extra" == *desk=0* ]] && desk=0; [[ "$extra" == *mic=1* ]] && mic=1
      "$S" set screenshot.video_desktop_audio "$([ $desk = 1 ] && echo true || echo false)" --no-apply >/dev/null 2>&1
      "$S" set screenshot.video_mic "$([ $mic = 1 ] && echo true || echo false)" --no-apply >/dev/null 2>&1
      sleep 0.3                                              # deixa o overlay sumir antes de gravar
      record "$x" "$y" "$w" "$h" "$desk" "$mic"; exit $?
    fi
    magick "$full" -crop "${w}x${h}+${x}+${y}" +repage "$tmp" || exit 1 ;;
esac
[ -s "$tmp" ] || exit 1

[ "$action" = qr ] && { scan_qr "$tmp"; exit 0; }
[ "$action" = ocr ] && { scan_ocr "$tmp"; exit 0; }
[ "$action" = edit ] && edit=true

out=""
if [ "$save" = true ] || [ "$edit" = true ]; then
  mkdir -p "$dir"; out="$dir/$(date +%F_%H-%M-%S).png"
fi
if [ "$edit" = true ] && command -v satty >/dev/null; then
  # satty salva/copia ao concluir; se for fechado sem salvar, nada é criado
  GSK_RENDERER=gl satty --filename "$tmp" --output-filename "$out" --init-tool brush \
    --copy-command "xclip -selection clipboard -t image/png" --early-exit >/dev/null 2>&1
  [ -s "$out" ] || exit 0
else
  [ "$save" = true ] && cp "$tmp" "$out"
  [ "$copy" = true ] && xclip -selection clipboard -t image/png < "$tmp"
fi
if [ -n "$out" ] && [ -s "$out" ]; then
  say_open "Captura de tela" "Captura salva" "Arquivo: ${out/#$HOME/~}"$'\n'"Pasta: ${dir/#$HOME/~}" "$out" "$dir"
else
  say "Captura de tela" "Captura copiada" "A imagem está na área de transferência."
fi
"$S" hooks run screenshot >/dev/null 2>&1
