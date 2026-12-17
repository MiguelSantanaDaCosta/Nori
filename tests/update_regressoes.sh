#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# Copyright (c) 2026 Nori contributors
# Regressões do ATUALIZADOR (cenários 1, 3, 4 e 5 da missão de estabilização + robustez): divergência de commits sem perder edições,
# código de saída e recompilação de uma atualização limpa, restauração de binários, renomeações e nomes estranhos, --plan/--dry-run sem
# efeitos, referência desatualizada e menu. Cada cenário confere código de saída, mensagens, bytes, permissões, links e, no git, HEAD,
# índice (conteúdo e bytes) e árvore de trabalho. Tudo com "GitHub" local, HOME descartável, git/cargo/serp falsos onde preciso.
# Uso: tests/update_regressoes.sh        (NORI_SRC=/outra/arvore testa outra revisão)
set -uo pipefail
# shellcheck source=tests/regr_lib.sh
. "$(dirname "${BASH_SOURCE[0]}")/regr_lib.sh"

fix_v1() {
  echo old > "$W/notes.txt"; echo original > "$W/before.txt"; printf 'old\0bytes' > "$W/data.bin"; printf 'old\0image' > "$W/local.bin"
  printf 'um\ndois\ntres\nquatro\ncinco\nseis\nsete\noito\nnove\ndez\n' > "$W/t.txt"
  echo c-base > "$W/c.txt"; echo o1 > "$W/other.txt"; echo del > "$W/del.txt"; echo alvo > "$W/alvo.txt"; ln -s alvo.txt "$W/ln.txt"
  printf '#!/bin/sh\necho x\n' > "$W/ex.sh"; chmod 755 "$W/ex.sh"; echo velho > "$W/old|name.txt"
}
UP_FIX=fix_v1

new_u() { isolate "$T/home$1"; rm -rf "$H"; isolate "$T/home$1"; fake_cargo; unset FAKE_MOD_FAIL; mk_upstream; mk_clone
  mkdir -p "$R/bin"; ln -sfn ../serp/target/release/serp "$R/bin/serp"; }
is_bytes() { printf "$2" | cmp -s - "$1"; }   # bytes exatos (aceita \0)
out_has() { grep -qiE "$1" "$T/o"; }
out_no() { ! grep -qiE "$1" "$T/o"; }
run() { I "$@" >"$T/o"; RC=$?; }
same_state() { local a="$1" b; b="$(gsnap "$R")"; [ "$a" = "$b" ] || { diff <(echo "$a") <(echo "$b") | head -12 | sed 's/^/        | /'; return 1; }; }
head_is() { [ "$("$REAL_GIT" -C "$R" rev-parse HEAD)" = "$1" ]; }

