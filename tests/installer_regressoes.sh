#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# Copyright (c) 2026 Nori contributors
# Regressões do INSTALADOR (cenários 2, 6, 7 e 8 da missão de estabilização + robustez): falha de backup, link da raiz, propriedade
# dos links e fidelidade byte a byte na remoção. Cada cenário confere separadamente código de saída, mensagens, bytes, permissões e links,
# e põe o caso de sucesso ao lado do de falha. Tudo num HOME descartável, com cp/serp falsos.
# Uso: tests/installer_regressoes.sh        (NORI_SRC=/outra/arvore testa outra revisão)
set -uo pipefail
# shellcheck source=tests/regr_lib.sh
. "$(dirname "${BASH_SOURCE[0]}")/regr_lib.sh"

# instala numa casa nova: $R = projeto em ~/.config/bspwm-serp (cópia da árvore de teste)
new_home() {
  isolate "$T/home$1"; rm -rf "$H"; isolate "$T/home$1"
  R="$H/.config/bspwm-serp"; copy_tree "$R"; fake_serp "$R"
}
inst() { (cd "$R" && ./install.sh --no-build "${@:-bspwm}" >"$T/out.txt" 2>&1); }
unin() { (cd "$R" && ./install.sh --uninstall >"$T/out.txt" 2>&1); }
out_has() { grep -qiE "$1" "$T/out.txt"; }


# ───────────────────────── cenário 2: falha de backup aborta e desfaz ─────────────────────────
mk_terms() { mkdir -p "$H/.config/kitty" "$H/.config/ghostty"; printf 'font_size 12\nmap ctrl+t new_tab\n' > "$H/.config/kitty/kitty.conf"; chmod 640 "$H/.config/kitty/kitty.conf"
  printf 'theme = x\n' > "$H/.config/ghostty/config"; chmod 600 "$H/.config/ghostty/config"; }

