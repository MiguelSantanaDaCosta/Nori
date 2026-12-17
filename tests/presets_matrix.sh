#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# Copyright (c) 2026 Nori contributors
# Todos os presets embutidos geram o rice inteiro com o picom Stock (v12+) e com o fork FT-Labs.
set -uo pipefail
SRC="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
SERP="${SERP_BIN:-$SRC/serp/target/release/serp}"
T="$(mktemp -d)"; trap 'rm -rf "$T"' EXIT
export HOME="$T/home" SERP_DIR="$T/root" DISPLAY="" XAUTHORITY="" WAYLAND_DISPLAY="" DBUS_SESSION_BUS_ADDRESS=""
mkdir -p "$HOME" "$SERP_DIR"
FAIL=0; n=0
for f in "$SRC"/serp/templates/presets/*.toml; do
  name="$(basename "$f" .toml)"
  for flavor in stock ftlabs; do
    cp "$f" "$SERP_DIR/settings.toml"
    if SERP_PICOM_FLAVOR="$flavor" "$SERP" apply --generate-only >"$T/out" 2>&1 && [ -s "$SERP_DIR/picom/picom.conf" ]; then
      n=$((n+1))
      if [ "$flavor" = stock ]; then grep -q "^rules:" "$SERP_DIR/picom/picom.conf" || { echo "FALHA: $name/$flavor sem rules:"; FAIL=1; }
      else grep -q "^rules:" "$SERP_DIR/picom/picom.conf" && { echo "FALHA: $name/$flavor com rules: (só o Stock entende)"; FAIL=1; }; fi
    else echo "FALHA: preset $name ($flavor)"; cat "$T/out"; FAIL=1; fi
    rm -rf "$SERP_DIR/picom" "$SERP_DIR/generated"
  done
done
[ "$FAIL" = 0 ] && echo "  ok   $n gerações (presets × picom Stock/FT-Labs)"
exit $FAIL
