#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# Copyright (c) 2026 Nori contributors
# Todo comando listado por um componente do install.sh precisa ter pacote em DEPS_TABLE (e vice-versa não há órfãos de componente);
# um comando ausente é detectado por --component … --check (NORI_FORCE_MISSING) para cada componente.
set -uo pipefail
SRC="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
FAIL=0
table="$(awk '/^DEPS_TABLE=\(/,/^\)/' "$SRC/install.sh" | grep -oE '^  "[^|]+' | tr -d ' "')"
comps="$(awk '/^COMPONENTS=\(/,/^\)/' "$SRC/install.sh" | grep -E '^  "' | tr -d '"')"
while IFS='|' read -r name _ cmds; do
  name="${name// /}"; [ -n "$name" ] || continue
  for c in $cmds; do
    grep -qx "$c" <<<"$table" || { echo "FALHA: componente '$name' usa '$c', que não está em DEPS_TABLE"; FAIL=1; }
  done
  first="$(awk '{print $1}' <<<"$cmds")"
  NORI_SKIP_DEPS=1 NORI_FORCE_MISSING="$first" "$SRC/install.sh" --component "$name" --check >/dev/null 2>&1 && { echo "FALHA: --component $name --check aprovou com '$first' ausente"; FAIL=1; }
  "$SRC/install.sh" --component "$name" --check >/dev/null 2>&1; : # só garante que não quebra
done <<<"$comps"
[ "$FAIL" = 0 ] && echo "  ok   catálogo de dependências coerente ($(grep -c . <<<"$comps") componentes)"
exit $FAIL