# ───────────────────────── cenário 1: divergência não pode descartar edição local ─────────────────────────
# estado local rico: commit local conflitante, binário e edições sem commit, índice ≠ árvore, deleção, link, não rastreado e ignorado
u1_local_rico() {
  echo local > "$R/notes.txt"; G -C "$R" commit -qam local
  printf 'local\0bin' > "$R/data.bin"
  echo staged >> "$R/other.txt"; G -C "$R" add other.txt; echo tree >> "$R/other.txt"
  rm "$R/del.txt"; ln -sfn notes.txt "$R/ln.txt"; chmod 700 "$R/ex.sh"
  echo meu > "$R/meu-arquivo.txt"; echo "meu hook" > "$R/hooks/apply"
}
u1_conflito() {
  new_u 1a
  echo upstream > "$W/notes.txt"; echo "do upstream" > "$W/meu-arquivo.txt"; mkdir -p "$W/hooks"; echo "hook upstream" > "$W/hooks/apply"
  G -C "$W" add -f hooks/apply; up_push up-conflito
  u1_local_rico
  local s0 h0 b0; s0="$(gsnap "$R")"; h0="$("$REAL_GIT" -C "$R" rev-parse HEAD)"; b0="$(sha "$R/data.bin")"
  run --update -y --no-build
  chk "-y: código de saída ≠ 0 (obtive $RC)" test "$RC" -ne 0
  chk "mensagem fala do conflito" out_has 'conflit'
  chk "diz que nada foi alterado" out_has 'nada foi alterado|nenhum arquivo foi'
  chk "instrução específica (git merge / resolver)" out_has 'git -C .* merge|resolva|resolver'
  chk "não sugere reset --hard" out_no 'reset --hard'
  chk "HEAD no mesmo commit" head_is "$h0"
  chk "bytes do binário local" test "$(sha "$R/data.bin")" = "$b0"
  chk "índice, árvore, ignorados e não rastreados idênticos" same_state "$s0"
  # o mesmo, respondendo "s" no prompt (sem -y)
  s0="$(gsnap "$R")"; printf 's\n' | I --update --no-build >"$T/o"; RC=$?
  chk "sem -y: código ≠ 0 (obtive $RC)" test "$RC" -ne 0
  chk "sem -y: nada mudou" same_state "$s0"
  # --plan avisa do conflito e continua só informando
  run --plan
  chk "--plan: código 0 (obtive $RC)" test "$RC" -eq 0
  chk "--plan: avisa que a mesclagem conflita" out_has 'conflit'
  chk "--plan: nada mudou" same_state "$s0"
}
u1_compativel() {
  new_u 1b
  echo up > "$W/docs/up.txt"; echo "linha upstream" >> "$W/other.txt"; up_push up-compat
  echo "commit local" > "$R/docs/local.txt"; G -C "$R" add docs/local.txt; G -C "$R" commit -qm local
  printf 'local\0bin' > "$R/data.bin"; echo tree >> "$R/ex.sh"; chmod 700 "$R/ex.sh"
  rm "$R/del.txt"; ln -sfn notes.txt "$R/ln.txt"; echo meu > "$R/meu-arquivo.txt"; echo "meu hook" > "$R/hooks/apply"
  local up; up="$("$REAL_GIT" -C "$T/up.git" rev-parse main)"
  run --update -y --no-build
  chk "código 0 (obtive $RC)" test "$RC" -eq 0
  chk "commit de mesclagem com os dois pais" test "$("$REAL_GIT" -C "$R" rev-list --parents -1 HEAD | wc -w)" = 3
  chk "o commit do upstream entrou" "$REAL_GIT" -C "$R" merge-base --is-ancestor "$up" HEAD
  chk "o commit local continua" test "$(cat "$R/docs/local.txt")" = "commit local"
  chk "binário local intacto" is_bytes "$R/data.bin" 'local\0bin'
  chk "edição local do script e o modo 700" bash -c "tail -1 '$R/ex.sh' | grep -qx tree && [ \"\$(stat -c%a '$R/ex.sh')\" = 700 ]"
  chk "deleção local mantida" test ! -e "$R/del.txt"
  chk "link repontado mantido" test "$(readlink "$R/ln.txt")" = notes.txt
  chk "não rastreado e ignorado intactos" bash -c "[ \"\$(cat '$R/meu-arquivo.txt')\" = meu ] && [ \"\$(cat '$R/hooks/apply')\" = 'meu hook' ]"
  chk "branch de backup dos commits locais" bash -c "[ -n \"\$('$REAL_GIT' -C '$R' branch --list 'nori-minhas-mudancas-*')\" ]"
}
u1_indice_arvore() { # alterações diferentes no índice e na árvore do MESMO caminho, em arquivo que a versão nova não toca
  new_u 1c
  echo up > "$W/docs/up.txt"; up_push up-docs
  echo staged >> "$R/other.txt"; G -C "$R" add other.txt; echo tree >> "$R/other.txt"
  local c0 w0; c0="$("$REAL_GIT" -C "$R" diff --cached --binary other.txt | sha256sum)"; w0="$("$REAL_GIT" -C "$R" diff --binary other.txt | sha256sum)"
  run --update -y --no-build
  chk "código 0 (obtive $RC)" test "$RC" -eq 0
  chk "a parte do índice continua igual" test "$("$REAL_GIT" -C "$R" diff --cached --binary other.txt | sha256sum)" = "$c0"
  chk "a parte da árvore continua igual" test "$("$REAL_GIT" -C "$R" diff --binary other.txt | sha256sum)" = "$w0"
  chk "o arquivo novo chegou" test -f "$R/docs/up.txt"
}
u1_colisoes() { # novo arquivo do upstream no mesmo caminho de um não rastreado e de um ignorado: backup verificado, nada perdido
  new_u 1d
  echo "do upstream" > "$W/meu-arquivo.txt"; mkdir -p "$W/hooks"; echo "hook upstream" > "$W/hooks/apply"; G -C "$W" add -f hooks/apply; up_push up-colisao
  echo meu > "$R/meu-arquivo.txt"; echo "meu hook" > "$R/hooks/apply"
  run --update -y --no-build
  chk "código 0 (obtive $RC)" test "$RC" -eq 0
  chk "avisa que guardou os arquivos seus" out_has 'guardad|backup'
  local b; b="$(ls -d "$H"/.config/bspwm-serp-backup-update-* 2>/dev/null | head -1)"
  chk "existe a pasta de backup da atualização" test -n "$b"
  chk "o não rastreado está no backup, idêntico (cmp)" bash -c "f=\$(find '$b' -type f -name meu-arquivo.txt | head -1); [ -n \"\$f\" ] && [ \"\$(cat \"\$f\")\" = meu ]"
  chk "o ignorado (hooks/apply) está no backup, idêntico" bash -c "f=\$(find '$b' -type f -name apply | head -1); [ -n \"\$f\" ] && [ \"\$(cat \"\$f\")\" = 'meu hook' ]"
  chk "a versão nova ocupa o caminho" test "$(cat "$R/meu-arquivo.txt")" = "do upstream"
  chk "a pasta de backup é restrita (700)" test "$(mode "$b")" = 700
}
u1_ancestral_link() { # o upstream cria adir/novo.txt e o usuário tem `adir` como link para fora: não escreve através do link
  new_u 1e
  mkdir -p "$W/adir"; echo novo > "$W/adir/novo.txt"; up_push up-adir
  mkdir -p "$H/fora"; ln -s "$H/fora" "$R/adir"
  local s0; s0="$(gsnap "$R")"
  run --update -y --no-build
  chk "código ≠ 0 (obtive $RC)" test "$RC" -ne 0
  chk "nada foi escrito fora do repositório" bash -c "[ -z \"\$(ls -A '$H/fora')\" ]"
  chk "o link continua igual" test "$(readlink "$R/adir")" = "$H/fora"
  chk "estado idêntico" same_state "$s0"
  chk "mensagem explica o link" out_has 'link'
}
u1_falha_no_meio() { # índice trancado: a falha acontece DEPOIS do backup e a edição local tem de ficar onde estava
  new_u 1f
  echo upstream > "$W/notes.txt"; up_push up-notes
  echo "minha edição" > "$R/notes.txt"; printf 'local\0bin' > "$R/data.bin"
  local h0; h0="$("$REAL_GIT" -C "$R" rev-parse HEAD)"
  : > "$R/.git/index.lock"
  run --update -y --no-build
  chk "código ≠ 0 (obtive $RC)" test "$RC" -ne 0
  chk "HEAD no mesmo commit" head_is "$h0"
  chk "a edição local continua no arquivo" test "$(cat "$R/notes.txt")" = "minha edição"
  chk "o binário local continua" is_bytes "$R/data.bin" 'local\0bin'
  rm -f "$R/.git/index.lock"
}

