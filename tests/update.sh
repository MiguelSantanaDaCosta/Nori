#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# Copyright (c) 2026 Nori contributors
# Atualização (--update/--plan/--restore-changes/--make-patch/--diff) e menu de texto, contra um "GitHub" LOCAL (repositório bare)
# e um HOME descartável. Nada toca na sua instalação.
set -uo pipefail
SRC="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
T="$(mktemp -d)"; trap 'rm -rf "$T"' EXIT
FAIL=0
t() { local name="$1"; shift; if "$@"; then printf '  ok   %s\n' "$name"; else printf '  FALHA %s\n' "$name"; FAIL=1; fi; }
G() { git -c user.name=t -c user.email=t@t -c commit.gpgsign=false "$@"; }
export HOME="$T/home" NORI_SKIP_DEPS=1 NORI_MENU_NOPAUSE=1 NORI_MENU_DRYRUN=1 DISPLAY="" GIT_TERMINAL_PROMPT=0
mkdir -p "$HOME"

# versão 1 do projeto (a árvore de trabalho atual, sem .git/target)
W="$T/work"; mkdir -p "$W"; (cd "$SRC" && git ls-files -co --exclude-standard -z | xargs -0 -I{} cp --parents {} "$W/")
G -C "$W" init -q -b main; G -C "$W" add -A; G -C "$W" commit -q -m v1
git clone -q --bare "$W" "$T/up.git"

mk_root() { # $1 = nome → ROOT=$HOME/.config/bspwm-serp (clone do "GitHub")
  rm -rf "$HOME/.config/bspwm-serp"; mkdir -p "$HOME/.config"
  git clone -q "$T/up.git" "$HOME/.config/bspwm-serp"; R="$HOME/.config/bspwm-serp"
  mkdir -p "$R/serp/target/release" "$R/generated" "$R/hooks" "$R/sounds"
  printf '#!/bin/sh\nexit 0\n' > "$R/serp/target/release/serp"; chmod +x "$R/serp/target/release/serp"
  cp "$R/settings.example.toml" "$R/settings.toml"; echo "meu hook" > "$R/hooks/apply"; echo som > "$R/sounds/meu.ogg"
}
upstream_v2() { # versão 2 no "GitHub": muda launcher.sh e o docs, cria arquivo novo, ganha um módulo novo
  G -C "$W" checkout -q main
  sed -i '5a # LINHA DO UPSTREAM v2' "$W/scripts/launcher.sh"
  echo "# novo" > "$W/docs/novo-da-v2.md"
  sed -i 's/^ALL_MODULES=(.*)/ALL_MODULES=(bspwm terminals tmux gtk fastfetch novomod)/' "$W/install.sh"
  sed -i 's/    bspwm|terminals|tmux|gtk|fastfetch) MODULES+=("$1") ;;/    bspwm|terminals|tmux|gtk|fastfetch|novomod) MODULES+=("$1") ;;/' "$W/install.sh"
  printf '\ndo_novomod() { step "novomod"; : > "$HOME/novomod-instalado"; }\n' > "$T/nm.sh"
  sed -i "/^do_uninstall() {/e cat $T/nm.sh" "$W/install.sh"
  G -C "$W" add -A; G -C "$W" commit -q -m "v2: launcher, docs e módulo novo"
  G -C "$W" push -q "$T/up.git" main
}
I() { (cd "$R" && ./install.sh "$@" 2>&1); }

mk_root a
# edições do usuário: uma em arquivo que a v2 TAMBÉM muda (conflito) e outra em arquivo que a v2 não toca
sed -i '3a # MINHA EDIÇÃO NO LAUNCHER' "$R/scripts/launcher.sh"
echo "# minha nota" >> "$R/README.md"
upstream_v2

c1() { local o; o="$(I --plan)"; grep -q "novo(s) no GitHub\|commit(s) novo" <<<"$o" && grep -q "scripts / bspwmrc" <<<"$o" && grep -q "documentação" <<<"$o" && grep -q "módulos:.*novomod" <<<"$o" && grep -q "scripts/launcher.sh.*TAMBÉM muda" <<<"$o" && grep -q "README.md.*fica como está" <<<"$o"; }
t "--plan mostra commits, áreas, módulo novo, conflito e o que fica como está (sem alterar nada)" c1
c2() { [ -z "$(git -C "$R" log --oneline -1 | grep v2)" ] && grep -q "MINHA EDIÇÃO" "$R/scripts/launcher.sh"; }
t "--plan não altera o código" c2

c3() { I --update -y --no-build >"$T/upd.out"; local rc=$?   # o código de saída é capturado NA HORA, antes de qualquer grep
  [ "$rc" -eq 0 ] || { echo "      --update saiu com $rc (esperado 0)"; sed 's/^/      | /' "$T/upd.out" | tail -8; return 1; }
  grep -q "LINHA DO UPSTREAM v2" "$R/scripts/launcher.sh" && ! grep -q "MINHA EDIÇÃO" "$R/scripts/launcher.sh"; }
t "--update: arquivo em conflito recebe a versão nova" c3
c4() { grep -q "minha nota" "$R/README.md"; }
t "--update: edição em arquivo que a v2 não muda é preservada" c4
c5() { local ub; ub="$(ls -d "$HOME"/.config/bspwm-serp-backup-update-* | head -1)"; grep -q "MINHA EDIÇÃO NO LAUNCHER" "$ub/conflitos.patch" && grep -q "MINHA EDIÇÃO" "$ub/arquivos/scripts/launcher.sh" && [ -f "$ub/LEIA-ME.txt" ]; }
t "--update: backup com o arquivo, diff em formato git e instruções" c5
c6() { [ -f "$R/docs/novo-da-v2.md" ] && [ -f "$R/settings.toml" ] && [ "$(cat "$R/hooks/apply")" = "meu hook" ] && [ -f "$R/sounds/meu.ogg" ]; }
t "--update: traz arquivos novos e não toca em settings/hooks/sons pessoais" c6
c7() { [ -f "$HOME/novomod-instalado" ]; }
t "--update: instala só o módulo NOVO (perguntou e aceitou com -y)" c7
c8() { local o rc; o="$(I --update -y --no-build)"; rc=$?; [ "$rc" -eq 0 ] || return 1; grep -q "mais recente" <<<"$o"; }
t "--update de novo: já está na versão mais recente" c8

