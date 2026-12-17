#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# Copyright (c) 2026 Nori contributors
# Refaz as capturas do configurador (tui*.jpg, sons.jpg) e do `nori fetch` (fetch*.jpg/gif) em docs/screenshots/.
# Tudo num servidor X PRIVADO (Xvnc :9) e numa raiz temporária; usa NORI_DEMO=1 (o fetch mostra nori@desktop, não o seu usuário/host).
# Não toca na sua sessão. Precisa de: Xvnc, bspwm, bspc, alacritty, xdotool, xsetroot, ImageMagick (import/magick), o serp compilado.
#   scripts/docs-shots.sh [tui] [fetch]      (sem argumentos: os dois)
set -uo pipefail
R="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
OUT="$R/docs/screenshots"
for c in Xvnc bspwm bspc alacritty xdotool xsetroot import magick; do command -v "$c" >/dev/null || { echo "falta $c"; exit 1; }; done
[ -x "$R/bin/serp" ] || { echo "compile o serp primeiro (./install.sh ou cargo build --release)"; exit 1; }
W="$(mktemp -d)"; D=":59"; trap 'pkill -x Xvnc -u "$(id -u)" 2>/dev/null; rm -rf "$W"' EXIT
mkdir -p "$W/home" "$W/root/generated" "$W/g"
cp "$R/settings.example.toml" "$W/root/settings.toml"
cp "$R/generated/palette.json" "$R"/generated/nori*.png "$W/root/generated/" 2>/dev/null || true
printf '#!/bin/sh\nbspc monitor -d 1\nbspc config window_gap 0\nbspc config border_width 0\n' > "$W/rc"; chmod +x "$W/rc"
export HOME="$W/home" SERP_DIR="$W/root" SERP_NO_RELOAD=1 SERP_NO_THEMES=1 NORI_DEMO=1 COLORTERM=truecolor
unset XAUTHORITY
S="$R/bin/serp"

start_x() { Xvnc "$D" -geometry "$1" -depth 24 -SecurityTypes None -localhost yes -rfbport 5959 >/dev/null 2>&1 & sleep 2; export DISPLAY="$D"; xsetroot -solid '#12110c'; setsid bspwm -c "$W/rc" >/dev/null 2>&1 & sleep 1.5; }
stop_x() { pkill -x Xvnc -u "$(id -u)" 2>/dev/null; sleep 1; }
term() { # args... ; roda `alacritty -e ...` em segundo plano
  env -u GHOSTTY_RESOURCES_DIR -u TERM_PROGRAM TERM=alacritty setsid alacritty "$@" >/dev/null 2>&1 &
}

do_tui() {
  start_x 1600x900
  term -o 'font.size=10' -e "$S"; sleep 3
  local w; w="$(xdotool search --class Alacritty | head -1)"; xdotool windowfocus "$w"
  shot() { sleep 0.9; import -window root "$W/$1.png"; }
  cmd() { xdotool type --delay 45 ":tab $1"; xdotool key Return; }
  shot tui
  xdotool key slash; for k in b l o q; do sleep 0.25; xdotool key $k; done; shot tui-busca; xdotool key Escape; sleep 0.4
  cmd barra; shot tui-barra
  cmd notif; shot tui-notificacoes
  cmd sons; shot sons
  cmd terminal; xdotool key G; shot tui-fetch
  for f in tui tui-barra tui-busca tui-notificacoes tui-fetch sons; do magick "$W/$f.png" -resize '1600x>' -strip -quality 86 "$OUT/$f.jpg"; done
  stop_x
}