u1_backup_falha() { # a cópia de segurança do atualizador falha (disco cheio): nada pode ser tocado
  new_u 1g
  echo upstream > "$W/notes.txt"; up_push up-notes
  echo "minha edição" > "$R/notes.txt"; printf 'local\0bin' > "$R/data.bin"
  local s0 h0; s0="$(gsnap "$R")"; h0="$("$REAL_GIT" -C "$R" rev-parse HEAD)"
  fake_cp
  run --update -y --no-build
  chk "backup falhou: código ≠ 0 (obtive $RC)" test "$RC" -ne 0
  chk "a injeção de falha foi atingida" test -s "$FAKE_CP_LOG"
  chk "mensagem fala da cópia de segurança" out_has 'backup|cópia de segurança'
  chk "HEAD no mesmo commit" head_is "$h0"
  chk "a edição local continua no arquivo" test "$(cat "$R/notes.txt")" = "minha edição"
  chk "estado idêntico (índice, árvore, binário)" same_state "$s0"
  unfake_cp
  # a mesma atualização sem falha: sucesso ao lado da falha, e a cópia confere
  run --update -y --no-build
  chk "sem falha: código 0 (obtive $RC)" test "$RC" -eq 0
  local b; b="$(ls -d "$H"/.config/bspwm-serp-backup-update-* | head -1)"
  chk "sem falha: o backup tem a edição, idêntica" test "$(cat "$b/arquivos/notes.txt")" = "minha edição"
  chk "sem falha: a versão nova ocupa o arquivo" test "$(cat "$R/notes.txt")" = upstream
}
u3_geracao_falha() { # compilou, mas o `serp apply` (geração das configs) falha: erro visível, pendência, retomada
  new_u 3e
  echo "// mudou" >> "$W/serp/src/main.rs"; up_push rust
  export FAKE_FAIL=1; run --update -y; unset FAKE_FAIL
  chk "geração falhou: código ≠ 0 (obtive $RC)" test "$RC" -ne 0
  chk "geração falhou: a mensagem diz que o serp apply falhou" out_has 'serp apply|configs|geração|geradas'
  chk "geração falhou: não diz 'Pronto'" out_no '^Pronto\.'
  chk "a compilação aconteceu uma vez" test "$(cargo_calls)" = 1
  run --update -y
  chk "retomada: código 0 (obtive $RC)" test "$RC" -eq 0
  chk "retomada: compilou de novo e gerou" test "$(cargo_calls)" = 2
}

