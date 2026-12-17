#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# Copyright (c) 2026 Nori contributors
# Sons de eventos: liga/desliga, volume, trocar/adicionar/remover, "não perturbe", mapeamento de notificações e, de ponta a ponta,
# o dunst chamando o script a cada notificação. Usa um pw-play FALSO (grava os argumentos): nada toca no seu som.
set -uo pipefail
SRC="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
SERP_BIN="${SERP_BIN:-$SRC/serp/target/release/serp}"
T="$(mktemp -d)"; D=":$((40 + $$ % 20))"; XPID=""
cleanup() { [ -n "$XPID" ] && kill "$XPID" 2>/dev/null; jobs -p | xargs -r kill 2>/dev/null; rm -rf "$T"; }
trap cleanup EXIT
FAIL=0
t() { local name="$1"; shift; if "$@"; then printf '  ok   %s\n' "$name"; else printf '  FALHA %s\n' "$name"; FAIL=1; fi; }

export HOME="$T/home" SERP_DIR="$T/home/.config/bspwm-serp" SERP_NO_RELOAD=1 SERP_NO_THEMES=1 DBUS_SESSION_BUS_ADDRESS=""
unset DISPLAY XAUTHORITY WAYLAND_DISPLAY
R="$SERP_DIR"; mkdir -p "$R/bin" "$R/scripts" "$T/fake"
ln -s "$SERP_BIN" "$R/bin/serp"; cp "$SRC/settings.example.toml" "$R/settings.toml"; cp "$SRC/scripts/notify-sound.sh" "$R/scripts/"
PLAYED="$T/played"
cat > "$T/fake/pw-play" <<S
#!/bin/sh
echo "\$*" >> "$PLAYED"
S
printf '#!/bin/sh\n[ "$1" = is-paused ] && echo "${FAKE_DND:-false}"\n' > "$T/fake/dunstctl"
chmod +x "$T/fake/pw-play" "$T/fake/dunstctl"
BASE="$T/tools"; mkdir -p "$BASE"
for x in sh bash cat echo env sleep date dirname sed head grep rm mkdir cp ln printf; do p="$(command -v $x)" && ln -sf "$p" "$BASE/$x"; done
export PATH="$T/fake:$BASE"
S() { "$SERP_BIN" sound "$@"; }
played() { sleep 0.3; cat "$PLAYED" 2>/dev/null; }
has() { local o; o="$(played)"; grep -q -- "$1" <<<"$o"; }
reset() { rm -f "$PLAYED"; }

c1() { reset; S play lock; [ -z "$(played)" ]; }
t "desligado por padrão: nada toca" c1
c2() { S on >/dev/null && reset && S play lock && has "nori-lock.wav" && has "--volume=0.70"; }
t "ligado: toca o som do evento com o volume configurado" c2
c3() { "$SERP_BIN" set sounds.volume 30 >/dev/null 2>&1; reset; S play unlock; has "--volume=0.30"; }
t "volume dos sons configurável" c3
c4() { S set launcher off >/dev/null && reset && S play launcher && [ -z "$(played)" ]; }
t "evento desligado fica mudo" c4
c5() { S set launcher nori-chime >/dev/null && reset && S play launcher && has "nori-chime.wav"; }
t "trocar o som de um evento" c5
c6() { printf 'RIFF' > "$T/meu.wav"; S add "$T/meu.wav" "meu-bip" >/dev/null && S set screenshot meu-bip >/dev/null && reset && S play screenshot && has "sounds/meu-bip.wav"; }
t "adicionar um som seu e usar num evento" c6
c7() { S remove meu-bip >/dev/null && ! S set screenshot meu-bip >/dev/null 2>&1; }
t "remover o som; usar um inexistente é recusado" c7
c8() { reset; FAKE_DND=true S play lock; [ -z "$(played)" ] && "$SERP_BIN" set sounds.mute_on_dnd false >/dev/null 2>&1 && reset && FAKE_DND=true S play lock && has nori-lock; }
t "mudo em não perturbe (e dá para desligar essa regra)" c8
c9() { reset; S notify Spotify "faixa" "corpo" icon NORMAL; has nori-notify || return 1; reset; S notify Spotify x y z CRITICAL; has nori-alert || return 1; S set battery_low nori-error >/dev/null; reset; S notify Bateria "Bateria baixa" y z CRITICAL; has nori-error; }
t "notificação normal, crítica e de bateria usam eventos diferentes" c9
c10() { reset; S play nori-pop && has "nori-pop.wav"; S play nao-existe 2>/dev/null && return 1; S set lock /etc/passwd 2>/dev/null && return 1; return 0; }
t "tocar por nome; nome inexistente é erro" c10
c11() { S off >/dev/null && reset && S play lock && [ -z "$(played)" ]; }
t "desligar tudo de novo" c11

# de ponta a ponta: o dunst real chama o script a cada notificação
if PATH=/usr/bin:/bin command -v dunst >/dev/null && PATH=/usr/bin:/bin command -v Xvnc >/dev/null; then
  for x in dunst notify-send Xvnc; do ln -sf "$(PATH=/usr/bin:/bin command -v $x)" "$BASE/$x"; done
  c12() {
    S on >/dev/null; "$SERP_BIN" set sounds.mute_on_dnd false >/dev/null 2>&1
    "$SERP_BIN" apply --generate-only >/dev/null 2>&1 || return 1
    grep -q "notify-sound.sh" "$R/dunst/dunstrc" || return 1
    Xvnc "$D" -geometry 800x600 -depth 24 -SecurityTypes None -localhost yes -rfbport "$((5900 + ${D#:}))" >/dev/null 2>&1 & XPID=$!; sleep 1.5
    export DISPLAY="$D"
    # barramento D-Bus PRIVADO (o dunst e o notify-send conversam por ele; nunca o da sua sessão)
    local out addr bpid; out="$(PATH=/usr/bin:/bin dbus-daemon --session --fork --print-address --print-pid 2>/dev/null)" || return 1
    addr="$(head -1 <<<"$out")"; bpid="$(sed -n 2p <<<"$out")"
    export DBUS_SESSION_BUS_ADDRESS="$addr"
    dunst -conf "$R/dunst/dunstrc" >/dev/null 2>&1 & local dp=$!
    sleep 1; reset
    notify-send "teste" "corpo"; sleep 1.2
    local ok=0; has "nori-notify.wav" && ok=1
    kill "$dp" 2>/dev/null; kill "$XPID" 2>/dev/null; XPID=""
    [ -n "$bpid" ] && kill "$bpid" 2>/dev/null
    [ "$ok" = 1 ]
  }
  t "dunst real chama o script e a notificação toca o som" c12
else
  echo "  (pulado: precisa de dunst e Xvnc para o teste de ponta a ponta)"
fi
exit $FAIL