c2_falha() { # todas as cópias de backup falham
  new_home 2a; mk_terms; fake_cp; local k0 g0 a; k0="$(sha "$H/.config/kitty/kitty.conf")"; g0="$(sha "$H/.config/ghostty/config")"; a="$(snap)"
  inst terminals; local rc=$?
  chk "código de saída ≠ 0 (obtive $rc)" test "$rc" -ne 0
  chk "mensagem fala do backup" out_has 'backup|cópia de segurança'
  chk "a injeção de falha foi atingida" test -s "$FAKE_CP_LOG"
  chk "kitty.conf com os mesmos bytes" test "$(sha "$H/.config/kitty/kitty.conf")" = "$k0"
  chk "kitty.conf com a mesma permissão" test "$(mode "$H/.config/kitty/kitty.conf")" = 640
  chk "kitty.conf sem o include novo" bash -c "! grep -q kitty-colors '$H/.config/kitty/kitty.conf'"
  chk "ghostty intacto" test "$(sha "$H/.config/ghostty/config")" = "$g0"
  chk "nenhuma linha falsa no manifesto" man_empty_of line
  chk "HOME idêntico ao de antes" test "$a" = "$(snap)"
  unfake_cp
}
c2_segunda() { # a 1ª cópia passa (kitty é alterado) e a 2ª falha (ghostty): desfaz a 1ª
  new_home 2b; mk_terms; fake_cp; export FAKE_CP_PASS=1; local k0 g0 a; k0="$(sha "$H/.config/kitty/kitty.conf")"; g0="$(sha "$H/.config/ghostty/config")"; a="$(snap)"
  inst terminals; local rc=$?
  chk "código de saída ≠ 0 (obtive $rc)" test "$rc" -ne 0
  chk "as duas tentativas de backup aconteceram" test "$(wc -l < "$FAKE_CP_LOG")" -ge 2
  chk "kitty.conf voltou idêntico (bytes)" test "$(sha "$H/.config/kitty/kitty.conf")" = "$k0"
  chk "kitty.conf manteve a permissão" test "$(mode "$H/.config/kitty/kitty.conf")" = 640
  chk "ghostty intacto" test "$(sha "$H/.config/ghostty/config")" = "$g0"
  chk "manifesto sem linhas" man_empty_of line
  chk "HOME idêntico ao de antes" test "$a" = "$(snap)"
  unset FAKE_CP_PASS; unfake_cp
}
c2_sucesso() { # sem falha: backup verificado, restrito e idêntico ao original
  new_home 2c; mk_terms; local k0 b; k0="$(sha "$H/.config/kitty/kitty.conf")"
  inst terminals; local rc=$?
  chk "código 0 (obtive $rc)" test "$rc" -eq 0
  chk "include do kitty acrescentado uma vez" test "$(grep -c kitty-colors "$H/.config/kitty/kitty.conf")" = 1
  chk "kitty.conf manteve a permissão 640" test "$(mode "$H/.config/kitty/kitty.conf")" = 640
  b="$(find "$H/.config" -maxdepth 2 -path '*bspwm-serp-backup-*' -type f -name '*kitty.conf' | head -1)"
  chk "existe backup do kitty.conf" test -n "$b"
  chk "o backup tem os bytes originais" test "$(sha "${b:-/nao}")" = "$k0"
  chk "o backup mantém a permissão 640" test "$(mode "${b:-/nao}")" = 640
  chk "a pasta de backup é restrita (700)" test "$(mode "$(dirname "${b:-/nao}")")" = 700
  chk "manifesto registra a alteração" man_has_kind line
  unin; chk "remover devolve os bytes originais" test "$(sha "$H/.config/kitty/kitty.conf")" = "$k0"
}
c2_symlink() { # kitty.conf é link simbólico (dotfiles): a edição vai ao destino, o link permanece e a remoção restaura o destino
  new_home 2d; mkdir -p "$H/.config/kitty" "$H/dot"; printf 'font_size 12' > "$H/dot/kitty.conf"; ln -s "$H/dot/kitty.conf" "$H/.config/kitty/kitty.conf"
  local k0; k0="$(sha "$H/dot/kitty.conf")"
  inst terminals; local rc=$?
  chk "código 0 (obtive $rc)" test "$rc" -eq 0
  chk "o link continua sendo link para o mesmo destino" test "$(readlink "$H/.config/kitty/kitty.conf")" = "$H/dot/kitty.conf"
  chk "o include entrou no arquivo de destino" grep -q kitty-colors "$H/dot/kitty.conf"
  unin
  chk "o link continua igual após remover" test "$(readlink "$H/.config/kitty/kitty.conf")" = "$H/dot/kitty.conf"
  chk "o destino voltou com os mesmos bytes" test "$(sha "$H/dot/kitty.conf")" = "$k0"
  # link quebrado: recusa em vez de criar arquivo pelo caminho do link
  new_home 2e; mkdir -p "$H/.config/kitty"; ln -s "$H/nao-existe" "$H/.config/kitty/kitty.conf"; local a; a="$(snap)"
  inst terminals; rc=$?
  chk "link quebrado: código ≠ 0 (obtive $rc)" test "$rc" -ne 0
  chk "link quebrado: nada foi criado" test "$a" = "$(snap)"
  chk "link quebrado: mensagem clara" out_has 'link|quebrad'
}

