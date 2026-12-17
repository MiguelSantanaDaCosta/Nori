#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# Copyright (c) 2026 Nori contributors
# Atualização do Nori sem perder o que VOCÊ mudou. Carregado pelo install.sh (não é executado direto).
#
# Como funciona (o repositório é um clone git; os seus arquivos pessoais — settings.toml, hooks/, generated/, sounds/ — não são rastreados e
# nunca são tocados):
#   1. `git fetch` e comparação com a versão nova: mostra os commits, os arquivos (com a área: código Rust, modelos, scripts, docs) e
#      os MÓDULOS/COMPONENTES NOVOS;
#   2. as suas edições no código se dividem em duas:
#        · em arquivos que a versão nova NÃO muda → ficam exatamente como estão;
#        · em arquivos que a versão nova também muda (conflito) → a SUA versão vai para um backup, junto com um diff em formato git
#          (`conflitos.patch`), e o arquivo recebe a versão nova;
#   3. `--restore-changes` reaplica as suas mudanças em cima da versão nova (git apply --3way: se houver conflito, deixa as marcas do git).
# Nada é apagado: tudo o que sai do lugar fica em ~/.config/bspwm-serp-backup-update-<data>/.
# shellcheck disable=SC2154,SC2120  # variáveis (HERE, TS, DRY, YES, B, Z…) e funções (say, ok, warn, err, step, ask, run) vêm do install.sh

gitr() { git -C "$HERE" "$@"; }

upd_backup_dirs() { ls -dt "$HOME"/.config/bspwm-serp-backup-update-* 2>/dev/null || true; }
upd_last_backup() { upd_backup_dirs | head -1; }

upd_need_git() {
  have git || { err "git não encontrado (instale o pacote git)"; return 1; }
  gitr rev-parse --git-dir >/dev/null 2>&1 || {
    err "$HERE não é um clone git: não dá para atualizar por aqui."
    say "  Instale pelo git para poder atualizar:  git clone https://github.com/MiguelSantanaDaCosta/Nori ~/.config/bspwm-serp"
    return 1
  }
}

upd_branch() { local b; b="$(gitr branch --show-current 2>/dev/null)"; echo "${b:-main}"; }

# área de um arquivo, para o relatório
upd_area() {
  case "$1" in
    serp/src/*|serp/build.rs|serp/Cargo.*) echo "código Rust (serp)" ;;
    serp/templates/*) echo "modelos das configs (templates)" ;;
    install.sh|scripts/*|bspwm/*|eww/scripts/*) echo "scripts / bspwmrc" ;;
    eww/*|rofi/*|dunst/*|picom/*|sxhkd/*) echo "temas e widgets" ;;
    docs/*|*.md) echo "documentação" ;;
    tests/*|.github/*) echo "testes / CI" ;;
    *) echo "outros" ;;
  esac
}

# nomes de módulos / componentes de uma revisão (HEAD = arquivo atual)
upd_modules_of() { # $1 = ref ou WORK
  local src
  if [ "$1" = WORK ]; then src="$(cat "$HERE/install.sh")"; else src="$(gitr show "$1:install.sh" 2>/dev/null)"; fi
  sed -n 's/^ALL_MODULES=(\(.*\)).*/\1/p' <<<"$src" | tr ' ' '\n' | grep -v '^$' || true
}
upd_components_of() {
  local src
  if [ "$1" = WORK ]; then src="$(cat "$HERE/install.sh")"; else src="$(gitr show "$1:install.sh" 2>/dev/null)"; fi
  awk '/^COMPONENTS=\(/,/^\)/' <<<"$src" | grep -oE '^  "[a-z]+' | tr -d ' "' || true
}

