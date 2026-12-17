#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# Copyright (c) 2026 Nori contributors
# Funções comuns das suítes de regressão do instalador/atualizador (tests/installer_regressoes.sh e tests/update_regressoes.sh).
# Não é executado direto. Tudo roda em diretórios descartáveis, com HOME/XDG próprios, sem DISPLAY, sem D-Bus e com "GitHub" local.
# NORI_SRC aponta outra árvore a testar (ex.: um `git archive` de uma revisão antiga, para provar que o teste falha nela).
# shellcheck disable=SC2034  # variáveis lidas pelas suítes que carregam este arquivo

SRC="${NORI_SRC:-$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)}"
T="$(mktemp -d)"
trap 'rm -rf "$T"' EXIT
FAIL=0
REAL_GIT="$(command -v git)"
REAL_CP="$(command -v cp)"
mkdir -p "$T/bin"

# nome da suíte para o resumo; cada cenário roda em subshell isolado? não: precisa dos globais, então devolve 0/1
t() { local name="$1"; shift; BAD=0; "$@"; local rc=$?; if [ "$rc" -eq 0 ] && [ "$BAD" = 0 ]; then printf '  ok   %s\n' "$name"; else printf '  FALHA %s\n' "$name"; FAIL=1; fi; }
# verificação nomeada: mostra QUAL parte falhou sem interromper o cenário
chk() { local d="$1"; shift; if "$@"; then :; else printf '      ✘ %s\n' "$d"; BAD=1; fi; }
G() { "$REAL_GIT" -c user.name=t -c user.email=t@t -c commit.gpgsign=false -c core.hooksPath=/dev/null "$@"; }

# copia a árvore de trabalho (inclusive arquivos novos ainda sem rastreio) para $1, sem .git/target/analise
copy_tree() {
  mkdir -p "$1"
  if [ -d "$SRC/.git" ]; then
    (cd "$SRC" && "$REAL_GIT" ls-files -co --exclude-standard -z | grep -zv '^analise/' | xargs -0 -I{} "$REAL_CP" --parents -P {} "$1/")
  else
    (cd "$SRC" && tar --exclude=./serp/target --exclude=./.git --exclude=./analise -cf - .) | tar -xf - -C "$1"
  fi
}

# ambiente isolado: HOME/XDG próprios, nada de sessão gráfica, git sem configuração do usuário
isolate() { # $1 = HOME
  H="$1"; mkdir -p "$H/.config" "$H/.local/bin" "$H/.local/state" "$H/.cache" "$H/.local/share" "$H/run"; chmod 700 "$H/run"
  printf '[user]\n\tname = t\n\temail = t@t\n[commit]\n\tgpgsign = false\n[init]\n\tdefaultBranch = main\n' > "$H/.gitconfig"
  export HOME="$H" XDG_STATE_HOME="$H/.local/state" XDG_CONFIG_HOME="$H/.config" XDG_CACHE_HOME="$H/.cache" XDG_DATA_HOME="$H/.local/share" XDG_RUNTIME_DIR="$H/run"
  export GIT_CONFIG_GLOBAL="$H/.gitconfig" GIT_CONFIG_NOSYSTEM=1 GIT_TERMINAL_PROMPT=0 GIT_OPTIONAL_LOCKS=0
  export NORI_SKIP_DEPS=1 NORI_FORCE_MISSING="" NORI_MENU_NOPAUSE=1
  unset DISPLAY WAYLAND_DISPLAY XAUTHORITY DBUS_SESSION_BUS_ADDRESS FAKE_FAIL FAKE_CP_PASS FAKE_CARGO_FAIL
  export PATH="$T/bin:$ORIG_PATH"
  MAN="$H/.local/state/bspwm-serp/install.manifest"
}
ORIG_PATH="$PATH"

# serp de mentira (só registra e, no "apply", cria o que o instalador espera); FAKE_FAIL=1 faz o apply falhar
fake_serp() { # $1 = raiz do projeto
  mkdir -p "$1/serp/target/release" "$1/generated"
  cat > "$1/serp/target/release/serp" <<FAKE
#!/bin/sh
[ "\$1" = apply ] && [ -n "\$FAKE_FAIL" ] && exit 1
[ "\$1" = apply ] && { mkdir -p "$1/generated"; : > "$1/generated/gtk.css"; : > "$1/generated/fastfetch.jsonc"; : > "$1/generated/kitty-colors.conf"; : > "$1/generated/ghostty-colors"; }
exit 0
FAKE
  chmod +x "$1/serp/target/release/serp"
  [ -f "$1/settings.toml" ] || cp "$1/settings.example.toml" "$1/settings.toml"
}

# cargo de mentira: registra "<pasta> <argumentos>" em $CARGO_LOG; FAKE_CARGO_FAIL=1 faz falhar sem tocar no binário
fake_cargo() {
  CARGO_LOG="$T/cargo.log"; export CARGO_LOG; : > "$CARGO_LOG"
  cat > "$T/bin/cargo" <<'FAKE'
#!/bin/sh
echo "$PWD $*" >> "$CARGO_LOG"
if [ -n "$FAKE_CARGO_FAIL" ]; then echo "erro: compilação simulada falhou" >&2; exit 101; fi
mkdir -p target/release
printf '#!/bin/sh\n[ "$1" = apply ] && [ -n "$FAKE_FAIL" ] && exit 1\nexit 0\n' > target/release/serp; chmod +x target/release/serp
exit 0
FAKE
  chmod +x "$T/bin/cargo"
}
cargo_calls() { grep -c 'build --release --locked' "$CARGO_LOG" 2>/dev/null || true; }

