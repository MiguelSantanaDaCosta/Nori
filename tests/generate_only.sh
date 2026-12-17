#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# Copyright (c) 2026 Nori contributors
# `serp apply --generate-only` não pode alterar NADA fora da raiz escolhida (Neovim, VS Code, Qt, GTK, cache, estado, hooks).
# `--no-reload`, ao contrário, ainda grava os temas nos aplicativos: o teste confirma a diferença.
set -uo pipefail
SRC="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
SERP="${SERP_BIN:-$SRC/serp/target/release/serp}"
T="$(mktemp -d)"; trap 'rm -rf "$T"' EXIT
FAIL=0
export HOME="$T/home" SERP_DIR="$T/root" DISPLAY="" XAUTHORITY="" WAYLAND_DISPLAY="" DBUS_SESSION_BUS_ADDRESS=""
unset SERP_NO_THEMES SERP_NO_RELOAD
mkdir -p "$HOME/.config/nvim" "$HOME/.config/Code/User" "$HOME/.config/qt6ct" "$HOME/.config/qt5ct" "$HOME/.config/gtk-3.0" "$HOME/.cache" "$HOME/.local/state" "$SERP_DIR/hooks"
cp "$SRC/settings.example.toml" "$SERP_DIR/settings.toml"
echo '{"editor.fontSize": 14}' > "$HOME/.config/Code/User/settings.json"
printf '#!/bin/sh\ntouch "%s/HOOK-RODOU"\n' "$T" > "$SERP_DIR/hooks/apply"; chmod +x "$SERP_DIR/hooks/apply"
outside() { (cd "$HOME" && find . -type f -print0 | sort -z | xargs -0 sha256sum 2>/dev/null; find "$T" -maxdepth 1 -name HOOK-RODOU | wc -l); }
# habilita os temas externos no exemplo (para a comparação ser significativa)
sed -i 's/^\(neovim\|vscode\|qt\|gtk\) = false/\1 = true/' "$SERP_DIR/settings.toml"

before="$(outside)"
"$SERP" apply --generate-only >/dev/null 2>"$T/err" || { echo "FALHA: apply --generate-only retornou erro"; cat "$T/err"; FAIL=1; }
after="$(outside)"
if [ "$before" = "$after" ]; then echo "  ok   --generate-only não mexe em nada fora da raiz (nem hooks, nem cache, nem estado)"; else echo "FALHA: estado externo mudou"; diff <(echo "$before") <(echo "$after"); FAIL=1; fi
[ -s "$SERP_DIR/generated/palette.json" ] && [ -s "$SERP_DIR/picom/picom.conf" ] && echo "  ok   os arquivos do rice foram gerados na raiz" || { echo "FALHA: nada foi gerado na raiz"; FAIL=1; }

"$SERP" apply --no-reload >/dev/null 2>&1
if [ "$(outside)" != "$before" ]; then echo "  ok   (contraste) --no-reload grava temas nos aplicativos"; else echo "  aviso: --no-reload não alterou os aplicativos neste ambiente (temas desligados?)"; fi
exit $FAIL
