#!/usr/bin/env bash
# install.sh [bspwm] [terminals] [gtk]   (sem argumentos = bspwm)
#   bspwm      liga ~/.config/bspwm -> este repo (backup do anterior)
#   terminals  adiciona include do tema em kitty e ghostty (backup antes)
#   gtk        liga gtk-3.0/gtk.css e gtk-4.0/gtk.css ao tema gerado (backup antes)
# Todo o resto (sxhkd, picom, eww, rofi, dunst) é chamado por caminho absoluto
# pelo bspwmrc, então não mexe em nenhuma config que o seu Hyprland use.
set -euo pipefail
SERP="$HOME/.config/bspwm-serp"
TS="$(date +%Y%m%d-%H%M%S)"
BK="$HOME/.config/bspwm-serp-backup-$TS"

backup() { [ -e "$1" ] || [ -L "$1" ] || return 0; mkdir -p "$BK"; mv "$1" "$BK/$(echo "$1" | tr / _)"; echo "backup: $1 -> $BK"; }
append_once() { grep -qF "$2" "$1" 2>/dev/null || { cp -n "$1" "$BK/$(echo "$1" | tr / _)" 2>/dev/null || true; printf '\n%s\n' "$2" >> "$1"; echo "ok: $1"; }; }

do_build() {
  chmod +x "$SERP/bspwm/bspwmrc" "$SERP"/scripts/*.sh "$SERP"/eww/scripts/*.sh "$SERP/install.sh"
  command -v cargo >/dev/null || { echo "cargo não encontrado (instale rust)"; exit 1; }
  (cd "$SERP/serp" && cargo build --release)
  mkdir -p "$SERP/bin"
  ln -sf "$SERP/serp/target/release/serp" "$SERP/bin/serp"
  mkdir -p "$HOME/.local/bin"
  ln -sf "$SERP/bin/serp" "$HOME/.local/bin/serp"
  "$SERP/bin/serp" apply --no-reload
  echo "ok: $SERP/bin/serp (gera as configs; rode 'serp' para configurar)"
}
do_bspwm() {
  do_build
  [ "$(readlink -f "$HOME/.config/bspwm" 2>/dev/null)" = "$SERP/bspwm" ] && { echo "bspwm já ligado"; return; }
  backup "$HOME/.config/bspwm"
  ln -s "$SERP/bspwm" "$HOME/.config/bspwm"
  echo "ok: ~/.config/bspwm -> $SERP/bspwm"
}
do_terminals() {
  mkdir -p "$BK"
  append_once "$HOME/.config/kitty/kitty.conf"   "include $SERP/generated/kitty-colors.conf"
  append_once "$HOME/.config/ghostty/config"     "config-file = $SERP/generated/ghostty-colors"
}
do_gtk() {
  for v in 3.0 4.0; do
    f="$HOME/.config/gtk-$v/gtk.css"
    [ "$(readlink -f "$f" 2>/dev/null)" = "$SERP/generated/gtk.css" ] && continue
    backup "$f"; ln -s "$SERP/generated/gtk.css" "$f"; echo "ok: $f"
  done
}

[ $# -eq 0 ] && set -- bspwm
for a in "$@"; do case "$a" in bspwm) do_bspwm;; terminals) do_terminals;; gtk) do_gtk;; *) echo "opção desconhecida: $a"; exit 1;; esac; done
echo "Pronto. Abra o configurador com: serp   (escolha um wallpaper em Tema > Escolher wallpaper)"
