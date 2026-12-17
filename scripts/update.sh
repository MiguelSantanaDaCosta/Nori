#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# Copyright (c) 2026 Nori contributors
# Atualização do Nori sem perder o que VOCÊ mudou. Carregado pelo install.sh (não é executado direto).
#
# Como funciona (o repositório é um clone git; os seus arquivos pessoais — settings.toml, hooks/, generated/, sounds/ — não são rastreados e
# nunca são tocados, salvo se a versão nova cria um arquivo no MESMO caminho: aí o seu vai para o backup, verificado byte a byte):
#   1. `git fetch` e comparação com a versão nova: mostra revisão atual e alvo, os commits, os arquivos (com a área: código Rust, modelos,
#      scripts, docs; renomeações aparecem como "antigo → novo"), os módulos novos, o que vai para o backup e se precisa recompilar. Se a
#      consulta ao GitHub falhar, o plano usa a última versão já baixada (dados em cache) e avisa;
#   2. se você tem commits locais, a mesclagem é SIMULADA numa cópia isolada do repositório antes de tocar em qualquer coisa: com conflito,
#      a atualização PARA, não altera nada e explica o que fazer (nunca há `reset --hard` automático);
#   3. as suas edições se dividem em duas:
#        · em arquivos que a versão nova NÃO muda → ficam exatamente como estão (índice e árvore, binários inclusive);
#        · em arquivos que a versão nova também muda (conflito) → a SUA versão vai para um backup exclusivo (cópia conferida + patches
#          `git diff --binary --full-index`) e o arquivo recebe a versão nova. Se algo falhar depois disso, as suas edições voltam do backup;
#   4. o estado é conferido de novo antes de escrever (se algo mudou depois do plano, aborta);
#   5. `--restore-changes` reaplica as suas mudanças arquivo a arquivo: texto em 3 vias, binário sem mesclar (as duas versões ficam).
# Nada é apagado: tudo o que sai do lugar fica em ~/.config/bspwm-serp-backup-update-<data>-<sufixo>/.
# shellcheck disable=SC2154,SC2120,SC2034  # variáveis (HERE, TS, DRY, YES, STATE, B, Z…) e funções (say, ok, warn, err, step, ask, run) vêm do install.sh; arrays são lidos entre funções

gitr() { GIT_OPTIONAL_LOCKS=0 git -c diff.autoRefreshIndex=false -C "$HERE" "$@"; }   # nunca reescreve o índice (nem o refresh silencioso do git diff)
gitl() { GIT_OPTIONAL_LOCKS=0 git -c diff.autoRefreshIndex=false -C "$HERE" --literal-pathspecs "$@"; }   # caminhos literais (sem curingas/":" mágicos)

UPD_PEND="$STATE/update.pending"
INC_S=() INC_P=() INC_O=() LOC_S=() LOC_P=() LOC_O=()      # status, caminho (novo) e caminho antigo (renomeação/cópia)
COLL=() LINK_ANC=() CONFLICTS=() LOCALMOD=() MERGE_FILES=() NEW_MODULES=() NEW_COMPONENTS=() PEND_MODS=()
declare -A INC_TOUCH=() INC_REN=()
MERGE_OK=1 NEED_BUILD=0 FETCH_OK=1 PEND_BUILD=0 UPD_BACKUP="" PLAN_SIG=""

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
# nome para mostrar na tela: barra invertida, tabulação e quebra de linha viram \\ \t \n (o nome real nunca quebra a lista)
upd_disp() { local s="$1"; s="${s//\\/\\\\}"; s="${s//$'\n'/\\n}"; s="${s//$'\t'/\\t}"; printf '%s' "$s"; }
# lista legível: "a, b, c" (cada nome escapado)
upd_list() { local o="" x; for x in "$@"; do o+="${o:+, }$(upd_disp "$x")"; done; printf '%s' "$o"; }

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

# nomes de módulos / componentes de uma revisão (WORK = arquivo atual)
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

# ── pendências de uma atualização que não terminou (compilação ou módulo) ──────
upd_pending_add() { mkdir -p "$STATE" || return 1; grep -qxF -- "$1" "$UPD_PEND" 2>/dev/null || printf '%s\n' "$1" >> "$UPD_PEND"; }
upd_pending_del() {
  [ -f "$UPD_PEND" ] || return 0
  local t; t="$(mktemp)" || return 1
  grep -vxF -- "$1" "$UPD_PEND" > "$t" || true
  if [ -s "$t" ]; then cat "$t" > "$UPD_PEND"; else rm -f "$UPD_PEND"; fi
  rm -f "$t"
}
upd_pending_load() {
  PEND_BUILD=0; PEND_MODS=()
  [ -f "$UPD_PEND" ] || return 0
  local l
  while IFS= read -r l; do
    case "$l" in build) PEND_BUILD=1 ;; "module "*) PEND_MODS+=("${l#module }") ;; esac
  done < "$UPD_PEND"
}

# ── análise ────────────────────────────────────────────────────────────────────
# lê a saída de `git diff --name-status -z` (registros separados por NUL; renomeação/cópia trazem dois caminhos) para três arrays
upd_parse_ns() { # arquivo prefixo
  local f="$1" st a b
  local -n _s="$2_S" _p="$2_P" _o="$2_O"
  _s=(); _p=(); _o=()
  while IFS= read -r -d '' st; do
    case "$st" in
      R*|C*) IFS= read -r -d '' a || return 1; IFS= read -r -d '' b || return 1; _s+=("${st:0:1}"); _o+=("$a"); _p+=("$b") ;;
      *)     IFS= read -r -d '' a || return 1; _s+=("${st:0:1}"); _o+=(""); _p+=("$a") ;;
    esac
  done < "$f"
}