# ── análise ────────────────────────────────────────────────────────────────────
# preenche: UP_REF AHEAD BEHIND INCOMING (linhas "S\tarquivo") LOCALMOD CONFLICTS NEW_MODULES NEW_COMPONENTS
upd_analyze() {
  UP_REF="origin/$(upd_branch)"
  if [ "$DRY" = 1 ]; then
    warn "--dry-run: não consulto o GitHub; uso a última versão já baixada ($UP_REF)"
  else
    say "Consultando o GitHub…"
    gitr fetch --quiet origin 2>/dev/null || warn "não consegui consultar o GitHub (sem internet?); comparo com a última versão já baixada"
  fi
  gitr rev-parse --verify -q "$UP_REF" >/dev/null || { err "não achei $UP_REF (o remoto 'origin' existe? git remote -v)"; return 1; }
  AHEAD="$(gitr rev-list --count "$UP_REF..HEAD")"
  BEHIND="$(gitr rev-list --count "HEAD..$UP_REF")"
  # o que a versão nova traz = mudanças desde o ponto em que a sua cópia se separou do GitHub (seus commits locais não contam como "novidade")
  local base; base="$(gitr merge-base HEAD "$UP_REF" 2>/dev/null || gitr rev-parse HEAD)"
  mapfile -t INCOMING < <(gitr diff --name-status "$base" "$UP_REF" | tr '\t' '|')
  mapfile -t LOCALMOD < <(gitr diff --name-only HEAD)
  CONFLICTS=()
  local lf inc
  for lf in "${LOCALMOD[@]}"; do
    for inc in "${INCOMING[@]}"; do
      [ "${inc#*|}" = "$lf" ] && { CONFLICTS+=("$lf"); break; }
    done
  done
  mapfile -t NEW_MODULES < <(comm -13 <(upd_modules_of WORK | sort) <(upd_modules_of "$UP_REF" | sort))
  mapfile -t NEW_COMPONENTS < <(comm -13 <(upd_components_of WORK | sort) <(upd_components_of "$UP_REF" | sort))
}

upd_report() {
  step "Atualização do Nori  (${B}$(gitr rev-parse --short HEAD)${Z} → ${B}$(gitr rev-parse --short "$UP_REF")${Z})"
  if [ "$BEHIND" -eq 0 ]; then
    ok "o código já está na versão mais recente"
  else
    say "$BEHIND commit(s) novo(s) no GitHub:"
    gitr log --format='  • %h %s' "HEAD..$UP_REF" | head -15
    [ "$BEHIND" -gt 15 ] && say "  … e mais $((BEHIND - 15))"
    say ""
    say "Arquivos que mudam (por área):"
    local line s f area last=""
    while IFS='|' read -r s f; do
      area="$(upd_area "$f")"; printf '%s\t%s\t%s\n' "$area" "$s" "$f"
    done < <(printf '%s\n' "${INCOMING[@]}") | sort | while IFS=$'\t' read -r area s f; do
      [ "$area" != "$last" ] && { say "  ${B}$area${Z}"; last="$area"; }
      case "$s" in A) say "    + $f  (novo)" ;; D) say "    - $f  (removido)" ;; *) say "    ~ $f" ;; esac
    done
  fi
  if [ "${#NEW_MODULES[@]}" -gt 0 ] || [ "${#NEW_COMPONENTS[@]}" -gt 0 ]; then
    say ""
    say "${G}Novidades para instalar:${Z}"
    [ "${#NEW_MODULES[@]}" -gt 0 ] && say "  módulos:     ${NEW_MODULES[*]}"
    [ "${#NEW_COMPONENTS[@]}" -gt 0 ] && say "  componentes: ${NEW_COMPONENTS[*]}"
  fi
  say ""
  if [ "${#LOCALMOD[@]}" -eq 0 ]; then
    ok "você não editou nenhum arquivo do código: nada a preservar"
  else
    say "Suas edições no código (${#LOCALMOD[@]} arquivo(s)):"
    local f
    for f in "${LOCALMOD[@]}"; do
      if printf '%s\n' "${CONFLICTS[@]:-}" | grep -qxF -- "$f"; then
        say "  ${Y}!${Z} $f   ← a versão nova TAMBÉM muda este arquivo (vai para o backup; ele recebe a versão nova)"
      else
        say "  ${G}✔${Z} $f   (fica como está)"
      fi
    done
  fi
  if [ "$AHEAD" -gt 0 ]; then
    say ""
    warn "você tem $AHEAD commit(s) seu(s) que não estão no GitHub: serão preservados numa branch de backup e mesclados à versão nova"
  fi
  say ""
  say "${D}Seus arquivos pessoais (settings.toml, hooks/, sounds/, presets seus, generated/) nunca são tocados.${Z}"
}