do_fetch() {
  start_x 1300x760
  # logo de exemplo (genérico, sem marca): anel hexagonal com um triângulo, fundo transparente
  [ -f "$OUT/logo-exemplo.png" ] || python3 - "$OUT/logo-exemplo.png" <<'PY'
import struct, zlib, math, sys
W = H = 240
def hexa(x, y, r):
    x = abs(x - W / 2); y = abs(y - H / 2)
    return y <= r * math.sqrt(3) / 2 and (math.sqrt(3) * x + y) <= r * math.sqrt(3)
def tri(x, y):
    cx, cy, s = W / 2, H / 2 + 8, 62
    a, b, c = (cx, cy - s), (cx - s * 0.95, cy + s * 0.75), (cx + s * 0.95, cy + s * 0.75)
    sg = lambda p1, p2, p3: (p1[0] - p3[0]) * (p2[1] - p3[1]) - (p2[0] - p3[0]) * (p1[1] - p3[1])
    p = (x, y); d = (sg(p, a, b), sg(p, b, c), sg(p, c, a))
    return not (any(v < 0 for v in d) and any(v > 0 for v in d))
rows = []
for y in range(H):
    r = bytearray([0])
    for x in range(W):
        on = (hexa(x, y, 112) and not hexa(x, y, 84)) or tri(x, y)
        if tri(x, y) and abs(x - W / 2) < 14 and abs(y - (H / 2 + 22)) < 14: on = False
        r += bytes([90, 170, 230, 255]) if on else bytes([0, 0, 0, 0])
    rows.append(bytes(r))
raw = b"".join(rows)
ch = lambda t, d: struct.pack(">I", len(d)) + t + d + struct.pack(">I", zlib.crc32(t + d) & 0xffffffff)
open(sys.argv[1], "wb").write(b"\x89PNG\r\n\x1a\n" + ch(b"IHDR", struct.pack(">IIBBBBB", W, H, 8, 6, 0, 0, 0)) + ch(b"IDAT", zlib.compress(raw)) + ch(b"IEND", b""))
PY
  run() { term -o 'window.dimensions.columns=108' -o 'window.dimensions.lines=33' -o 'font.size=11' -e sh -c "$1; sleep 40"; sleep 2.5; }
  closew() { pkill -x alacritty -u "$(id -u)"; sleep 0.6; }
  for v in "nori|$S fetch --once" "cores|$S fetch --once --style cores" "letras|$S fetch --once --style letras" "arch|$S fetch --once --logo arch" "custom|$S fetch --once --logo $OUT/logo-exemplo.png"; do
    n="${v%%|*}"; run "${v#*|}"; import -window root "$W/still_$n.png"; closew
  done
  for v in "nori|$S fetch --seconds 16" "cores|$S fetch --seconds 16 --style cores" "letras|$S fetch --seconds 16 --style letras" "arch|$S fetch --seconds 16 --logo arch"; do
    n="${v%%|*}"; run "${v#*|}"; mkdir -p "$W/g/$n"
    for i in $(seq -w 1 30); do import -window root "$W/g/$n/$i.png"; done; closew
  done
  stop_x
  for n in nori cores letras arch custom; do magick "$W/still_$n.png" -crop 1000x650+0+0 +repage "$W/c_$n.png"; done
  magick "$W/c_nori.png" -resize 1600x -strip -quality 86 "$OUT/fetch.jpg"
  magick "$W/c_custom.png" -resize 1600x -strip -quality 86 "$OUT/fetch-custom.jpg"
  magick \( \( "$W/c_nori.png" -resize 50% \) \( "$W/c_cores.png" -resize 50% \) +append \) \( \( "$W/c_letras.png" -resize 50% \) \( "$W/c_arch.png" -resize 50% \) +append \) -append -strip -quality 86 "$OUT/fetch-estilos.jpg"
  for n in nori cores letras arch; do
    ( cd "$W/g/$n" && for f in *.png; do magick "$f" -crop 1000x650+0+0 +repage -resize 720x -colors 48 "s_$f"; done
      magick -delay 7 -loop 0 s_*.png -layers Optimize "$W/fetch-$n.gif" )
  done
  cp "$W/fetch-nori.gif" "$OUT/fetch.gif"
  for n in cores letras arch; do cp "$W/fetch-$n.gif" "$OUT/fetch-$n.gif"; done
}

what=("$@"); [ "${#what[@]}" -gt 0 ] || what=(tui fetch)
for w in "${what[@]}"; do "do_$w"; done
echo "capturas atualizadas em $OUT"