u1_conflito_indice() { # arquivo que a versão nova também muda: índice ≠ árvore e outro apagado por você; tudo precisa estar no backup
  new_u 1h
  echo "upstream" > "$W/notes.txt"; echo "c-up" > "$W/c.txt"; up_push up-dois
  echo staged >> "$R/notes.txt"; G -C "$R" add notes.txt; echo tree >> "$R/notes.txt"          # índice ≠ árvore, no MESMO caminho
  rm "$R/c.txt"                                                                              # apagado por você; a versão nova mexe nele
  run --update -y --no-build
  chk "código 0 (obtive $RC)" test "$RC" -eq 0
  local b; b="$(ls -d "$H"/.config/bspwm-serp-backup-update-* | head -1)"
  chk "backup tem a versão da árvore (staged + tree)" bash -c "grep -q staged '$b/arquivos/notes.txt' && grep -q tree '$b/arquivos/notes.txt'"
  chk "patch do índice guarda só a parte staged" bash -c "grep -q '^+staged' '$b/conflitos-no-indice.patch' && ! grep -q '^+tree' '$b/conflitos-no-indice.patch'"
  chk "patch geral guarda as duas partes" bash -c "grep -q '^+staged' '$b/conflitos.patch' && grep -q '^+tree' '$b/conflitos.patch'"
  chk "o arquivo apagado por você está listado" grep -qx c.txt "$b/removidos-por-voce.txt"
  chk "os dois arquivos receberam a versão nova" bash -c "[ \"\$(cat '$R/notes.txt')\" = upstream ] && [ \"\$(cat '$R/c.txt')\" = c-up ]"
}

# ───────────────────────── cenário 3: atualização limpa devolve 0 e recompila só quando precisa ─────────────────────────
u3_limpa() {
  new_u 3a
  echo "# nota" >> "$W/docs/README.md"; up_push docs
  run --update -y
  chk "só documentação: código 0 (obtive $RC)" test "$RC" -eq 0
  chk "HEAD avançou para o upstream" head_is "$("$REAL_GIT" -C "$T/up.git" rev-parse main)"
  chk "só documentação: nenhuma compilação" test "$(cargo_calls)" = 0
  chk "não diz 'já atualizado' logo após atualizar" out_no 'já está na versão mais recente'
  echo "// mudou" >> "$W/serp/src/main.rs"; up_push rust
  run --update -y
  chk "mudou Rust: código 0 (obtive $RC)" test "$RC" -eq 0
  chk "mudou Rust: UMA compilação com --release --locked" test "$(cargo_calls)" = 1
  chk "a compilação rodou na pasta serp/" grep -q "serp/*$" <<<"$(cut -d' ' -f1 "$CARGO_LOG" | head -1)"
  chk "o Rust novo vira binário (serp apply rodou sem erro)" out_no 'falhou|erro'
  # --no-build respeita e lembra
  echo "// mudou de novo" >> "$W/serp/src/main.rs"; up_push rust2
  run --update -y --no-build
  chk "--no-build: código 0 (obtive $RC)" test "$RC" -eq 0
  chk "--no-build: não compilou" test "$(cargo_calls)" = 1
  chk "--no-build: avisa para recompilar" out_has 'recompil'
  run --update -y
  chk "execução seguinte retoma a compilação (código 0, obtive $RC)" test "$RC" -eq 0
  chk "execução seguinte compilou" test "$(cargo_calls)" = 2
  run --update -y
  chk "e a terceira não compila nem reinstala nada" test "$(cargo_calls)" = 2
  chk "terceira: já está na versão mais recente" out_has 'mais recente'
}
u3_build_falha() {
  new_u 3b
  echo "// mudou" >> "$W/serp/src/main.rs"; up_push rust
  local bin0; bin0="$(sha "$R/serp/target/release/serp")"
  export FAKE_CARGO_FAIL=1; run --update -y; unset FAKE_CARGO_FAIL
  chk "build falhou: código ≠ 0 (obtive $RC)" test "$RC" -ne 0
  chk "build falhou: mensagem diz que a compilação falhou" out_has 'compila'
  chk "o código novo já está no disco" head_is "$("$REAL_GIT" -C "$T/up.git" rev-parse main)"
  chk "a versão operacional (binário anterior) foi preservada" test "$(sha "$R/serp/target/release/serp")" = "$bin0"
  chk "o link bin/serp continua funcionando" test -x "$R/bin/serp"
  chk "não diz 'Pronto' como se tivesse dado certo" out_no '^Pronto\.'
  run --update -y
  chk "segunda execução retoma (código 0, obtive $RC)" test "$RC" -eq 0
  chk "segunda execução compilou de fato" test "$(cargo_calls)" = 2
  chk "segunda execução NÃO diz só 'já atualizado'" out_has 'retomando|compil'
  run --update -y
  chk "terceira: agora sim está atualizado" out_has 'mais recente'
  chk "terceira: sem nova compilação" test "$(cargo_calls)" = 2
}
mod_novo() {  # v2 do upstream com módulo novo
  sed -i 's/^ALL_MODULES=(.*)/ALL_MODULES=(bspwm terminals tmux gtk fastfetch novomod)/' "$W/install.sh"
  sed -i 's/    bspwm|terminals|tmux|gtk|fastfetch) MODULES+=("$1") ;;/    bspwm|terminals|tmux|gtk|fastfetch|novomod) MODULES+=("$1") ;;/' "$W/install.sh"
  printf '\ndo_novomod() { step "novomod"; [ -z "${FAKE_MOD_FAIL:-}" ] || return 1; echo x >> "$HOME/novomod.log"; }\n' > "$T/nm.sh"
  sed -i "/^do_uninstall() {/e cat $T/nm.sh" "$W/install.sh"
}
u3_modulo() {
  new_u 3c; mod_novo; up_push modulo
  run --update -y --no-build
  chk "módulo novo: código 0 (obtive $RC)" test "$RC" -eq 0
  chk "o módulo foi instalado uma vez" test "$(wc -l < "$H/novomod.log")" = 1
  run --update -y --no-build
  chk "repetir: código 0 (obtive $RC)" test "$RC" -eq 0
  chk "repetir: não reinstala o módulo" test "$(wc -l < "$H/novomod.log")" = 1
  # módulo que falha: erro visível, código ≠ 0, e a execução seguinte tenta de novo
  new_u 3d; mod_novo; up_push modulo; export FAKE_MOD_FAIL=1
  run --update -y --no-build; unset FAKE_MOD_FAIL
  chk "módulo falhou: código ≠ 0 (obtive $RC)" test "$RC" -ne 0
  chk "módulo falhou: diz qual módulo e como repetir" out_has 'novomod'
  chk "módulo falhou: não houve instalação" test ! -f "$H/novomod.log"
  run --update -y --no-build
  chk "retomada: instala o módulo pendente (código 0, obtive $RC)" test "$RC" -eq 0
  chk "retomada: o módulo foi instalado" test -f "$H/novomod.log"
}