# o que o git não deixaria passar: operação em andamento, conflitos não resolvidos, HEAD solto
upd_state_guard() {
  local gd x
  gd="$(gitr rev-parse --absolute-git-dir)" || { err "não consegui ler o repositório git de $HERE"; return 1; }
  for x in MERGE_HEAD CHERRY_PICK_HEAD REVERT_HEAD rebase-merge rebase-apply; do
    if [ -e "$gd/$x" ]; then err "há uma operação do git em andamento em $HERE ($x). Conclua ou aborte (git -C $HERE status) e rode de novo. Nada foi alterado."; return 1; fi
  done
  if [ -n "$(gitr ls-files -u | head -1)" ]; then err "há conflitos do git não resolvidos em $HERE (git -C $HERE status). Resolva-os e rode de novo. Nada foi alterado."; return 1; fi
  if [ -z "$(gitr branch --show-current)" ]; then err "o repositório está com o HEAD solto (detached): volte para a sua branch (git -C $HERE switch main) e rode de novo. Nada foi alterado."; return 1; fi
}

# arquivos seus que ocupam o lugar de um arquivo NOVO da versão nova (não rastreados ou ignorados) e links que fariam a escrita sair do repositório
upd_find_collisions() {
  COLL=(); LINK_ANC=()
  local i s p a
  local -A seen=()
  for i in "${!INC_S[@]}"; do
    s="${INC_S[$i]}"; p="${INC_P[$i]}"
    case "$s" in A|R|C) ;; *) continue ;; esac
    a="$p"
    while a="$(dirname -- "$a")"; [ "$a" != "." ] && [ "$a" != "/" ]; do
      if [ -L "$HERE/$a" ]; then LINK_ANC+=("$a"); break
      elif [ -e "$HERE/$a" ] && [ ! -d "$HERE/$a" ] && ! gitl ls-files --error-unmatch -- "$a" >/dev/null 2>&1 && [ -z "${seen[$a]+x}" ]; then COLL+=("$a"); seen[$a]=1; fi
    done
    if { [ -e "$HERE/$p" ] || [ -L "$HERE/$p" ]; } && ! gitl ls-files --error-unmatch -- "$p" >/dev/null 2>&1 && [ -z "${seen[$p]+x}" ]; then COLL+=("$p"); seen[$p]=1; fi
  done
  return 0
}

# assinatura do estado que o plano viu: se mudar entre a confirmação e a gravação, aborta
upd_sig() {
  upd_find_collisions
  {
    gitr rev-parse HEAD; gitr rev-parse "$UP_REF^{commit}"
    gitr diff --binary --full-index HEAD; gitr diff --cached --binary --full-index
    gitr ls-files -u -z
    local p; for p in "${COLL[@]}" "${LINK_ANC[@]}"; do [ -n "$p" ] || continue; printf '%s\0' "$p"; stat -c '%F %s %Y' -- "$HERE/$p" 2>/dev/null || true; done
  } | sha256sum | cut -d' ' -f1
}

# mescla de teste numa cópia isolada (o repositório do usuário não é tocado). MERGE_OK=0 + MERGE_FILES se conflita.
upd_gid() { UPD_GID=(-c "user.name=$(git config user.name 2>/dev/null || echo Nori)" -c "user.email=$(git config user.email 2>/dev/null || echo nori@localhost)" -c commit.gpgsign=false -c core.hooksPath=/dev/null); }
upd_simulate_merge() {
  MERGE_OK=1; MERGE_FILES=()
  { [ "$AHEAD" -gt 0 ] && [ "$BEHIND" -gt 0 ]; } || return 0
  local d s; d="$(mktemp -d)" || return 1; CLEAN+=("$d"); s="$d/s"
  upd_gid
  git clone -q --local --no-checkout "$HERE" "$s" >/dev/null 2>&1 || { err "não consegui montar a cópia isolada para testar a mesclagem"; return 1; }
  git -C "$s" cat-file -e "$UP_SHA" 2>/dev/null || git -C "$s" fetch -q "$HERE" "+refs/remotes/origin/*:refs/remotes/origin/*" >/dev/null 2>&1 || true
  git -C "$s" checkout -q --detach "$HEAD_SHA" >/dev/null 2>&1 || { err "não consegui preparar a cópia isolada"; return 1; }
  if git -C "$s" "${UPD_GID[@]}" merge --no-edit -q "$UP_SHA" >/dev/null 2>&1; then
    MERGE_OK=1
  else
    MERGE_OK=0
    mapfile -d '' -t MERGE_FILES < <(git -C "$s" diff --name-only --diff-filter=U -z 2>/dev/null)
  fi
}