# diff estilo git do que o GitHub traz (opcionalmente de um arquivo só)
upd_show_incoming_diff() {
  if [ -t 1 ] && have less; then gitr diff --color=always HEAD "$UP_REF" -- "$@" | less -R; else gitr diff HEAD "$UP_REF" -- "$@"; fi
}
# diff estilo git das SUAS edições
upd_show_local_diff() {
  if [ -t 1 ] && have less; then gitr diff --color=always HEAD -- "$@" | less -R; else gitr diff HEAD -- "$@"; fi
}

# ── aplicar ────────────────────────────────────────────────────────────────────
upd_apply() {
  [ "$BEHIND" -gt 0 ] || { ok "nada a atualizar no código"; return 0; }
  local ub="$HOME/.config/bspwm-serp-backup-update-$TS" old new f
  old="$(gitr rev-parse HEAD)"
  run mkdir -p "$ub/arquivos"
  if [ "${#LOCALMOD[@]}" -gt 0 ]; then
    if [ "$DRY" = 0 ]; then gitr diff HEAD > "$ub/todas-as-minhas-mudancas.patch"; fi
    for f in "${CONFLICTS[@]:-}"; do
      [ -n "$f" ] || continue
      if [ "$DRY" = 0 ]; then
        mkdir -p "$ub/arquivos/$(dirname "$f")"; cp -p "$HERE/$f" "$ub/arquivos/$f"
        gitr diff HEAD -- "$f" >> "$ub/conflitos.patch"
      else
        say "  [dry-run] backup de $f e do diff das suas mudanças"
      fi
    done
  fi
  # arquivos NÃO rastreados no seu disco que a versão nova também cria: vão para o backup (o git não sobrescreve)
  local line s p
  for line in "${INCOMING[@]}"; do
    s="${line%%|*}"; p="${line#*|}"
    if [ "$s" = A ] && [ -e "$HERE/$p" ] && ! gitr ls-files --error-unmatch "$p" >/dev/null 2>&1; then
      if [ "$DRY" = 0 ]; then mkdir -p "$ub/arquivos/$(dirname "$p")"; mv "$HERE/$p" "$ub/arquivos/$p"; fi
      warn "o arquivo $p (seu, não rastreado) coincide com um novo: guardado no backup"
    fi
  done
  if [ "$DRY" = 1 ]; then say "[dry-run] atualizaria $old → $(gitr rev-parse --short "$UP_REF")"; return 0; fi
  # as edições em conflito já estão no backup: o arquivo volta ao estado do git para a atualização poder entrar
  [ "${#CONFLICTS[@]}" -gt 0 ] && gitr checkout -q HEAD -- "${CONFLICTS[@]}"
  if [ "$AHEAD" -gt 0 ]; then
    local br="nori-minhas-mudancas-$TS"
    gitr branch "$br" HEAD
    # a mesclagem cria um commit: precisa de identidade (se você não configurou o git, usa uma provisória só para este commit)
    local gid=(-c "user.name=$(git config user.name 2>/dev/null || echo Nori)" -c "user.email=$(git config user.email 2>/dev/null || echo nori@localhost)")
    gitr diff "$UP_REF...HEAD" > "$ub/meus-commits.patch" || true
    if gitr "${gid[@]}" merge --no-edit -q "$UP_REF" >/dev/null 2>&1; then
      ok "seus commits foram mesclados à versão nova (e guardados na branch $br)"
    else
      gitr merge --abort >/dev/null 2>&1 || true
      gitr reset -q --hard "$UP_REF"
      warn "seus commits conflitam com a versão nova: voltei à versão nova. Eles estão na branch '$br' e em $ub/meus-commits.patch"
      [ -s "$ub/todas-as-minhas-mudancas.patch" ] && gitr apply --3way "$ub/todas-as-minhas-mudancas.patch" >/dev/null 2>&1 && ok "suas edições não commitadas foram reaplicadas"
    fi
  else
    gitr merge --ff-only -q "$UP_REF" || { err "o git recusou a atualização (veja a mensagem acima)"; return 1; }
  fi
  new="$(gitr rev-parse HEAD)"
  UPD_CHANGED="$(gitr diff --name-only "$old" "$new")"
  cat > "$ub/LEIA-ME.txt" <<EOF
Backup da atualização do Nori de $(date '+%F %T')   ($old → $new)

arquivos/                       as SUAS versões dos arquivos que a atualização também mudou (e dos seus que coincidiam com novos)
conflitos.patch                 as suas mudanças nesses arquivos, em formato git
todas-as-minhas-mudancas.patch  todas as suas edições de antes da atualização
meus-commits.patch              (se você tinha commits seus) o que eles mudavam

Para trazer as suas mudanças de volta em cima da versão nova:
    ./install.sh --restore-changes            (usa o backup mais recente; em conflito o git deixa as marcas <<<<<<<)
    ./install.sh --restore-changes --all      (reaplica TODAS as suas edições, não só as em conflito)
Ver o que você mudou:   git -C $HERE diff
Voltar à versão de antes da atualização (desfaz tudo):   git -C $HERE reset --hard $old
EOF
  ok "código atualizado: $(gitr rev-parse --short "$old") → $(gitr rev-parse --short "$new")"
  [ "${#CONFLICTS[@]}" -gt 0 ] && { say ""; warn "${#CONFLICTS[@]} arquivo(s) seu(s) receberam a versão nova; as suas mudanças estão em:"; say "    $ub/conflitos.patch"; say "  para trazê-las de volta:  ${B}./install.sh --restore-changes${Z}"; }
}

