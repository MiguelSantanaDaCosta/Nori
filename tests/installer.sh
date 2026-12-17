#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# Copyright (c) 2026 Nori contributors
# Testes de integração do instalador, num HOME descartável (nada toca a sua sessão):
#   instalar 2×, remover 2×, arquivos/links preexistentes, link trocado depois, falha no meio (rollback).
# Uso: tests/installer.sh
set -uo pipefail
SRC="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
T="$(mktemp -d)"; trap 'rm -rf "$T"' EXIT
FAIL=0
t() { local name="$1"; shift; if "$@"; then printf '  ok   %s\n' "$name"; else printf '  FALHA %s\n' "$name"; FAIL=1; fi; }

new_home() {
  H="$T/home$1"; rm -rf "$H"; mkdir -p "$H/.config" "$H/.local/bin" "$H/.local/state"
  R="$H/.config/bspwm-serp"; mkdir -p "$R"
  (cd "$SRC" && tar --exclude=./serp/target --exclude=./.git -cf - .) | tar -xf - -C "$R"
  mkdir -p "$R/serp/target/release" "$R/generated"
  cat > "$R/serp/target/release/serp" <<'FAKE'
#!/bin/sh
[ "$1" = apply ] && [ -n "$FAKE_FAIL" ] && exit 1
[ "$1" = apply ] && { mkdir -p "@ROOT@/generated"; : > "@ROOT@/generated/gtk.css"; : > "@ROOT@/generated/fastfetch.jsonc"; }
exit 0
FAKE
  sed -i "s#@ROOT@#$R#g" "$R/serp/target/release/serp"; chmod +x "$R/serp/target/release/serp"; cp "$R/settings.example.toml" "$R/settings.toml"
  export HOME="$H" XDG_STATE_HOME="$H/.local/state" NORI_SKIP_DEPS=1 NORI_FORCE_MISSING="" DISPLAY="" XAUTHORITY="" WAYLAND_DISPLAY="" DBUS_SESSION_BUS_ADDRESS=""
}
inst() { (cd "$R" && ./install.sh --no-build bspwm terminals gtk fastfetch >"$T/out.txt" 2>&1); }
unin() { (cd "$R" && ./install.sh --uninstall >"$T/out.txt" 2>&1); }
# retrato do HOME (fora da pasta do projeto): tipo, destino/conteúdo e permissão de cada item
snap() { (cd "$H" && find . -path ./.config/bspwm-serp -prune -o -path './.config/bspwm-serp-backup-*' -prune -o -path ./.local/state -prune -o -print | sort | while read -r f; do
  if [ -L "$f" ]; then echo "L $f -> $(readlink "$f")"; elif [ -d "$f" ]; then echo "D $f $(stat -c%a "$f")"; else echo "F $f $(stat -c%a "$f") $(sha256sum <"$f" | cut -c1-16)"; fi; done); }

preexistente() {
  mkdir -p "$H/.config/bspwm" "$H/.config/kitty" "$H/.config/gtk-3.0" "$H/.config/gtk-4.0" "$H/.config/fastfetch"
  echo "bspc monitor -d 1 2 3" > "$H/.config/bspwm/bspwmrc"
  printf 'font_size 12\nmap ctrl+t new_tab\n' > "$H/.config/kitty/kitty.conf"
  echo "body{}" > "$H/.config/gtk-3.0/gtk.css"; ln -s /nao/existe "$H/.config/gtk-4.0/gtk.css"      # arquivo + link quebrado
  echo '#!/bin/sh' > "$H/outro-programa"; ln -s "$H/outro-programa" "$H/.local/bin/nori"            # link de OUTRO programa
  echo "meu serp" > "$H/.local/bin/serp"; chmod 750 "$H/.local/bin/serp"                             # arquivo comum
}

t1() { new_home 1; preexistente; local a; a="$(snap)"; inst || return 1
  [ "$(readlink "$H/.config/bspwm")" = "$R/bspwm" ] && [ "$(readlink "$H/.local/bin/nori")" = "$R/bin/serp" ] || return 1
  grep -q "generated/kitty-colors.conf" "$H/.config/kitty/kitty.conf" || return 1
  unin || return 1; [ "$a" = "$(snap)" ] || { diff <(echo "$a") <(snap); return 1; }; }
t2() { new_home 2; preexistente; inst || return 1; local a; a="$(snap)"; inst || return 1; [ "$a" = "$(snap)" ] || return 1
  [ "$(grep -c 'kitty-colors' "$H/.config/kitty/kitty.conf")" = 1 ] || return 1
  compgen -G "$H/.config/bspwm-serp-backup-*/*_bspwm" >/dev/null || return 1; }
t3() { new_home 3; preexistente; local a; a="$(snap)"; inst && inst || return 1; unin && unin || return 1; [ "$a" = "$(snap)" ] || { diff <(echo "$a") <(snap); return 1; }
  inst || return 1; unin || return 1; [ "$a" = "$(snap)" ]; }
t4() { new_home 4; preexistente; inst || return 1
  rm "$H/.config/gtk-3.0/gtk.css"; ln -s /outro/lugar "$H/.config/gtk-3.0/gtk.css"             # trocado depois da instalação
  echo "# minha linha" >> "$H/.config/kitty/kitty.conf"
  unin || return 1
  [ "$(readlink "$H/.config/gtk-3.0/gtk.css")" = "/outro/lugar" ] || return 1                  # preservado
  grep -q "minha linha" "$H/.config/kitty/kitty.conf" && ! grep -q "kitty-colors" "$H/.config/kitty/kitty.conf" || return 1
  grep -q "preservado" "$T/out.txt"; }
t5() { new_home 5; preexistente; local a; a="$(snap)"; FAKE_FAIL=1 inst; local rc=$?; [ "$rc" -ne 0 ] || return 1   # apply falha no meio
  [ "$a" = "$(snap)" ] || { diff <(echo "$a") <(snap); return 1; }; }
t6() { new_home 6; preexistente; local a; a="$(snap)"; (cd "$R" && ./install.sh --dry-run --no-build bspwm terminals gtk fastfetch >/dev/null 2>&1); [ "$a" = "$(snap)" ] && [ ! -e "$H/.local/state/bspwm-serp/install.manifest" ]; }
t7() { new_home 7; local a; a="$(snap)"; unin || return 1; [ "$a" = "$(snap)" ]; }                # remover sem ter instalado nada
t8() { new_home 8; ln -s "$H/x" "$H/.local/bin/serp"; unin || return 1; [ -L "$H/.local/bin/serp" ]; }   # sem manifesto: link alheio fica

t "instalar e remover devolve o HOME idêntico (arquivos, links e permissões)" t1
t "instalar 2× não duplica nem sobrescreve o backup" t2
t "dois ciclos completos, duas remoções" t3
t "link trocado/arquivo editado depois da instalação é preservado" t4
t "falha no meio desfaz só a execução" t5
t "--dry-run não cria nada" t6
t "remover sem instalação não faz nada" t7
t "remoção sem manifesto preserva link de outro programa" t8
exit $FAIL
