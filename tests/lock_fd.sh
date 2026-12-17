#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# Copyright (c) 2026 Nori contributors
# O descritor XSS_SLEEP_LOCK_FD (xss-lock -l) deve ser liberado quando a tela está protegida, com o bloqueio AINDA vivo.
# Usa processos substitutos (serp e i3lock de mentira) e um HOME descartável; não toca na sua sessão.
set -uo pipefail
SRC="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
T="$(mktemp -d)"; trap 'kill $(jobs -p) 2>/dev/null; rm -rf "$T"' EXIT
FAIL=0
t() { local name="$1"; shift; if "$@"; then printf '  ok   %s\n' "$name"; else printf '  FALHA %s\n' "$name"; FAIL=1; fi; }
export HOME="$T/home" XDG_RUNTIME_DIR="$T/run"; mkdir -p "$HOME/.config/bspwm-serp/bin" "$HOME/.config/bspwm-serp/scripts" "$XDG_RUNTIME_DIR" "$T/bin"
cp "$SRC/scripts/lock.sh" "$HOME/.config/bspwm-serp/scripts/lock.sh"
now() { date +%s.%N; }

# o "xss-lock": abre um fifo para escrita no fd 9 e lê até o EOF (= todas as cópias fechadas); devolve quanto tempo levou
run_case() {
  local fifo="$T/fifo"; rm -f "$fifo"; mkfifo "$fifo"
  ( cat "$fifo" >/dev/null; echo "$(now)" > "$T/eof" ) &
  local t0; t0="$(now)"
  XSS_SLEEP_LOCK_FD=9 PATH="$T/bin:$PATH" bash "$HOME/.config/bspwm-serp/scripts/lock.sh" 9>"$fifo" &
  LOCKPID=$!
  for _ in $(seq 1 100); do [ -e "$T/eof" ] && break; sleep 0.05; done
  EOF_AT="$(cat "$T/eof" 2>/dev/null || echo 999999999999)"
  ELAPSED="$(echo "$EOF_AT - $t0" | bc -l)"; rm -f "$T/eof"
}
alive() { kill -0 "$LOCKPID" 2>/dev/null; }
stop() { kill "$LOCKPID" 2>/dev/null; pkill -P "$LOCKPID" 2>/dev/null; wait "$LOCKPID" 2>/dev/null; true; }

# 1) serp saudável: fecha a cópia dele e cria o marcador depois de 0,3 s; o bloqueio continua vivo por 5 s
cat > "$HOME/.config/bspwm-serp/bin/serp" <<'S'
#!/bin/bash
sleep 0.3; eval "exec $XSS_SLEEP_LOCK_FD>&-"; : > "$NORI_LOCK_READY"; sleep 5
S
chmod +x "$HOME/.config/bspwm-serp/bin/serp"
c1() { run_case; local ok=0; alive && ok=1; stop; [ "$ok" = 1 ] && [ "$(echo "$ELAPSED < 2.0" | bc -l)" = 1 ]; }
t "descritor liberado quando a tela está protegida, com o bloqueio ainda vivo" c1

# 2) serp falha antes de ficar pronto, i3lock existe: o i3lock sobe e só então a suspensão é liberada; o bloqueio continua
cat > "$HOME/.config/bspwm-serp/bin/serp" <<'S'
#!/bin/bash
sleep 0.2; exit 1
S
printf '#!/bin/bash\n: > "%s/i3lock-subiu"; sleep 5\n' "$T" > "$T/bin/i3lock"; chmod +x "$T/bin/i3lock"
c2() { run_case; local ok=0; alive && ok=1; local up=0; [ -e "$T/i3lock-subiu" ] && up=1; stop; [ "$ok" = 1 ] && [ "$up" = 1 ] && [ "$(echo "$ELAPSED < 3.0" | bc -l)" = 1 ]; }
t "serp falha: i3lock assume e a suspensão é liberada com ele de pé" c2

# 3) sem serp e sem i3lock: erro explícito (e o descritor é solto ao terminar, sem segurar o sistema)
rm -f "$HOME/.config/bspwm-serp/bin/serp" "$T/bin/i3lock"
c3() {
  mkdir -p "$T/min"; for x in bash grep head rm sleep kill cat env; do ln -sf "$(command -v $x)" "$T/min/$x"; done
  local out; out="$(PATH="$T/min" "$T/min/bash" "$HOME/.config/bspwm-serp/scripts/lock.sh" 2>&1)"; local rc=$?
  [ "$rc" -eq 127 ] && grep -q "NÃO há bloqueador" <<<"$out"
}
t "sem bloqueador funcional: erro explícito e código 127" c3
exit $FAIL