# ───────────────────────── cenário 6: falha fora do diretório padrão ─────────────────────────
c6() {
  new_home 6; local C="$H/clone/Nori"; mkdir -p "$H/clone"; mv "$R" "$C"; R="$C"   # o clone mora fora de ~/.config/bspwm-serp
  local a; a="$(snap)"
  FAKE_FAIL=1 inst bspwm; local rc=$?
  chk "falha no apply: código ≠ 0 (obtive $rc)" test "$rc" -ne 0
  chk "o link ~/.config/bspwm-serp não ficou" bash -c "[ ! -e '$H/.config/bspwm-serp' ] && [ ! -L '$H/.config/bspwm-serp' ]"
  chk "o clone continua lá" test -f "$C/install.sh"
  chk "o serp compilado do clone continua lá" test -x "$C/serp/target/release/serp"
  chk "HOME idêntico ao de antes" test "$a" = "$(snap)"
  chk "manifesto sem links" man_empty_of link
  # sucesso
  inst bspwm; rc=$?
  chk "sucesso: código 0 (obtive $rc)" test "$rc" -eq 0
  chk "sucesso: ~/.config/bspwm-serp → clone" test "$(readlink "$H/.config/bspwm-serp")" = "$C"
  unin
  chk "remoção tirou o link da raiz" bash -c "[ ! -e '$H/.config/bspwm-serp' ] && [ ! -L '$H/.config/bspwm-serp' ]"
  chk "remoção não apagou o clone" test -f "$C/install.sh"
  # link preexistente apontando para o clone: é do usuário, fica
  ln -s "$C" "$H/.config/bspwm-serp"; inst bspwm; rc=$?
  chk "link preexistente: instala (código 0, obtive $rc)" test "$rc" -eq 0
  unin
  chk "link preexistente da raiz permanece" test "$(readlink "$H/.config/bspwm-serp")" = "$C"
  rm -f "$H/.config/bspwm-serp"
  # destino trocado pelo usuário depois da instalação: preservado
  inst bspwm; ln -sfn /outro/lugar "$H/.config/bspwm-serp"; unin
  chk "link trocado pelo usuário permanece" test "$(readlink "$H/.config/bspwm-serp")" = "/outro/lugar"
  chk "avisa que preservou" out_has 'preservad'
}

# ───────────────────────── cenário 7: remoção respeita o que já existia ─────────────────────────
c7() {
  new_home 7
  ln -s "$R/bin/serp" "$H/.local/bin/nori"                                  # já existia, apontando para o mesmo alvo
  local a; a="$(snap)"
  inst bspwm; local rc=$?
  chk "instalar: código 0 (obtive $rc)" test "$rc" -eq 0
  chk "link serp criado" test "$(readlink "$H/.local/bin/serp")" = "$R/bin/serp"
  unin; rc=$?
  chk "remover: código 0 (obtive $rc)" test "$rc" -eq 0
  chk "o link preexistente nori continua" test "$(readlink "$H/.local/bin/nori")" = "$R/bin/serp"
  chk "o link serp (criado pelo Nori) foi removido" bash -c "[ ! -L '$H/.local/bin/serp' ] && [ ! -e '$H/.local/bin/serp' ]"
  chk "o link bspwm (criado pelo Nori) foi removido" bash -c "[ ! -L '$H/.config/bspwm' ]"
  chk "avisa que preservou o preexistente" out_has 'preservad|já existia'
  chk "HOME idêntico ao de antes (só o link preexistente)" test "$a" = "$(snap)"
  # duas instalações e duas remoções: o link preexistente nunca vira "do Nori"
  inst bspwm; inst bspwm; unin; unin
  chk "depois de 2 instalações e 2 remoções o nori preexistente continua" test "$(readlink "$H/.local/bin/nori")" = "$R/bin/serp"
  chk "HOME idêntico (2×2)" test "$a" = "$(snap)"
  # propriedade de uma instalação anterior legítima é conservada na reinstalação
  rm -f "$H/.local/bin/nori"; inst bspwm; inst bspwm; unin
  chk "link criado pelo Nori numa instalação legítima some mesmo após reinstalar" bash -c "[ ! -L '$H/.local/bin/nori' ]"
  # link quebrado preexistente é substituído e restaurado
  new_home 7b; ln -s /nao/existe "$H/.local/bin/serp"; a="$(snap)"; inst bspwm; unin
  chk "link quebrado volta como estava" test "$a" = "$(snap)"
  chk "o link quebrado continua apontando para o mesmo lugar" test "$(readlink "$H/.local/bin/serp")" = /nao/existe
  # link de terceiros: nunca removido
  new_home 7c; echo x > "$H/terceiro"; ln -s "$H/terceiro" "$H/.local/bin/nori"; a="$(snap)"; inst bspwm; unin
  chk "link de terceiros volta como estava" test "$(readlink "$H/.local/bin/nori")" = "$H/terceiro"
  chk "HOME idêntico (terceiros)" test "$a" = "$(snap)"
  # manifesto ausente: link de terceiros fica; sem prova de propriedade o Nori só remove o que aponta para ele (instalação legada)
  new_home 7d; ln -s "$H/terceiro" "$H/.local/bin/serp"; ln -s "$R/bin/serp" "$H/.local/bin/nori"; a="$(snap)"; unin; local rc2=$?
  chk "sem manifesto: código 0 (obtive $rc2)" test "$rc2" -eq 0
  chk "sem manifesto: link de terceiros fica" test "$(readlink "$H/.local/bin/serp")" = "$H/terceiro"
  chk "sem manifesto: explica o que fez" out_has 'sem manifesto'
  # manifesto legado (formato antigo, sem cabeçalho) continua legível
  new_home 7e; ln -s "$R/bin/serp" "$H/.local/bin/serp"; mkdir -p "$(dirname "$MAN")"
  printf 'link\t%s\t%s\t\nmodule\tbspwm\n' "$H/.local/bin/serp" "$R/bin/serp" > "$MAN"
  unin; rc=$?
  chk "manifesto legado: código 0 (obtive $rc)" test "$rc" -eq 0
  chk "manifesto legado: o link registrado foi removido" bash -c "[ ! -L '$H/.local/bin/serp' ]"
  chk "manifesto legado: o manifesto foi arquivado" bash -c "! test -f '$MAN'"
}