# ───────────────────────── cenário 4: restauração de binários e conflitos ─────────────────────────
u4_restore() {
  new_u 4a
  printf 'up\0bin' > "$W/data.bin"; sed -i '1s/um/um-up/' "$W/t.txt"; echo c-up > "$W/c.txt"; up_push up-tudo
  printf 'me\0bin' > "$R/data.bin"; sed -i '10s/dez/dez-meu/' "$R/t.txt"; echo c-me > "$R/c.txt"
  run --update -y --no-build
  chk "update com conflitos: código 0 (obtive $RC)" test "$RC" -eq 0
  local b; b="$(ls -d "$H"/.config/bspwm-serp-backup-update-* | head -1)"
  chk "o backup guarda o binário do usuário (bytes)" is_bytes "$b/arquivos/data.bin" 'me\0bin'
  chk "o patch de conflitos é binário e usa índices completos" grep -qE '^index [0-9a-f]{40}\.\.[0-9a-f]{40}' "$b/conflitos.patch"
  chk "o arquivo atual é o do upstream" is_bytes "$R/data.bin" 'up\0bin'
  run --restore-changes -y
  chk "restaurar com binário dos dois lados e conflito real: código ≠ 0 (obtive $RC)" test "$RC" -ne 0
  chk "o texto sem conflito foi mesclado (as duas mudanças)" bash -c "grep -q um-up '$R/t.txt' && grep -q dez-meu '$R/t.txt'"
  chk "o conflito de texto deixou marcas no arquivo" grep -q '<<<<<<<' "$R/c.txt"
  chk "o git registra o conflito (entradas não mescladas)" bash -c "'$REAL_GIT' -C '$R' ls-files -u | grep -q 'c.txt'"
  chk "o binário atual não foi sobrescrito (continua o do upstream)" is_bytes "$R/data.bin" 'up\0bin'
  chk "diz onde está a versão do usuário do binário" out_has "$b/arquivos/data.bin|arquivos/data.bin"
  chk "a cópia do usuário continua intacta" is_bytes "$b/arquivos/data.bin" 'me\0bin'
  chk "NÃO declara sucesso total" out_no 'reaplicadas sem conflito'
  chk "só fala de marcadores porque existem" out_has '<<<<<<<|marca'
}
u4_restore_limpo() { # nada em conflito de verdade: sucesso real
  new_u 4b
  sed -i '1s/um/um-up/' "$W/t.txt"; up_push up-t
  sed -i '10s/dez/dez-meu/' "$R/t.txt"
  run --update -y --no-build
  chk "update: código 0 (obtive $RC)" test "$RC" -eq 0
  run --restore-changes -y
  chk "restaurar texto limpo: código 0 (obtive $RC)" test "$RC" -eq 0
  chk "as duas mudanças estão no arquivo" bash -c "grep -q um-up '$R/t.txt' && grep -q dez-meu '$R/t.txt'"
  chk "sem entradas não mescladas" bash -c "[ -z \"\$('$REAL_GIT' -C '$R' ls-files -u)\" ]"
  chk "não fala de marcadores de conflito" out_no '<<<<<<<'
  run --restore-changes -y
  chk "restaurar de novo (nada novo a fazer): código 0 (obtive $RC)" test "$RC" -eq 0
}
u4_backup_manual() { # backup feito à mão (versão anterior do backup, --all, pasta explícita), incluindo patch legado sem índice completo
  new_u 4c
  local bk="$H/bk-antigo"; mkdir -p "$bk/arquivos"
  printf 'me\0bin' > "$R/data.bin"; echo "mudei" >> "$R/notes.txt"
  G -C "$R" diff --binary --full-index HEAD > "$bk/todas-as-minhas-mudancas.patch"; cp -p "$R/data.bin" "$bk/arquivos/data.bin"; cp -p "$R/notes.txt" "$bk/arquivos/notes.txt"
  G -C "$R" checkout -q -- data.bin notes.txt
  run --restore-changes --all -y "$bk"
  chk "--all com pasta explícita: código 0 (obtive $RC)" test "$RC" -eq 0
  chk "o binário voltou com os mesmos bytes" is_bytes "$R/data.bin" 'me\0bin'
  chk "o texto voltou" grep -q mudei "$R/notes.txt"
  # sem mudanças a restaurar
  : > "$bk/todas-as-minhas-mudancas.patch"; G -C "$R" checkout -q -- . 2>/dev/null; local s0; s0="$(gsnap "$R")"
  run --restore-changes --all -y "$bk"
  chk "patch vazio: código 0 (obtive $RC)" test "$RC" -eq 0
  chk "patch vazio: nada mudou" same_state "$s0"
  # patch legado: o git gravou só "Binary files differ" (sem dados): não dá para restaurar o binário e NÃO pode dizer que deu certo
  printf 'me\0bin' > "$R/data.bin"; echo "mudei" >> "$R/notes.txt"
  G -C "$R" diff HEAD > "$bk/todas-as-minhas-mudancas.patch"; cp -p "$R/data.bin" "$bk/arquivos/data.bin"; G -C "$R" checkout -q -- data.bin notes.txt
  run --restore-changes --all -y "$bk"
  chk "patch legado sem dados do binário: código ≠ 0 (obtive $RC)" test "$RC" -ne 0
  chk "o texto foi restaurado mesmo assim" grep -q mudei "$R/notes.txt"
  chk "o binário atual não foi tocado" is_bytes "$R/data.bin" 'old\0bytes'
  chk "aponta a cópia verificada do binário" out_has 'arquivos/data.bin'
  # sem backup nenhum
  new_u 4d; run --restore-changes -y
  chk "sem backup: código ≠ 0 (obtive $RC)" test "$RC" -ne 0
  chk "sem backup: mensagem clara" out_has 'nenhum backup|não encontrei'
}