# preenche: UP_REF UP_SHA HEAD_SHA AHEAD BEHIND FETCH_OK INC_* LOC_* CONFLICTS LOCALMOD COLL LINK_ANC MERGE_OK NEED_BUILD NEW_MODULES NEW_COMPONENTS PLAN_SIG
upd_analyze() {
  UP_REF="origin/$(upd_branch)"; FETCH_OK=1
  upd_state_guard || return 1
  if [ "$DRY" = 1 ]; then
    FETCH_OK=0
    warn "--dry-run: não consulto o GitHub; uso a última versão já baixada ($UP_REF, dados em cache)"
  else
    say "Consultando o GitHub…"
    if ! gitr fetch --quiet origin 2>/dev/null; then
      FETCH_OK=0
      warn "não consegui consultar o GitHub (sem internet?). O plano usa a última versão JÁ BAIXADA (dados em cache) e pode estar desatualizado."
    fi
  fi
  gitr rev-parse --verify -q "$UP_REF^{commit}" >/dev/null || { err "não achei $UP_REF (o remoto 'origin' existe? git remote -v)"; return 1; }
  HEAD_SHA="$(gitr rev-parse HEAD)" || return 1
  UP_SHA="$(gitr rev-parse "$UP_REF^{commit}")" || return 1
  AHEAD="$(gitr rev-list --count "$UP_REF..HEAD")" || { err "o git não conseguiu comparar com $UP_REF"; return 1; }
  BEHIND="$(gitr rev-list --count "HEAD..$UP_REF")" || { err "o git não conseguiu comparar com $UP_REF"; return 1; }
  # o que a versão nova traz = mudanças desde o ponto em que a sua cópia se separou do GitHub (seus commits locais não contam como novidade)
  local base tmp i k
  base="$(gitr merge-base HEAD "$UP_REF")" || { err "a sua cópia e o GitHub não têm histórico em comum (git merge-base falhou): não dá para atualizar automaticamente"; return 1; }
  tmp="$(mktemp -d)" || return 1; CLEAN+=("$tmp")
  gitr diff --name-status -z -M "$base" "$UP_REF" > "$tmp/inc" || { err "o git não conseguiu listar o que a versão nova muda (git diff falhou); nada foi alterado"; return 1; }
  upd_parse_ns "$tmp/inc" INC || { err "a lista de arquivos devolvida pelo git está incompleta; nada foi alterado"; return 1; }
  gitr diff --name-status -z --no-renames HEAD > "$tmp/loc" || { err "o git não conseguiu listar as suas edições (git diff falhou); nada foi alterado"; return 1; }
  upd_parse_ns "$tmp/loc" LOC || { err "a lista das suas edições devolvida pelo git está incompleta; nada foi alterado"; return 1; }
  LOCALMOD=("${LOC_P[@]}")
  INC_TOUCH=(); INC_REN=(); NEED_BUILD=0
  for i in "${!INC_S[@]}"; do
    INC_TOUCH["${INC_P[$i]}"]="${INC_S[$i]}"
    if [ -n "${INC_O[$i]}" ]; then
      INC_TOUCH["${INC_O[$i]}"]="${INC_S[$i]}"
      [ "${INC_S[$i]}" = R ] && INC_REN["${INC_O[$i]}"]="${INC_P[$i]}"
    fi
  done
  CONFLICTS=()
  for k in "${LOCALMOD[@]}"; do [ -n "${INC_TOUCH[$k]+x}" ] && CONFLICTS+=("$k"); done
  for k in "${!INC_TOUCH[@]}"; do [[ "$k" =~ ^serp/(src/|templates/|Cargo\.|build\.rs) ]] && NEED_BUILD=1; done
  upd_find_collisions
  mapfile -t NEW_MODULES < <(comm -13 <(upd_modules_of WORK | sort) <(upd_modules_of "$UP_REF" | sort))
  mapfile -t NEW_COMPONENTS < <(comm -13 <(upd_components_of WORK | sort) <(upd_components_of "$UP_REF" | sort))
  upd_simulate_merge || return 1
  PLAN_SIG="$(upd_sig)"
}