# retrato do HOME fora do projeto (tipo, destino/conteúdo, permissão); não inclui backups nem o estado
snap() { (cd "$H" && find . -path ./.config/bspwm-serp -prune -o -path './.config/bspwm-serp-backup-*' -prune -o -path ./.local/state -prune -o -path ./run -prune -o -path ./.gitconfig -prune -o -path ./clone -prune -o -print | sort | while read -r f; do
  if [ -L "$f" ]; then echo "L $f -> $(readlink "$f")"; elif [ -d "$f" ]; then echo "D $f $(stat -c%a "$f")"; else echo "F $f $(stat -c%a "$f") $(sha256sum <"$f" | cut -c1-16)"; fi; done); }

sha() { sha256sum < "$1" | cut -c1-64; }
mode() { stat -c%a "$1"; }
# o manifesto não tem registros de nenhum tipo `kind*`?
man_has_kind() { ! man_empty_of "$1"; }
man_empty_of() { [ ! -f "$MAN" ] || ! awk -F'\t' -v k="^$1" '$1 ~ k {f=1} END {exit !f}' "$MAN"; }

# retrato completo de um repositório git: HEAD, índice (conteúdo e bytes), árvore de trabalho (conteúdo, modo, links), não rastreados e ignorados
gsnap() { # $1 = repositório
  local r="$1"
  echo "HEAD $("$REAL_GIT" -c diff.autoRefreshIndex=false -C "$r" rev-parse HEAD)"
  echo "BRANCH $("$REAL_GIT" -c diff.autoRefreshIndex=false -C "$r" branch --show-current)"
  "$REAL_GIT" -c diff.autoRefreshIndex=false -C "$r" for-each-ref --format='REF %(refname) %(objectname)' refs/heads refs/stash
  "$REAL_GIT" -c diff.autoRefreshIndex=false -C "$r" ls-files -s
  echo "INDEXBYTES $(sha "$r/.git/index")"
  echo "CACHED $("$REAL_GIT" -c diff.autoRefreshIndex=false -C "$r" diff --cached --binary --full-index | sha256sum | cut -c1-16)"
  echo "WORKTREE $("$REAL_GIT" -c diff.autoRefreshIndex=false -C "$r" diff --binary --full-index | sha256sum | cut -c1-16)"
  echo "STATUS"; "$REAL_GIT" -c diff.autoRefreshIndex=false -C "$r" status --porcelain=v1 --ignored -uall
  echo "FILES"
  (cd "$r" && find . -path ./.git -prune -o \( -type f -o -type l \) -print0 | sort -z | while IFS= read -r -d '' f; do
    if [ -L "$f" ]; then printf 'L %s -> %s\n' "$f" "$(readlink "$f")"; else printf 'F %s %s %s\n' "$f" "$(stat -c%a "$f")" "$(sha256sum <"$f" | cut -c1-32)"; fi; done)
}

# repositório "GitHub" local: $T/up.git (bare) a partir da árvore atual de $SRC; $W = cópia de trabalho do autor
mk_upstream() {
  W="$T/work"; rm -rf "$W" "$T/up.git"; copy_tree "$W"
  [ -z "${UP_FIX:-}" ] || "$UP_FIX"          # a suíte pode acrescentar arquivos de teste à v1
  G -C "$W" init -q -b main; G -C "$W" add -A; G -C "$W" commit -q -m v1
  "$REAL_GIT" clone -q --bare "$W" "$T/up.git"
}
up_push() { G -C "$W" add -A; G -C "$W" commit -q -m "$1"; G -C "$W" push -q "$T/up.git" main; }
# clone do usuário em $HOME/.config/bspwm-serp
mk_clone() {
  rm -rf "$HOME/.config/bspwm-serp"; mkdir -p "$HOME/.config"
  G clone -q "$T/up.git" "$HOME/.config/bspwm-serp"; R="$HOME/.config/bspwm-serp"
  fake_serp "$R"; mkdir -p "$R/hooks" "$R/sounds"; echo "meu hook" > "$R/hooks/apply"
}
# roda o instalador SEM o GIT_OPTIONAL_LOCKS do teste: o instalador mesmo tem de evitar escrever no índice
I() { (cd "$R" && env -u GIT_OPTIONAL_LOCKS ./install.sh "$@" 2>&1); }

# cp falso: se o destino é uma pasta de backup do Nori (instalação ou atualização), falha com 28 a partir da (FAKE_CP_PASS+1)-ésima cópia
# e registra cada tentativa em $FAKE_CP_LOG (prova de que a injeção de falha foi atingida)
fake_cp() {
  export FAKE_CP_LOG="$T/cp.log" FAKE_CP_COUNT="$T/cp.count" REAL_CP; : > "$FAKE_CP_LOG"; rm -f "$FAKE_CP_COUNT"
  cat > "$T/bin/cp" <<'FAKE'
#!/bin/sh
last=""; for a in "$@"; do last="$a"; done
case "$last" in
  *bspwm-serp-backup-*)
    n=$(cat "$FAKE_CP_COUNT" 2>/dev/null || echo 0); n=$((n+1)); echo "$n" > "$FAKE_CP_COUNT"
    echo "cp $*" >> "$FAKE_CP_LOG"
    if [ "$n" -gt "${FAKE_CP_PASS:-0}" ]; then echo "cp: erro simulado ao gravar o backup (código 28)" >&2; exit 28; fi ;;
esac
exec "$REAL_CP" "$@"
FAKE
  chmod +x "$T/bin/cp"
}
unfake_cp() { rm -f "$T/bin/cp"; }