c9() { I --restore-changes -y >"$T/rest.out"; local rc=$?; [ "$rc" -eq 0 ] || { echo "      --restore-changes saiu com $rc (esperado 0)"; return 1; }
  grep -q "MINHA EDIÇÃO NO LAUNCHER" "$R/scripts/launcher.sh" && grep -q "LINHA DO UPSTREAM v2" "$R/scripts/launcher.sh" || { sed 's/^/      | /' "$T/rest.out" | head -15; return 1; }; }
t "--restore-changes: suas mudanças voltam em cima da versão nova (3-way)" c9
c10() { local o; o="$(I --diff)"; grep -q "MINHA EDIÇÃO NO LAUNCHER" <<<"$o"; }
t "--diff mostra as suas edições como git diff" c10
c11() { (cd "$T" && "$R/install.sh" --make-patch >/dev/null 2>&1); ls "$T"/nori-minhas-mudancas-*.patch >/dev/null 2>&1 && grep -q "MINHA EDIÇÃO" "$T"/nori-minhas-mudancas-*.patch; }
t "--make-patch gera um .patch das suas mudanças" c11

# commits locais do usuário (histórico divergente)
mk_root b
echo "# meu commit" >> "$R/docs/README.md"; G -C "$R" commit -qam "meu commit local"
echo "# mais uma v3" >> "$W/docs/novo-da-v2.md"; G -C "$W" add -A; G -C "$W" commit -q -m v3; G -C "$W" push -q "$T/up.git" main
c12() { I --update -y --no-build >"$T/div.out"; local rc=$? b
  [ "$rc" -eq 0 ] || { echo "      --update com commits locais saiu com $rc (esperado 0)"; sed 's/^/      | /' "$T/div.out" | tail -8; return 1; }
  [ "$(git -C "$R" rev-list --parents -1 HEAD | wc -w)" = 3 ] || { echo "      não houve commit de mesclagem"; return 1; }
  b="$(git -C "$R" branch --list 'nori-minhas-mudancas-*')"
  [ -n "$b" ] && grep -q "mais uma v3" "$R/docs/novo-da-v2.md" && grep -q "meu commit" "$R/docs/README.md" || { sed 's/^/      | /' "$T/div.out" | tail -12; return 1; }; }
t "commits seus: branch de backup e mesclagem com a versão nova" c12

# instalação que não é clone git
mk_root c; rm -rf "$R/.git"
c13() { local o; o="$(I --update -y --no-build)"; grep -q "não é um clone git" <<<"$o"; }
t "sem git: explica como instalar para poder atualizar" c13

# menu de texto (teclas pelo stdin)
mk_root d
M() { (cd "$R" && printf "%s" "$1" | NORI_MENU_FORCE=1 ./install.sh --menu 2>&1); }   # teclas sem "Enter" extra no fim
c14() { local o; o="$(M $'9')"; grep -q "Nori — instalador" <<<"$o" && grep -q "Atualizar (preserva" <<<"$o"; }
t "menu: abre, lista as ações e sai com 9" c14
c15() { local o; o="$(M $'8q')"; grep -q "Como colaborar com o Nori" <<<"$o"; }
t "menu: 'Como colaborar'" c15
c16() { local o; o="$(M $'\e[B\e[B\e[B\e[B\e[Bq')"; grep -q "Verificar a instalação" <<<"$o"; }
t "menu: setas navegam sem travar" c16
c17() { local o; o="$(M $'25q')"; grep -q "Atualização do Nori\|mais recente" <<<"$o"; }
t "menu: Atualizar mostra o relatório e volta" c17
# Instalar: os padrões marcados viram o comando certo; desmarcar com Espaço muda o comando
c18() { local o; o="$(M $'1\n')"; grep -q "\[menu-dryrun\] ./install.sh -y --deps bspwm" <<<"$o"; }
t "menu Instalar: padrões marcados → -y --deps bspwm" c18
c19() { local o; o="$(M $'1\e[B\e[B\e[B \e[B \e[B \e[B \n')"; grep -q "\[menu-dryrun\] ./install.sh -y --deps bspwm terminals gtk fastfetch tmux" <<<"$o"; }
t "menu Instalar: marcar módulos extras com Espaço" c19
c20() { local o; o="$(M $'1 \e[B \n')"; grep -q "\[menu-dryrun\] ./install.sh -y --no-build bspwm" <<<"$o"; }
t "menu Instalar: desmarcar dependências e compilação" c20
c21() { local o; o="$(M $'3\n')"; grep -q "\[menu-dryrun\] ./install.sh -y --no-build bspwm" <<<"$o"; }
t "menu Reinstalar → rápido" c21
c22() { local o; o="$(M $'7\n')"; grep -q "\[menu-dryrun\] ./install.sh --uninstall" <<<"$o"; }
t "menu Remover pede confirmação e monta --uninstall" c22
c23() { local o; o="$(M $'6\n')"; grep -q "Minhas mudanças no código" <<<"$o"; }
t "menu: Minhas mudanças" c23
exit $FAIL