upd_report() {
  step "Atualização do Nori"
  [ "$FETCH_OK" = 0 ] && [ "$DRY" = 0 ] && warn "referência em cache: a consulta ao GitHub falhou"
  say "  revisão atual:  ${B}$(gitr rev-parse --short HEAD)${Z}  $(gitr log -1 --format=%s HEAD | cut -c1-70)"
  say "  revisão alvo:   ${B}$(gitr rev-parse --short "$UP_REF")${Z}  $(gitr log -1 --format=%s "$UP_REF" | cut -c1-70)  (${UP_REF}$([ "$FETCH_OK" = 0 ] && printf ', em cache'))"
  say ""
  if [ "$BEHIND" -eq 0 ]; then
    ok "o código já está na versão mais recente"
  else
    say "$BEHIND commit(s) novo(s) no GitHub:"
    gitr log --format='  • %h %s' "HEAD..$UP_REF" | head -15
    [ "$BEHIND" -gt 15 ] && say "  … e mais $((BEHIND - 15))"
    say ""
    say "Arquivos que mudam (por área):"
    local i s f o lines=() area last="" disp
    for i in "${!INC_S[@]}"; do
      s="${INC_S[$i]}"; f="${INC_P[$i]}"; o="${INC_O[$i]}"; area="$(upd_area "$f")"
      case "$s" in
        A) disp="+ $(upd_disp "$f")  (novo)" ;;
        D) disp="- $(upd_disp "$f")  (removido)" ;;
        R) disp="~ $(upd_disp "$o") → $(upd_disp "$f")  (renomeado)" ;;
        C) disp="+ $(upd_disp "$f")  (cópia de $(upd_disp "$o"))" ;;
        *) disp="~ $(upd_disp "$f")" ;;
      esac
      lines+=("$area"$'\t'"$disp")
    done
    while IFS=$'\t' read -r area disp; do
      [ "$area" != "$last" ] && { say "  ${B}$area${Z}"; last="$area"; }
      say "    $disp"
    done < <(printf '%s\n' "${lines[@]}" | sort)
  fi
  if [ "${#NEW_MODULES[@]}" -gt 0 ] || [ "${#NEW_COMPONENTS[@]}" -gt 0 ]; then
    say ""
    say "${G}Novidades para instalar:${Z}"
    [ "${#NEW_MODULES[@]}" -gt 0 ] && say "  módulos:     ${NEW_MODULES[*]}"
    [ "${#NEW_COMPONENTS[@]}" -gt 0 ] && say "  componentes: ${NEW_COMPONENTS[*]}"
  fi
  if [ "$PEND_BUILD" = 1 ] || [ "${#PEND_MODS[@]}" -gt 0 ]; then
    say ""
    warn "há uma atualização anterior que NÃO terminou: retomando $([ "$PEND_BUILD" = 1 ] && printf 'a compilação do serp ')$([ "${#PEND_MODS[@]}" -gt 0 ] && printf 'e os módulos pendentes: %s' "${PEND_MODS[*]}")"
  fi
  say ""
  if [ "${#LOCALMOD[@]}" -eq 0 ]; then
    ok "você não editou nenhum arquivo do código: nada a preservar"
  else
    say "Suas edições no código (${#LOCALMOD[@]} arquivo(s)):"
    local k st
    for k in "${!LOCALMOD[@]}"; do
      f="${LOCALMOD[$k]}"; st="${LOC_S[$k]}"
      if [ -n "${INC_TOUCH[$f]+x}" ]; then
        if [ -n "${INC_REN[$f]+x}" ]; then
          say "  ${Y}!${Z} $(upd_disp "$f")   ← a versão nova TAMBÉM mexe neste arquivo (renomeia para $(upd_disp "${INC_REN[$f]}")): a sua versão vai para o backup"
        elif [ "${INC_TOUCH[$f]}" = D ]; then
          say "  ${Y}!${Z} $(upd_disp "$f")   ← a versão nova TAMBÉM mexe neste arquivo (remove): a sua versão vai para o backup"
        else
          say "  ${Y}!${Z} $(upd_disp "$f")   ← a versão nova TAMBÉM muda este arquivo (a sua versão vai para o backup; ele recebe a versão nova)"
        fi
      else
        say "  ${G}✔${Z} $(upd_disp "$f")   (fica como está$([ "$st" = D ] && printf ', apagado por você'))"
      fi
    done
  fi
  if [ "${#COLL[@]}" -gt 0 ]; then
    say ""
    say "Arquivos seus (não rastreados/ignorados) que a versão nova também cria — vão para o backup antes:"
    local c; for c in "${COLL[@]}"; do say "  ${Y}!${Z} $(upd_disp "$c")"; done
  fi
  if [ "${#LINK_ANC[@]}" -gt 0 ]; then
    say ""
    err "link(s) seu(s) no caminho de arquivos novos: $(upd_list "${LINK_ANC[@]}") — a atualização escreveria FORA do repositório e vai parar."
  fi
  if [ "$AHEAD" -gt 0 ]; then
    say ""
    if [ "$BEHIND" -eq 0 ]; then
      say "Você tem $AHEAD commit(s) seu(s) que não estão no GitHub (nada a mesclar agora)."
    elif [ "$MERGE_OK" = 1 ]; then
      warn "você tem $AHEAD commit(s) seu(s) fora do GitHub: serão mesclados à versão nova (simulação numa cópia isolada: compatível) e guardados numa branch de backup"
    else
      err "você tem $AHEAD commit(s) seu(s) e a mesclagem com a versão nova CONFLITA em: $(upd_list "${MERGE_FILES[@]}"). Atualizar agora PARA sem alterar nada."
    fi
  fi
  if [ "$BEHIND" -gt 0 ]; then
    say ""
    say "  backup (criado só ao atualizar):  ~/.config/bspwm-serp-backup-update-<data>-<sufixo>/   (modo 700; cópias conferidas + patches git)"
    if [ "$NEED_BUILD" = 1 ]; then say "  recompilação:  ${B}sim${Z} — o código do serp muda (cargo build --release --locked)"; else say "  recompilação:  não (o código do serp não muda)"; fi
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
# o que impede de atualizar (antes de escrever qualquer coisa)
upd_blockers() {
  local f
  if [ "${#LINK_ANC[@]}" -gt 0 ]; then
    err "os caminhos $(upd_list "${LINK_ANC[@]}") são links no seu clone: escrever os arquivos novos através deles sairia do repositório. Nada foi alterado."
    say "  Mova ou remova o link (ele não é do Nori) e rode a atualização de novo."
    return 1
  fi
  if [ "$MERGE_OK" = 0 ]; then
    err "seus commits CONFLITAM com a versão nova (arquivos: $(upd_list "${MERGE_FILES[@]}")). Nada foi alterado: HEAD, índice e arquivos continuam como estavam."
    say "  O que fazer (nenhum destes caminhos apaga o seu trabalho):"
    say "    1. mesclar à mão:     git -C $HERE merge $UP_REF   → resolva os conflitos, git add, git commit"
    say "    2. ou refazer os seus commits em cima da versão nova:   git -C $HERE rebase $UP_REF"
    say "    3. ou não atualizar por enquanto: o Nori continua funcionando na versão atual."
    say "  Depois rode  ./install.sh --update  de novo. Isto vale também com -y: a atualização nunca resolve conflito sozinha."
    return 1
  fi
  return 0
}

# a cópia no backup é idêntica ao original? (arquivo: bytes e modo; link: destino; pasta: conteúdo)
upd_same() {
  local a="$1" b="$2"
  if [ -L "$a" ] || [ -L "$b" ]; then [ -L "$a" ] && [ -L "$b" ] && [ "$(readlink "$a")" = "$(readlink "$b")" ]; return; fi
  if [ -d "$a" ]; then [ -d "$b" ] && diff -r --no-dereference -q "$a" "$b" >/dev/null 2>&1; return; fi
  cmp -s -- "$a" "$b" && [ "$(stat -c%a -- "$a")" = "$(stat -c%a -- "$b")" ]
}

# a atualização falhou depois do backup: devolve as suas edições a partir da cópia verificada
upd_undo() {
  local ub="$UPD_BACKUP" f p
  warn "a atualização falhou: devolvendo as suas edições a partir do backup verificado ($ub)"
  for f in "${CONFLICTS[@]}"; do
    if [ -e "$ub/arquivos/$f" ] || [ -L "$ub/arquivos/$f" ]; then
      upd_same "$HERE/$f" "$ub/arquivos/$f" || { rm -rf -- "${HERE:?}/$f"; mkdir -p "$(dirname "$HERE/$f")"; cp -pP -- "$ub/arquivos/$f" "$HERE/$f" || err "NÃO consegui devolver $f: a sua versão está em $ub/arquivos/$f"; }
    elif [ -f "$ub/removidos-por-voce.txt" ] && grep -qxF -- "$f" "$ub/removidos-por-voce.txt"; then rm -f -- "${HERE:?}/$f"; fi
  done
  [ -s "$ub/conflitos-no-indice.patch" ] && { gitr apply --cached "$ub/conflitos-no-indice.patch" >/dev/null 2>&1 || warn "não consegui refazer o que estava no índice; os patches estão em $ub"; }
  for p in "${COLL[@]}"; do
    if [ -e "$ub/nao-rastreados/$p" ] || [ -L "$ub/nao-rastreados/$p" ]; then
      [ -e "$HERE/$p" ] || [ -L "$HERE/$p" ] || { mkdir -p "$(dirname "$HERE/$p")"; cp -aP -- "$ub/nao-rastreados/$p" "$HERE/$p" || err "NÃO consegui devolver $p: a sua versão está em $ub/nao-rastreados/$p"; }
    fi
  done
  return 0
}

# cópias conferidas e patches verificados das suas edições (nada do repositório é alterado aqui)
upd_make_backup() { # pasta
  local ub="$1" f p
  mkdir -p "$ub/arquivos" "$ub/nao-rastreados" || return 1
  if ! gitr diff --binary --full-index --no-renames HEAD > "$ub/todas-as-minhas-mudancas.patch" || ! gitr diff --cached --binary --full-index --no-renames > "$ub/no-indice.patch"; then
    err "não consegui gerar os patches de recuperação; nada foi alterado"; return 1
  fi
  if [ -s "$ub/todas-as-minhas-mudancas.patch" ] && ! gitr apply --check --reverse "$ub/todas-as-minhas-mudancas.patch" >/dev/null 2>&1; then
    err "o patch de recuperação das suas edições não passou na conferência (ele não reproduz o que está no disco); nada foi alterado"; return 1
  fi
  if [ -s "$ub/no-indice.patch" ] && ! gitr apply --check --cached --reverse "$ub/no-indice.patch" >/dev/null 2>&1; then
    err "o patch do que está no índice não passou na conferência; nada foi alterado"; return 1
  fi
  if [ "${#CONFLICTS[@]}" -gt 0 ]; then
    if ! gitl diff --binary --full-index --no-renames HEAD -- "${CONFLICTS[@]}" > "$ub/conflitos.patch" || ! gitl diff --cached --binary --full-index --no-renames -- "${CONFLICTS[@]}" > "$ub/conflitos-no-indice.patch"; then
      err "não consegui gerar o patch dos arquivos em conflito; nada foi alterado"; return 1
    fi
    for f in "${CONFLICTS[@]}"; do
      if [ -e "$HERE/$f" ] || [ -L "$HERE/$f" ]; then
        mkdir -p "$ub/arquivos/$(dirname "$f")" && cp -pP -- "$HERE/$f" "$ub/arquivos/$f" && upd_same "$HERE/$f" "$ub/arquivos/$f" || { err "a cópia de segurança de $(upd_disp "$f") falhou ou não confere; nada foi alterado"; return 1; }
      else
        printf '%s\n' "$f" >> "$ub/removidos-por-voce.txt"
      fi
    done
  fi
  for p in "${COLL[@]}"; do
    mkdir -p "$ub/nao-rastreados/$(dirname "$p")" && cp -aP -- "$HERE/$p" "$ub/nao-rastreados/$p" && upd_same "$HERE/$p" "$ub/nao-rastreados/$p" || { err "a cópia de segurança de $(upd_disp "$p") falhou ou não confere; nada foi alterado"; return 1; }
  done
  return 0
}

upd_apply() {
  [ "$BEHIND" -gt 0 ] || { ok "nada a atualizar no código"; return 0; }
  local old="$HEAD_SHA" new f p ub i
  upd_blockers || return 1
  if [ "$DRY" = 1 ]; then
    say "${D}[dry-run]${Z} atualizaria $(gitr rev-parse --short "$old") → $(gitr rev-parse --short "$UP_SHA"); backup de ${#CONFLICTS[@]} arquivo(s) em conflito e ${#COLL[@]} colisão(ões); nada foi gravado"
    return 0
  fi
  # 1. o estado é o mesmo que o plano viu?
  if [ "$(upd_sig)" != "$PLAN_SIG" ]; then
    err "o repositório mudou depois do plano (commits, edições ou arquivos no caminho de novos). Nada foi alterado: rode  ./install.sh --update  de novo para ver o plano atual."
    return 1
  fi
  # 2. backup exclusivo e verificado ANTES de qualquer substituição (se falhar, nada foi alterado e a pasta parcial é apagada)
  ub="$(umask 077; mktemp -d "$HOME/.config/bspwm-serp-backup-update-$TS-XXXXXX")" || { err "não consegui criar a pasta de backup; nada foi alterado"; return 1; }
  chmod 700 "$ub" || { rm -rf -- "$ub"; return 1; }
  UPD_BACKUP="$ub"
  if ! upd_make_backup "$ub"; then rm -rf -- "$ub"; UPD_BACKUP=""; return 1; fi
  upd_write_readme "$ub" "$old" "(em andamento)"
  # 3. aplicar. As suas edições em arquivos que a versão nova também muda já estão no backup conferido.
  local tracked=() added=()
  for f in "${CONFLICTS[@]}"; do if gitr cat-file -e "HEAD:$f" 2>/dev/null; then tracked+=("$f"); else added+=("$f"); fi; done
  if [ "${#tracked[@]}" -gt 0 ]; then gitl checkout -q HEAD -- "${tracked[@]}" || { err "o git recusou preparar os arquivos em conflito (veja acima)"; upd_undo; return 1; }; fi
  if [ "${#added[@]}" -gt 0 ]; then gitl rm -q -f -- "${added[@]}" || { err "o git recusou remover do índice arquivos seus que a versão nova também cria"; upd_undo; return 1; }; fi
  for p in "${COLL[@]}"; do
    rm -rf -- "${HERE:?}/$p" || { err "não consegui liberar o caminho $(upd_disp "$p"); o seu arquivo está em $ub/nao-rastreados"; upd_undo; return 1; }
    warn "o arquivo $(upd_disp "$p") (seu, não rastreado ou ignorado) coincide com um novo: guardado no backup (cópia conferida)"
  done
  upd_gid
  if [ "$AHEAD" -gt 0 ]; then
    local br="nori-minhas-mudancas-${ub##*-}"
    gitr branch "$br" HEAD || { err "não consegui criar a branch de backup dos seus commits"; upd_undo; return 1; }
    gitr diff "$UP_REF...HEAD" > "$ub/meus-commits.patch" || true
    if gitr "${UPD_GID[@]}" merge --no-edit -q "$UP_SHA" >"$ub/merge.log" 2>&1; then
      ok "seus commits foram mesclados à versão nova (e guardados na branch $br)"
    else
      gitr merge --abort >/dev/null 2>&1 || true
      gitr branch -D "$br" >/dev/null 2>&1 || true
      sed 's/^/    /' "$ub/merge.log" | head -8
      err "a mesclagem falhou (a simulação não previu isto); o repositório voltou ao estado anterior"
      upd_undo; return 1
    fi
  else
    gitr "${UPD_GID[@]}" merge --ff-only -q "$UP_SHA" || { err "o git recusou a atualização (veja a mensagem acima); o repositório não foi alterado"; upd_undo; return 1; }
    new="$(gitr rev-parse HEAD)"
    [ "$new" = "$UP_SHA" ] || { err "o HEAD não ficou na versão esperada"; upd_undo; return 1; }
  fi
  new="$(gitr rev-parse HEAD)"
  # precisa recompilar? (qualquer mudança do código do serp entre a revisão antiga e a nova)
  NEED_BUILD=0
  if gitr diff --name-only -z "$old" "$new" | grep -qzE '^serp/(src/|templates/|Cargo\.|build\.rs)'; then NEED_BUILD=1; fi
  upd_write_readme "$ub" "$old" "$new"
  ok "código atualizado: $(gitr rev-parse --short "$old") → $(gitr rev-parse --short "$new")"
  if [ "${#CONFLICTS[@]}" -gt 0 ]; then
    say ""; warn "${#CONFLICTS[@]} arquivo(s) seu(s) receberam a versão nova; a sua versão e o diff estão em:"
    say "    $ub/arquivos/   e   $ub/conflitos.patch"
    say "  para trazer as suas mudanças de volta:  ${B}./install.sh --restore-changes${Z}"
  fi
  return 0
}

upd_write_readme() { # pasta antes depois
  cat > "$1/LEIA-ME.txt" <<EOF
Backup da atualização do Nori de $(date '+%F %T')   ($2 → $3)

arquivos/                        as SUAS versões dos arquivos que a atualização também mudou (cópias conferidas byte a byte)
nao-rastreados/                  arquivos seus (não rastreados/ignorados) que ocupavam o caminho de um arquivo novo
conflitos.patch                  as suas mudanças nesses arquivos, em formato git (git diff --binary --full-index)
conflitos-no-indice.patch        a parte dessas mudanças que estava no índice (staged)
todas-as-minhas-mudancas.patch   todas as suas edições de antes da atualização
no-indice.patch                  o que estava no índice (staged) antes da atualização
meus-commits.patch               (se você tinha commits seus) o que eles mudavam
removidos-por-voce.txt           arquivos que você tinha apagado e que a versão nova também mexe

Trazer as suas mudanças de volta em cima da versão nova (arquivo por arquivo; binário NÃO é mesclado: as duas versões ficam):
    ./install.sh --restore-changes            (usa o backup mais recente; só os arquivos em conflito)
    ./install.sh --restore-changes --all      (reaplica TODAS as suas edições)
    ./install.sh --restore-changes $1         (este backup)
Ver o que você mudou:   git -C $HERE diff
Voltar à versão de antes da atualização SEM perder edições:   git -C $HERE reset --keep $2
    (o git recusa se isso fosse sobrescrever uma edição sua; os seus commits ficam na branch nori-minhas-mudancas-* e no reflog)
EOF
}

# módulos novos: instala se o usuário quiser; os que falham ficam pendentes para a próxima execução
upd_new_modules() {
  local m rc=0 yy=() todo=()
  [ "$YES" = 1 ] && yy=(-y)
  if [ "${#NEW_MODULES[@]}" -gt 0 ]; then say ""; say "${G}Módulos novos nesta versão:${Z} ${NEW_MODULES[*]}"; fi
  for m in "${NEW_MODULES[@]}"; do
    if ask "Instalar o módulo '$m' agora?"; then todo+=("$m"); else say "  (depois: ./install.sh $m)"; fi
  done
  for m in "${PEND_MODS[@]}"; do todo+=("$m"); done
  for m in "${todo[@]}"; do
    if [ "$DRY" = 1 ]; then say "[dry-run] ./install.sh $m"; continue; fi
    upd_pending_add "module $m" || rc=1
    if bash "$HERE/install.sh" --no-build "${yy[@]}" "$m"; then
      upd_pending_del "module $m"
    else
      rc=1; err "o módulo '$m' falhou (veja acima). A pendência ficou registrada: rode  ./install.sh --update  (retoma) ou  ./install.sh $m"
    fi
  done
  return "$rc"
}

# depois do código novo no disco: compilação (se preciso), módulos e a mensagem final (só diz "Pronto" se tudo deu certo)
upd_post() {
  local fail=0
  if [ "$NEED_BUILD" = 1 ]; then upd_pending_add build || fail=1; fi
  upd_pending_load
  if [ "$PEND_BUILD" = 1 ]; then
    if [ "$BUILD" = 1 ]; then
      step "Recompilando (o código do serp mudou)"
      if do_build; then upd_pending_del build
      else
        fail=1
        err "o código novo já está no disco, mas a compilação falhou: o serp anterior continua em uso. Corrija o erro acima e rode  ./install.sh --update  (retoma daqui) ou  ./install.sh --reinstall."
      fi
    else
      warn "--no-build: lembre de recompilar (cd serp && cargo build --release --locked, ou ./install.sh --update sem --no-build). A pendência ficou registrada."
    fi
  else
    say "  (o código do serp não mudou: sem recompilar)"
  fi
  upd_new_modules || fail=1
  say ""
  if [ "$fail" = 0 ]; then
    say "Pronto. Para o desktop usar a versão nova: ${B}Super+Shift+R${Z} (ou ${B}serp apply${Z}); mudanças no bspwmrc valem no próximo login."
  else
    err "a atualização terminou com pendências (veja acima); nada do que foi feito se perdeu."
  fi
  return "$fail"
}

do_update() {
  upd_need_git || return 1
  upd_pending_load
  upd_analyze || return 1
  upd_report
  local resume=0
  { [ "$PEND_BUILD" = 1 ] || [ "${#PEND_MODS[@]}" -gt 0 ]; } && resume=1
  if [ "$BEHIND" -eq 0 ] && [ "${#NEW_MODULES[@]}" -eq 0 ] && [ "$resume" = 0 ]; then return 0; fi
  if [ "$BEHIND" -gt 0 ]; then
    upd_blockers || return 1
    if [ "$DRY" = 0 ]; then
      if [ "$FETCH_OK" = 0 ]; then
        if [ "$YES" = 1 ]; then
          err "a consulta ao GitHub falhou e o plano usa dados em cache: por segurança não atualizo sob -y. Rode  ./install.sh --plan  quando houver internet, ou rode sem -y para confirmar à mão. Nada foi alterado."
          return 1
        fi
        ask "A referência do GitHub pode estar desatualizada (sem consulta). Atualizar mesmo assim?" || { say "Nada foi alterado."; return 0; }
      fi
      ask "Atualizar agora?" || { say "Nada foi alterado."; return 0; }
    fi
    # só para os testes: simula uma mudança no repositório entre a confirmação e a gravação
    [ -z "${NORI_TEST_AFTER_CONFIRM:-}" ] || eval "$NORI_TEST_AFTER_CONFIRM"
    upd_apply || return 1
  fi
  if [ "$DRY" = 1 ]; then upd_new_modules; return 0; fi
  upd_post
}

# ── trazer as suas mudanças de volta ───────────────────────────────────────────
# Arquivo a arquivo. Texto: git apply --3way (conflito deixa marcas e entradas não mescladas). Binário: nunca mescla; se o atual já é o
# que o patch espera, aplica; senão as duas versões ficam (a sua continua no backup) e a operação NÃO conta como concluída.
do_restore_changes() {
  upd_need_git || return 1
  local dir="${RESTORE_DIR:-$(upd_last_backup)}" patch
  [ -n "$dir" ] && [ -d "$dir" ] || { err "não encontrei nenhum backup de atualização (~/.config/bspwm-serp-backup-update-*)"; return 1; }
  if [ "${RESTORE_ALL:-0}" = 1 ]; then patch="$dir/todas-as-minhas-mudancas.patch"; else patch="$dir/conflitos.patch"; fi
  [ -s "$patch" ] || { warn "não há $(basename "$patch") (ou está vazio) em $dir: nada para trazer de volta"; return 0; }
  step "Trazendo suas mudanças de volta  ($(basename "$dir"))"
  local tmp; tmp="$(mktemp -d)" || return 1; CLEAN+=("$tmp")
  # lista de arquivos do patch (numstat -z); patches antigos sem índice completo não passam no numstat: lê os cabeçalhos
  local paths=() bins=() rec a d rest p legacy=0
  if gitr apply --numstat -z "$patch" > "$tmp/ns" 2>"$tmp/nserr"; then
    while IFS= read -r -d '' rec; do
      a="${rec%%$'\t'*}"; rest="${rec#*$'\t'}"; d="${rest%%$'\t'*}"; p="${rest#*$'\t'}"
      if [ -z "$p" ]; then IFS= read -r -d '' p || break; IFS= read -r -d '' p || break; fi   # renomeação: antigo e novo; vale o novo
      paths+=("$p"); if [ "$a" = "-" ]; then bins+=(1); else bins+=(0); fi
    done < "$tmp/ns"
  else
    legacy=1
    warn "este backup é de uma versão anterior (patch sem índice completo): binários não podem ser restaurados pelo patch"
    while IFS= read -r p; do
      paths+=("$p")
      if awk -v f="$p" '$0 ~ "^diff --git a/"f" b/" {on=1; next} /^diff --git/ {on=0} on && /^Binary files/ {found=1} END {exit !found}' "$patch"; then bins+=(1); else bins+=(0); fi
    done < <(sed -n 's#^diff --git a/\(.*\) b/.*#\1#p' "$patch")
  fi
  if [ "${#paths[@]}" -eq 0 ]; then ok "o patch não contém mudanças: nada para trazer de volta"; return 0; fi
  say "Mudanças que serão reaplicadas:"; for p in "${paths[@]}"; do say "  $(upd_disp "$p")"; done
  ask "Reaplicar em cima da versão atual?" || { say "Nada foi alterado."; return 0; }
  if [ "$DRY" = 1 ]; then say "[dry-run] git apply (arquivo a arquivo) de $patch"; return 0; fi
  local i okn=0 skip=0; local -a conflicted=() failed=() kept=()
  for i in "${!paths[@]}"; do
    p="${paths[$i]}"
    local inc=(--include="$p")
    case "$p" in *[\*\?\[\\]*) err "o caminho $(upd_disp "$p") tem caracteres de curinga: restaure este arquivo à mão com  git apply --3way $patch"; failed+=("$p"); continue ;; esac
    if gitl apply --check --reverse "${inc[@]}" "$patch" >/dev/null 2>&1; then say "  já está: $(upd_disp "$p")"; skip=$((skip + 1)); continue; fi
    if [ "${bins[$i]}" = 1 ]; then
      if [ "$legacy" = 0 ] && gitl apply --binary "${inc[@]}" "$patch" >/dev/null 2>"$tmp/err"; then ok "binário restaurado: $(upd_disp "$p")"; okn=$((okn + 1))
      else
        kept+=("$p")
        if [ "$legacy" = 1 ]; then warn "binário $(upd_disp "$p"): o patch antigo não tem os dados; o arquivo atual foi mantido"; else warn "binário $(upd_disp "$p"): foi mudado também na versão nova e binários não se mesclam; o arquivo atual foi mantido"; fi
        if [ -e "$dir/arquivos/$p" ]; then say "      a SUA versão continua em: $dir/arquivos/$p"; else say "      (sem cópia em $dir/arquivos; o patch é $patch)"; fi
      fi
      continue
    fi
    if gitl apply --3way "${inc[@]}" "$patch" >/dev/null 2>"$tmp/err"; then okn=$((okn + 1)); say "  restaurado: $(upd_disp "$p")"
    elif [ -n "$(gitl ls-files -u -- "$p")" ]; then conflicted+=("$p"); warn "conflito de verdade em $(upd_disp "$p"): o git deixou marcas  <<<<<<<  =======  >>>>>>>  no arquivo"
    else failed+=("$p"); warn "não consegui aplicar $(upd_disp "$p"): $(head -2 "$tmp/err" | tr '\n' ' ')"; fi
  done
  say ""
  gitr status --short | sed 's/^/  /' | head -20
  if [ "${#conflicted[@]}" -eq 0 ] && [ "${#failed[@]}" -eq 0 ] && [ "${#kept[@]}" -eq 0 ]; then
    ok "mudanças reaplicadas sem conflito ($okn restaurado(s), $skip já estava(m) no lugar)"
    say "Veja o resultado: ${B}git -C $HERE diff${Z}"
    return 0
  fi
  err "a restauração NÃO foi concluída: ${#conflicted[@]} conflito(s), ${#kept[@]} binário(s) mantido(s) como estão, ${#failed[@]} falha(s); $okn restaurado(s)."
  [ "${#conflicted[@]}" -gt 0 ] && say "  Resolva as marcas em: $(upd_list "${conflicted[@]}") e rode  git -C $HERE add <arquivo>"
  say "  O backup continua intacto em $dir"
  return 1
}

# patch das suas mudanças, para enviar ao projeto (pull request / e-mail)
do_make_patch() {
  upd_need_git || return 1
  mapfile -d '' -t mods < <(gitr diff --name-only -z HEAD)
  local out="${PATCH_OUT:-$PWD/nori-minhas-mudancas-$TS.patch}"
  if [ "${#mods[@]}" -eq 0 ] && [ "$(gitr rev-list --count "origin/$(upd_branch)..HEAD" 2>/dev/null || echo 0)" = 0 ]; then
    warn "você não mudou nenhum arquivo do código: não há o que enviar"; return 0
  fi
  if [ "$DRY" = 1 ]; then say "[dry-run] geraria $out"; return 0; fi
  gitr diff --binary --full-index "origin/$(upd_branch)" -- > "$out" || { err "o git não conseguiu gerar o patch"; return 1; }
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