# ───────────────────────── cenário 8: remoção byte a byte (kitty / ghostty) ─────────────────────────
# $1 = kitty|ghostty ; $2 = conteúdo original (printf) ; $3 = variante de edição posterior ; $4 = descrição
t8_case() {
  local term="$1" orig="$2" edit="$3" cfg line exp
  new_home "8$RANDOM"
  if [ "$term" = kitty ]; then cfg="$H/.config/kitty/kitty.conf"; line="include $R/generated/kitty-colors.conf"; else cfg="$H/.config/ghostty/config"; line="config-file = $R/generated/ghostty-colors"; fi
  mkdir -p "$(dirname "$cfg")"; printf "$orig" > "$cfg"; chmod 640 "$cfg"
  cp "$cfg" "$T/orig.bin"
  inst terminals; local rc=$?
  chk "[$term/$edit] instalou (código 0, obtive $rc)" test "$rc" -eq 0
  chk "[$term/$edit] o arquivo tem a linha do Nori" grep -qxF "$line" "$cfg"
  case "$edit" in
    nenhuma) exp="$T/orig.bin" ;;
    fim) printf 'minha_opcao 1\n' >> "$cfg"; { cat "$T/orig.bin"; [ -s "$T/orig.bin" ] && [ "$(tail -c1 "$T/orig.bin" | od -An -tx1 | tr -d ' ')" != 0a ] && printf '\n'; printf 'minha_opcao 1\n'; } > "$T/exp.bin"; exp="$T/exp.bin" ;;
    inicio) { printf '# topo\n'; cat "$cfg"; } > "$T/novo.cfg"; cat "$T/novo.cfg" > "$cfg"; { printf '# topo\n'; cat "$T/orig.bin"; } > "$T/exp.bin"; exp="$T/exp.bin" ;;
    duplicada) printf '%s\n' "$line" >> "$cfg"; { cat "$T/orig.bin"; [ -s "$T/orig.bin" ] && [ "$(tail -c1 "$T/orig.bin" | od -An -tx1 | tr -d ' ')" != 0a ] && printf '\n'; printf '%s\n' "$line"; } > "$T/exp.bin"; exp="$T/exp.bin" ;;
    ambigua) { printf '# topo\n'; cat "$cfg"; printf '%s\n' "$line"; } > "$T/novo.cfg"; cat "$T/novo.cfg" > "$cfg"; cp "$cfg" "$T/exp.bin"; exp="$T/exp.bin" ;;
  esac
  unin; rc=$?
  chk "[$term/$edit] remover: código 0 (obtive $rc)" test "$rc" -eq 0
  chk "[$term/$edit] bytes idênticos ao esperado (cmp)" cmp -s "$cfg" "$exp"
  chk "[$term/$edit] permissão 640 mantida" test "$(mode "$cfg")" = 640
  if [ "$edit" = ambigua ]; then
    chk "[$term/$edit] sinaliza revisão manual" out_has 'revis|manual|ambígu'
  else
    chk "[$term/$edit] a linha do Nori saiu (ou só a duplicada do usuário ficou)" bash -c "n=\$(grep -cxF '$line' '$cfg'); [ \"\$n\" = $([ "$edit" = duplicada ] && echo 1 || echo 0) ]"
  fi
}
c8() {
  local term orig edit
  for term in kitty ghostty; do
    for orig in 'font_size 12' 'font_size 12\n' 'font_size 12\r\nmap a b\r\n' ''; do
      for edit in nenhuma fim inicio duplicada; do
        # arquivo vazio não tem "início" a editar de forma distinta; cobre só nenhuma/fim
        [ -z "$orig" ] && [ "$edit" = inicio ] && continue
        t8_case "$term" "$orig" "$edit"
      done
    done
    t8_case "$term" 'font_size 12\nmap a b\n' ambigua
  done
  # arquivo criado pelo instalador: some inteiro (e a pasta, se foi criada por ele)
  new_home 8n; inst terminals; local rc=$?
  chk "arquivo novo: instalou (código 0, obtive $rc)" test "$rc" -eq 0
  chk "arquivo novo: criou kitty.conf" test -f "$H/.config/kitty/kitty.conf"
  unin
  chk "arquivo novo: removido junto com a pasta criada" bash -c "[ ! -e '$H/.config/kitty' ] && [ ! -e '$H/.config/ghostty' ]"
  # idempotência: instalar duas vezes não duplica nem muda os bytes da segunda
  new_home 8i; mkdir -p "$H/.config/kitty"; printf 'font_size 12' > "$H/.config/kitty/kitty.conf"; inst terminals; local s1; s1="$(sha "$H/.config/kitty/kitty.conf")"; inst terminals
  chk "instalar 2× não muda o arquivo" test "$(sha "$H/.config/kitty/kitty.conf")" = "$s1"
  chk "instalar 2× não duplica o include" test "$(grep -c kitty-colors "$H/.config/kitty/kitty.conf")" = 1
}