# ───────────────────────── cenário 5: renomeações e nomes difíceis ─────────────────────────
u5_renomeacao() {
  new_u 5a
  G -C "$W" mv before.txt after.txt; G -C "$W" mv 'old|name.txt' 'new name.txt'; up_push renomeia
  echo "editei" >> "$R/before.txt"; echo "editei também" >> "$R/old|name.txt"
  local s0; s0="$(gsnap "$R")"
  run --plan
  chk "--plan: código 0 (obtive $RC)" test "$RC" -eq 0
  chk "--plan mostra a renomeação before.txt → after.txt" out_has 'before\.txt.*after\.txt'
  chk "--plan NÃO promete preservar before.txt" bash -c "! grep -E 'before\.txt' '$T/o' | grep -qE 'fica como está'"
  chk "--plan marca before.txt como arquivo que a versão nova também muda" bash -c "grep -E 'before\.txt' '$T/o' | grep -qE 'TAMBÉM|backup'"
  chk "--plan: o nome com | continua inteiro e em conflito" bash -c "grep -F 'old|name.txt' '$T/o' | grep -qE 'TAMBÉM|backup'"
  chk "--plan: o nome novo com espaço aparece inteiro" out_has 'new name\.txt'
  chk "--plan não alterou nada" same_state "$s0"
  run --update -y --no-build
  chk "update: código 0 (obtive $RC)" test "$RC" -eq 0
  chk "update: after.txt existe, before.txt não" bash -c "[ -f '$R/after.txt' ] && [ ! -e '$R/before.txt' ]"
  chk "update: 'new name.txt' existe" test -f "$R/new name.txt"
  local b; b="$(ls -d "$H"/.config/bspwm-serp-backup-update-* | head -1)"
  chk "o backup guarda a edição de before.txt" bash -c "grep -q editei '$b/arquivos/before.txt'"
  chk "o backup guarda a edição de 'old|name.txt'" bash -c "grep -q 'editei também' '$b/arquivos/old|name.txt'"
}
u5_nomes() {
  new_u 5b
  local n1 n2 n3 n4 n5; n1='com espaço.txt'; n2='acentuação-ç.txt'; n3='barra|vertical.txt'; n4=$'tab\there.txt'; n5=$'nova\nlinha.txt'
  local n; for n in "$n1" "$n2" "$n3" "$n4" "$n5"; do echo "$n" > "$W/$n"; done; up_push nomes
  run --plan
  chk "--plan: código 0 (obtive $RC)" test "$RC" -eq 0
  chk "--plan lista nome com espaço" out_has 'com espaço\.txt'
  chk "--plan lista nome acentuado" out_has 'acentuação-ç\.txt'
  chk "--plan lista nome com barra vertical" out_has 'barra\|vertical\.txt'
  chk "--plan mostra a tabulação escapada" out_has 'tab\\there\.txt'
  chk "--plan mostra a quebra de linha escapada" out_has 'nova\\nlinha\.txt'
  chk "--plan não quebrou a lista em linhas falsas" bash -c "! grep -qxE 'linha\.txt.*' '$T/o'"
  run --update -y --no-build
  chk "update: código 0 (obtive $RC)" test "$RC" -eq 0
  for n in "$n1" "$n2" "$n3" "$n4" "$n5"; do chk "existe o arquivo $(printf '%q' "$n")" test -f "$R/$n"; done
}
u5_produtor() { # o git que produz a lista falha antes de emitir registros: o plano não pode virar "já atualizado"
  new_u 5c
  echo up > "$W/docs/up.txt"; up_push up
  cat > "$T/bin/git" <<FAKE
#!/bin/sh
case " \$* " in *" diff "*"--name-status"*) echo "fatal: falha simulada do git diff" >&2; exit 128 ;; esac
exec "$REAL_GIT" "\$@"
FAKE
  chmod +x "$T/bin/git"
  local s0; s0="$(gsnap "$R")"
  run --plan
  chk "--plan com git quebrado: código ≠ 0 (obtive $RC)" test "$RC" -ne 0
  chk "--plan não afirma que está atualizado" out_no 'mais recente|já está'
  chk "--plan mostra o erro" out_has 'falha|erro|git diff'
  run --update -y --no-build
  chk "--update com git quebrado: código ≠ 0 (obtive $RC)" test "$RC" -ne 0
  chk "--update: nada mudou" same_state "$s0"
  rm -f "$T/bin/git"
}