# módulos/componentes novos: instala se o usuário quiser
upd_new_modules() {
  [ "${#NEW_MODULES[@]}" -gt 0 ] || return 0
  say ""
  say "${G}Módulos novos nesta versão:${Z} ${NEW_MODULES[*]}"
  local m yy=(); [ "$YES" = 1 ] && yy=(-y)
  for m in "${NEW_MODULES[@]}"; do
    if ask "Instalar o módulo '$m' agora?"; then
      if [ "$DRY" = 1 ]; then say "[dry-run] ./install.sh $m"; else bash "$HERE/install.sh" --no-build "${yy[@]}" "$m" || warn "o módulo $m falhou (veja acima)"; fi
    else
      say "  (depois: ./install.sh $m)"
    fi
  done
}

do_update() {
  upd_need_git || return 1
  upd_analyze || return 1
  upd_report
  if [ "$BEHIND" -eq 0 ] && [ "${#NEW_MODULES[@]}" -eq 0 ]; then return 0; fi
  if [ "$DRY" = 0 ] && [ "$BEHIND" -gt 0 ]; then
    ask "Atualizar agora?" || { say "Nada foi alterado."; return 0; }
  fi
  UPD_CHANGED=""
  upd_apply || return 1
  if [ "$DRY" = 0 ]; then
    # recompila só se o código do serp mudou
    if grep -qE '^serp/(src/|templates/|Cargo\.|build\.rs)' <<<"$UPD_CHANGED"; then
      step "Recompilando (o código do serp mudou)"
      if [ "$BUILD" = 1 ]; then do_build; else warn "--no-build: lembre de recompilar (cd serp && cargo build --release --locked)"; fi
    else
      say "  (o código do serp não mudou: sem recompilar)"
    fi
  fi
  upd_new_modules
  say ""
  say "Pronto. Para o desktop usar a versão nova: ${B}Super+Shift+R${Z} (ou ${B}serp apply${Z}); mudanças no bspwmrc valem no próximo login."
}