# ───────────────────────── robustez: backup exclusivo, trava, diário ─────────────────────────
rb_backup_exclusivo() {
  new_home r1; mkdir -p "$H/.config/bspwm"; echo um > "$H/.config/bspwm/bspwmrc"
  printf '#!/bin/sh\necho 20260101-000000\n' > "$T/bin/date"; chmod +x "$T/bin/date"        # mesmo "TS" nas duas execuções
  inst bspwm; local d1; d1="$(find "$H/.config" -maxdepth 1 -name 'bspwm-serp-backup-*' | sort)"
  rm -f "$H/.config/bspwm"; mkdir -p "$H/.config/bspwm"; echo dois > "$H/.config/bspwm/bspwmrc"     # outro arquivo seu, mesma data
  inst bspwm; local d2; d2="$(find "$H/.config" -maxdepth 1 -name 'bspwm-serp-backup-*' | sort)"
  rm -f "$T/bin/date"
  chk "duas execuções com o mesmo carimbo geram pastas de backup diferentes" test "$(wc -l <<<"$d2")" -ge 2
  local d; for d in $d2; do chk "backup $(basename "$d") só do dono (700)" test "$(mode "$d")" = 700; done
  chk "o backup da 1ª execução não foi sobrescrito" bash -c "grep -rqx um \$(echo '$d1' | head -1) 2>/dev/null"
}
rb_trava() {
  new_home r2; ( exec -a install.sh sleep 60 ) & local pid=$!
  mkdir -p "$H/.local/state/bspwm-serp/install.lock"; echo "$pid" > "$H/.local/state/bspwm-serp/install.lock/pid"
  local a; a="$(snap)"; inst bspwm; local rc=$?
  chk "outra execução em andamento: código ≠ 0 (obtive $rc)" test "$rc" -ne 0
  chk "mensagem fala da outra execução" out_has 'outra execução|em andamento|trava'
  chk "nada foi alterado" test "$a" = "$(snap)"
  kill "$pid" 2>/dev/null; wait "$pid" 2>/dev/null
  inst bspwm; rc=$?                                                                          # trava velha (processo morto): segue
  chk "trava de processo morto é ignorada (código 0, obtive $rc)" test "$rc" -eq 0
  chk "a trava foi liberada no fim" bash -c "[ ! -e '$H/.local/state/bspwm-serp/install.lock' ]"
}
rb_diario() { # o instalador morre (SIGKILL) no meio: a próxima execução desfaz o que ficou
  new_home r3; mkdir -p "$H/.config/bspwm"; echo meu > "$H/.config/bspwm/bspwmrc"; local a; a="$(snap)"
  cat > "$R/serp/target/release/serp" <<'FAKE'
#!/bin/sh
[ "$1" = apply ] && kill -9 "$PPID"
exit 0
FAKE
  inst bspwm; local rc=$?
  chk "a execução morreu (código ≠ 0, obtive $rc)" test "$rc" -ne 0
  chk "ficou lixo da execução interrompida (prova que o cenário foi atingido)" test "$a" != "$(snap)"
  fake_serp "$R"
  (cd "$R" && ./install.sh --uninstall >"$T/out.txt" 2>&1); rc=$?
  chk "a execução seguinte recupera (código 0, obtive $rc)" test "$rc" -eq 0
  chk "avisa da execução interrompida" out_has 'interromp'
  chk "HOME idêntico ao de antes da execução interrompida" test "$a" = "$(snap)"
}
rb_dry() {
  new_home r4; mk_terms; local a; a="$(snap)"
  (cd "$R" && ./install.sh --dry-run --no-build bspwm terminals >"$T/out.txt" 2>&1); local rc=$?
  chk "dry-run: código 0 (obtive $rc)" test "$rc" -eq 0
  chk "dry-run: nada mudou" test "$a" = "$(snap)"
  chk "dry-run: sem manifesto, sem trava, sem backup" bash -c "[ ! -e '$MAN' ] && [ ! -e '$H/.local/state/bspwm-serp/install.lock' ] && ! ls -d '$H'/.config/bspwm-serp-backup-* >/dev/null 2>&1"
}

t "cenário 2 · falha em todos os backups aborta sem alterar nada" c2_falha
t "cenário 2 · falha na SEGUNDA cópia desfaz a primeira alteração" c2_segunda
t "cenário 2 · sucesso: backup verificado, restrito e idêntico" c2_sucesso
t "cenário 2 · arquivo que é link simbólico (e link quebrado)" c2_symlink
t "cenário 6 · falha fora do diretório padrão não deixa o link da raiz" c6
t "cenário 7 · remoção não apaga link que já existia" c7
t "cenário 8 · remoção devolve o arquivo byte a byte (kitty/ghostty × LF/sem LF/CRLF × edições)" c8
t "robustez · backup exclusivo por execução e restrito" rb_backup_exclusivo
t "robustez · trava impede duas execuções e ignora trava velha" rb_trava
t "robustez · execução morta no meio é recuperada pelo diário" rb_diario
t "robustez · --dry-run não deixa nada" rb_dry
exit $FAIL