# ───────────────────────── plano, dry-run, referência desatualizada ─────────────────────────
u6_plano() {
  new_u 6a
  echo "// mudou" >> "$W/serp/src/main.rs"; echo "x" >> "$W/docs/README.md"; up_push up
  echo "minha" >> "$R/other.txt"; local s0; s0="$(gsnap "$R")"
  run --plan
  chk "--plan: código 0 (obtive $RC)" test "$RC" -eq 0
  chk "--plan mostra a revisão original" out_has "$("$REAL_GIT" -C "$R" rev-parse --short HEAD)"
  chk "--plan mostra a revisão alvo" out_has "$("$REAL_GIT" -C "$T/up.git" rev-parse --short main)"
  chk "--plan informa a necessidade de recompilar" out_has 'recompil'
  chk "--plan informa onde ficará o backup" out_has 'backup'
  chk "--plan não alterou HEAD/índice/árvore" same_state "$s0"
  chk "--plan não criou backup, trava nem pendência" bash -c "! ls -d '$H'/.config/bspwm-serp-backup-* >/dev/null 2>&1 && [ ! -e '$H/.local/state/bspwm-serp/install.lock' ] && [ ! -e '$H/.local/state/bspwm-serp/update.pending' ]"
  run --update --dry-run -y
  chk "--update --dry-run: código 0 (obtive $RC)" test "$RC" -eq 0
  chk "--dry-run não alterou nada" same_state "$s0"
  chk "--dry-run não criou backup nem pendência" bash -c "! ls -d '$H'/.config/bspwm-serp-backup-* >/dev/null 2>&1 && [ ! -e '$H/.local/state/bspwm-serp/update.pending' ]"
  chk "--dry-run não compilou" test "$(cargo_calls)" = 0
}
u6_offline() {
  new_u 6b
  echo "x" >> "$W/docs/README.md"; up_push up
  "$REAL_GIT" -C "$R" fetch -q origin                       # o cache local já conhece a v2
  "$REAL_GIT" -C "$R" remote set-url origin "$T/nao-existe.git"
  local s0; s0="$(gsnap "$R")"
  run --plan
  chk "--plan offline: código 0 (obtive $RC)" test "$RC" -eq 0
  chk "--plan avisa que usa dados em cache" out_has 'cache|última versão já baixada'
  run --update -y --no-build
  chk "--update -y offline recusa (código ≠ 0, obtive $RC)" test "$RC" -ne 0
  chk "--update -y offline explica o motivo" out_has 'cache|desatualizad|consult'
  chk "--update -y offline: nada mudou" same_state "$s0"
}
u6_estado_mudou() { # o repositório muda entre o plano e a gravação (hook de teste roda depois da confirmação)
  new_u 6c
  echo "x" >> "$W/docs/README.md"; up_push up
  local h0; h0="$("$REAL_GIT" -C "$R" rev-parse HEAD)"
  NORI_TEST_AFTER_CONFIRM="echo mudei-no-meio >> '$R/notes.txt'" run --update -y --no-build
  chk "estado mudou: código ≠ 0 (obtive $RC)" test "$RC" -ne 0
  chk "estado mudou: HEAD no mesmo commit" head_is "$h0"
  chk "estado mudou: a edição feita no meio continua" grep -q mudei-no-meio "$R/notes.txt"
  chk "estado mudou: diz que o estado mudou" out_has 'mudou|estado'
}
u6_andamento() { # operação do git em andamento / HEAD solto: recusa antes de escrever
  new_u 6d
  echo "x" >> "$W/docs/README.md"; up_push up
  "$REAL_GIT" -C "$R" checkout -q --detach; local s0; s0="$(gsnap "$R")"
  run --update -y --no-build
  chk "HEAD solto: código ≠ 0 (obtive $RC)" test "$RC" -ne 0
  chk "HEAD solto: mensagem clara" out_has 'detached|solto|branch'
  chk "HEAD solto: nada mudou" same_state "$s0"
}