# ── trazer as suas mudanças de volta ───────────────────────────────────────────
do_restore_changes() {
  upd_need_git || return 1
  local dir="${RESTORE_DIR:-$(upd_last_backup)}" patch
  [ -n "$dir" ] && [ -d "$dir" ] || { err "não encontrei nenhum backup de atualização (~/.config/bspwm-serp-backup-update-*)"; return 1; }
  if [ "${RESTORE_ALL:-0}" = 1 ]; then patch="$dir/todas-as-minhas-mudancas.patch"; else patch="$dir/conflitos.patch"; fi
  [ -s "$patch" ] || { warn "não há $(basename "$patch") em $dir: nada para trazer de volta"; return 0; }
  step "Trazendo suas mudanças de volta  ($(basename "$dir"))"
  say "Mudanças que serão reaplicadas:"; gitr apply --stat "$patch" 2>/dev/null | sed 's/^/  /' || true
  ask "Reaplicar em cima da versão atual?" || { say "Nada foi alterado."; return 0; }
  if [ "$DRY" = 1 ]; then say "[dry-run] git apply --3way $patch"; return 0; fi
  local errf; errf="$(mktemp)"
  if gitr apply --3way "$patch" 2>"$errf"; then
    ok "mudanças reaplicadas sem conflito"
  else
    warn "algumas mudanças conflitam com a versão nova. O git deixou marcas  <<<<<<<  =======  >>>>>>>  nos arquivos abaixo; resolva e rode:  git add <arquivo>"
    sed 's/^/    /' "$errf" | head -8
  fi
  rm -f "$errf"
  gitr status --short | sed 's/^/  /' | head -20
  say "Veja o resultado: ${B}git -C $HERE diff${Z}"
}

# patch das suas mudanças, para enviar ao projeto (pull request / e-mail)
do_make_patch() {
  upd_need_git || return 1
  mapfile -t mods < <(gitr diff --name-only HEAD)
  local out="${PATCH_OUT:-$PWD/nori-minhas-mudancas-$TS.patch}"
  if [ "${#mods[@]}" -eq 0 ] && [ "$(gitr rev-list --count "origin/$(upd_branch)..HEAD" 2>/dev/null || echo 0)" = 0 ]; then
    warn "você não mudou nenhum arquivo do código: não há o que enviar"; return 0
  fi
  if [ "$DRY" = 1 ]; then say "[dry-run] geraria $out com: ${mods[*]}"; return 0; fi
  gitr diff --binary "origin/$(upd_branch)" -- > "$out"
  ok "patch gerado: $out  (${#mods[@]} arquivo(s) editado(s) + commits seus, em relação ao GitHub)"
  say "  Para enviar: veja ${B}./install.sh --contribute${Z} (fork + pull request) ou mande o arquivo numa issue."
}

do_show_diff() {
  upd_need_git || return 1
  if [ -z "$(gitr diff --name-only HEAD)" ]; then ok "você não editou nenhum arquivo do código (git diff vazio)"; return 0; fi
  upd_show_local_diff
}

do_contribute() {
  cat <<EOF
${B}Como colaborar com o Nori${Z}   (licença MIT: o que você enviar entra sob a MIT)

  1. Faça um fork:      https://github.com/MiguelSantanaDaCosta/Nori  → botão "Fork"
  2. Aponte seu clone:  git -C $HERE remote add meu-fork git@github.com:SEU-USUARIO/Nori.git
  3. Crie uma branch:   git -C $HERE switch -c minha-melhoria
  4. Edite, teste:      cd $HERE/serp && cargo test --release     (e os scripts em tests/*.sh)
  5. Commite e envie:   git -C $HERE commit -am "o que mudou, e por quê"
                        git -C $HERE push meu-fork minha-melhoria     → abra o Pull Request no GitHub
  Sem usar fork?        ./install.sh --make-patch   gera um .patch com as suas edições para mandar numa issue.

  Onde ajudar:  corrigir bugs · testar em outra distribuição (Debian/Fedora ainda são experimentais) · novos presets e temas ·
                sons · traduções · documentação · testes em hardware (monitores, bateria, suspensão).
  Guia completo: $HERE/CONTRIBUTING.md        Dúvida ou bug: abra uma issue no GitHub.
EOF
}