# ───────────────────────── menu ─────────────────────────
u7_menu() {
  new_u 7
  echo upstream > "$W/notes.txt"; up_push up
  echo local > "$R/notes.txt"; G -C "$R" commit -qam local                # divergência conflitante
  unset NORI_MENU_DRYRUN
  local o rc
  o="$(cd "$R" && printf '219' | NORI_MENU_FORCE=1 env -u GIT_OPTIONAL_LOCKS ./install.sh --menu 2>&1)"; rc=$?
  chk "o menu continua e sai com 0 depois do erro (obtive $rc)" test "$rc" -eq 0
  chk "o menu mostra que a ação falhou" grep -qiE 'falhou|✘' <<<"$o"
  chk "o menu diz qual ação falhou (--update) e o código" grep -qE -- '--update.*(código|rc)|(código|rc).*--update' <<<"$o"
  chk "o menu não diz 'Pronto' depois da falha" bash -c "! grep -qE '^Pronto|Pronto\\.' <<<\"\$0\"" "$o"
  chk "o menu não sugere reset --hard" bash -c "! grep -q 'reset --hard' <<<\"\$0\"" "$o"
}

t "cenário 1 · divergência conflitante preserva HEAD, índice, binário e árvore (com e sem -y)" u1_conflito
t "cenário 1 · divergência compatível é mesclada e mantém tudo o que é local" u1_compativel
t "cenário 1 · índice ≠ árvore no mesmo caminho sobrevive à atualização" u1_indice_arvore
t "cenário 1 · colisões com não rastreado/ignorado vão para backup verificado" u1_colisoes
t "cenário 1 · caminho novo atrás de link local não escreve fora do repositório" u1_ancestral_link
t "cenário 1 · falha no meio (índice trancado) não perde edições" u1_falha_no_meio
t "cenário 1 · conflito com índice ≠ árvore e arquivo apagado por você: tudo no backup" u1_conflito_indice
t "cenário 1 · falha ao gravar o backup do atualizador não toca em nada" u1_backup_falha
t "cenário 3 · atualização limpa: código 0, compila só quando o Rust muda, --no-build" u3_limpa
t "cenário 3 · compilação falha: preserva o binário e retoma depois" u3_build_falha
t "cenário 3 · geração das configs (serp apply) falha depois de compilar" u3_geracao_falha
t "cenário 3 · módulo novo (instala 1×, falha visível e retomada)" u3_modulo
t "cenário 4 · restaurar: binário nos dois lados, conflito real e texto limpo" u4_restore
t "cenário 4 · restaurar: texto limpo, repetição" u4_restore_limpo
t "cenário 4 · restaurar: backup manual, --all, pasta explícita, patch legado, sem backup" u4_backup_manual
t "cenário 5 · renomeação com edição local aparece certa no plano e na execução" u5_renomeacao
t "cenário 5 · nomes com espaço, acento, barra vertical, tabulação e quebra de linha" u5_nomes
t "cenário 5 · git que falha antes de emitir registros não vira 'atualizado'" u5_produtor
t "plano · --plan/--dry-run sem efeitos e com revisões, backup e recompilação" u6_plano
t "plano · sem consulta ao GitHub usa cache e recusa atualizar sob -y" u6_offline
t "plano · estado que muda entre a confirmação e a gravação aborta" u6_estado_mudou
t "plano · HEAD solto é recusado antes de escrever" u6_andamento
t "menu · falha da ação aparece, o menu continua e não há sucesso falso" u7_menu
exit $FAIL
