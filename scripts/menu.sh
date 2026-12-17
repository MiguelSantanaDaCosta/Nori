#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# Copyright (c) 2026 Nori contributors
# Interface de texto do instalador (sem dependências: só bash). Carregada pelo install.sh (não é executada direto).
# Teclas: ↑ ↓ (ou j k) movem · Enter escolhe · Espaço marca/desmarca · 1-9 salta · q/Esc volta.
# NORI_MENU_FORCE=1 aceita entrada que não é terminal (testes); NORI_MENU_NOPAUSE=1 não espera Enter depois de cada ação;
# NORI_MENU_DRYRUN=1 só mostra o comando de cada ação em vez de executá-la.
# shellcheck disable=SC2154  # B, Z, G, Y, D, HERE… vêm do install.sh

MENU_RESULT=-1
MENU_SEL=()

menu_key() {
  local k r
  IFS= read -rsn1 k || { echo quit; return; }
  if [ "$k" = $'\e' ]; then
    read -rsn2 -t 0.05 r || true
    case "$r" in '[A') echo up ;; '[B') echo down ;; *) echo esc ;; esac
    return
  fi
  case "$k" in
    '') echo enter ;;
    ' ') echo space ;;
    k|K) echo up ;;
    j|J) echo down ;;
    q|Q) echo esc ;;
    [1-9]) echo "n$k" ;;
    *) echo other ;;
  esac
}

menu_clear() { printf '\e[2J\e[H'; }

# menu_select "título" "subtítulo" item1 item2 …   → MENU_RESULT = índice (0-based) ou -1 (voltar)
menu_select() {
  local title="$1" sub="$2"; shift 2
  local items=("$@") cur=0 n=$# key i
  while true; do
    menu_clear
    printf '%s%s%s\n' "$B" "$title" "$Z"
    [ -n "$sub" ] && printf '%s%s%s\n' "$D" "$sub" "$Z"
    printf '\n'
    for ((i = 0; i < n; i++)); do
      if [ "$i" -eq "$cur" ]; then printf ' %s▶ %d  %s%s\n' "$G" "$((i + 1))" "${items[$i]}" "$Z"; else printf '   %d  %s\n' "$((i + 1))" "${items[$i]}"; fi
    done
    printf '\n%s↑↓ move · Enter escolhe · 1-9 salta · q volta%s\n' "$D" "$Z"
    key="$(menu_key)"
    case "$key" in
      up) cur=$(((cur + n - 1) % n)) ;;
      down) cur=$(((cur + 1) % n)) ;;
      enter) MENU_RESULT=$cur; return 0 ;;
      n[1-9]) i=${key#n}; [ "$i" -le "$n" ] && { MENU_RESULT=$((i - 1)); return 0; } ;;
      esc|quit) MENU_RESULT=-1; return 0 ;;
    esac
  done
}

# menu_multi "título" "subtítulo" "rótulo|1" "rótulo|0" …   (1 = vem marcado)   → MENU_SEL[i]=0/1 ; retorno 1 se cancelou
menu_multi() {
  local title="$1" sub="$2"; shift 2
  local items=() i n=$# cur=0 key
  MENU_SEL=()
  for i in "$@"; do items+=("${i%|*}"); MENU_SEL+=("${i##*|}"); done
  while true; do
    menu_clear
    printf '%s%s%s\n' "$B" "$title" "$Z"
    [ -n "$sub" ] && printf '%s%s%s\n' "$D" "$sub" "$Z"
    printf '\n'
    for ((i = 0; i < n; i++)); do
      local box="[ ]"; [ "${MENU_SEL[$i]}" = 1 ] && box="[${G}x${Z}]"
      if [ "$i" -eq "$cur" ]; then printf ' %s▶%s %s %s\n' "$G" "$Z" "$box" "${items[$i]}"; else printf '   %s %s\n' "$box" "${items[$i]}"; fi
    done
    printf '\n%s↑↓ move · Espaço marca · Enter confirma · q cancela%s\n' "$D" "$Z"
    key="$(menu_key)"
    case "$key" in
      up) cur=$(((cur + n - 1) % n)) ;;
      down) cur=$(((cur + 1) % n)) ;;
      space) if [ "${MENU_SEL[$cur]}" = 1 ]; then MENU_SEL[cur]=0; else MENU_SEL[cur]=1; fi ;;
      enter) return 0 ;;
      esc|quit) return 1 ;;
    esac
  done
}

menu_pause() {
  [ -n "${NORI_MENU_NOPAUSE:-}" ] && return 0
  printf '\n%sEnter para voltar ao menu…%s' "$D" "$Z"
  IFS= read -rs _ || true
}

# uma ação que falhou: diz QUAL e com que código, sem derrubar o menu (o código vem do processo filho)
MENU_LAST_RC=0
menu_fail() { # código args…
  printf '\n%s✘ a ação falhou (código %s): ./install.sh %s%s\n' "$R" "$1" "${*:2}" "$Z"
  printf '%s  Leia a mensagem acima: nada foi dado como concluído. O menu continua; tente de novo ou escolha outra ação.%s\n' "$D" "$Z"
}
# roda o instalador sem limpar a tela, devolve sempre 0 (o código fica em MENU_LAST_RC) e mostra a falha, se houver
menu_exec() {
  local rc=0
  bash "$HERE/install.sh" "$@" || rc=$?
  MENU_LAST_RC=$rc
  if [ "$rc" -ne 0 ]; then menu_fail "$rc" "$@"; fi
  return 0
}
# roda o próprio instalador com argumentos (subprocesso: cada ação é um comando que você também pode digitar)
menu_run() {
  menu_clear
  printf '%s$ ./install.sh %s%s\n\n' "$D" "$*" "$Z"
  # NORI_MENU_DRYRUN=1 (testes): só mostra o comando que o menu montou, não executa
  if [ -n "${NORI_MENU_DRYRUN:-}" ]; then printf '[menu-dryrun] ./install.sh %s\n' "$*"; return 0; fi
  menu_exec "$@"
  menu_pause
}

menu_confirm() { # "pergunta" → 0 se sim
  menu_select "$1" "" "Sim" "Não, voltar"
  [ "$MENU_RESULT" = 0 ]
}

# ── telas ──────────────────────────────────────────────────────────────────────
menu_install() {
  menu_multi "Instalar" "Espaço marca o que você quer. Tudo é reversível (backup antes de substituir; ./install.sh --uninstall)." \
    "Baixar e instalar as dependências do sistema (pacman/apt/dnf)|1" \
    "Compilar o serp (Rust) e gerar as configs|1" \
    "bspwm — liga ~/.config/bspwm ao Nori (backup do seu atual)|1" \
    "terminals — tema no kitty e no ghostty|0" \
    "gtk — tema nos apps GTK|0" \
    "fastfetch — configuração e logo da Nori|0" \
    "tmux — tema e sessão por terminal (1 linha no fim do seu tmux.conf)|0" || return 0
  local args=() mods=()
  [ "${MENU_SEL[0]}" = 1 ] && args+=(--deps)
  [ "${MENU_SEL[1]}" = 1 ] || args+=(--no-build)
  [ "${MENU_SEL[2]}" = 1 ] && mods+=(bspwm)
  [ "${MENU_SEL[3]}" = 1 ] && mods+=(terminals)
  [ "${MENU_SEL[4]}" = 1 ] && mods+=(gtk)
  [ "${MENU_SEL[5]}" = 1 ] && mods+=(fastfetch)
  [ "${MENU_SEL[6]}" = 1 ] && mods+=(tmux)
  if [ "${#mods[@]}" -eq 0 ]; then
    [ "${MENU_SEL[0]}" = 1 ] || return 0           # nada marcado
    menu_run -y --deps --check; return 0            # só as dependências
  fi
  menu_run -y "${args[@]}" "${mods[@]}"
}

menu_update() {
  menu_clear
  printf '%sVerificando a versão nova…%s\n\n' "$B" "$Z"
  menu_exec --plan
  printf '\n'
  if [ "$MENU_LAST_RC" -ne 0 ]; then menu_pause; return 0; fi   # sem plano confiável não há o que oferecer
  menu_select "Atualizar" "O relatório acima mostra o que muda e o que é seu. Nada foi alterado ainda." \
    "Atualizar agora (preserva as suas edições; backup + diff do que for sobrescrito)" \
    "Ver o diff do que vem do GitHub (como git diff)" \
    "Ver as minhas edições no código (git diff)" \
    "Trazer de volta minhas mudanças do último backup" \
    "Voltar"
  case "$MENU_RESULT" in
    0) menu_run --update ;;
    1) menu_exec --show-incoming-diff; menu_pause ;;
    2) menu_exec --diff; menu_pause ;;
    3) menu_run --restore-changes ;;
  esac
}

menu_reinstall() {
  menu_select "Reinstalar" "Refaz os links e as configs geradas. Suas configurações (settings.toml) e hooks não são apagados." \
    "Rápido: refazer links e regenerar configs (sem recompilar)" \
    "Completo: recompilar o serp e refazer tudo" \
    "Do zero: dependências + recompilar + todos os módulos" \
    "Voltar"
  case "$MENU_RESULT" in
    0) menu_run -y --no-build bspwm ;;
    1) menu_run -y bspwm ;;
    2) menu_confirm "Instalar dependências e todos os módulos?" && menu_run -y --deps bspwm terminals gtk fastfetch tmux ;;
  esac
}

menu_deps() {
  menu_select "Dependências" "" \
    "Conferir o que está instalado e o que falta" \
    "Instalar TUDO o que falta (pede senha de administrador quando precisar)" \
    "Escolher um componente (barra, áudio, tmux…)" \
    "Voltar"
  case "$MENU_RESULT" in
    0) menu_run --check ;;
    1) menu_run -y --deps --check ;;
    2)
      local comps=() names=()
      mapfile -t names < <(awk '/^COMPONENTS=\(/,/^\)/' "$HERE/install.sh" | grep -oE '^  "[a-z]+' | tr -d ' "')
      menu_select "Componente" "Instala só as dependências dele" "${names[@]}" "Voltar"
      [ "$MENU_RESULT" -ge 0 ] && [ "$MENU_RESULT" -lt "${#names[@]}" ] && { comps=("${names[$MENU_RESULT]}"); menu_run -y --deps --component "${comps[0]}"; }
      ;;
  esac
}

menu_mine() {
  menu_select "Minhas mudanças no código" "O que você editou nos arquivos do Nori (arquivos pessoais como settings.toml não contam)." \
    "Ver o diff das minhas edições (como git diff)" \
    "Gerar um .patch das minhas mudanças (para enviar ao projeto)" \
    "Trazer de volta as mudanças do último backup de atualização" \
    "Trazer de volta TODAS as minhas edições do último backup" \
    "Voltar"
  case "$MENU_RESULT" in
    0) menu_exec --diff; menu_pause ;;
    1) menu_run --make-patch ;;
    2) menu_run --restore-changes ;;
    3) menu_run --restore-changes --all ;;
  esac
}

menu_main() {
  if [ ! -t 0 ] && [ -z "${NORI_MENU_FORCE:-}" ]; then
    err "o menu precisa de um terminal interativo (use as opções: ./install.sh --help)"; return 1
  fi
  while true; do
    menu_select "Nori — instalador" "$(printf 'versão %s · %s' "$(git -C "$HERE" rev-parse --short HEAD 2>/dev/null || echo '?')" "$HERE")" \
      "Instalar (escolher módulos e dependências)" \
      "Atualizar (preserva as suas edições)" \
      "Reinstalar" \
      "Dependências (conferir / instalar tudo)" \
      "Verificar a instalação" \
      "Minhas mudanças no código (diff, patch, restaurar)" \
      "Remover" \
      "Como colaborar" \
      "Sair"
    case "$MENU_RESULT" in
      0) menu_install ;;
      1) menu_update ;;
      2) menu_reinstall ;;
      3) menu_deps ;;
      4) menu_run --check
         if [ -x "$HERE/bin/serp" ]; then
           local drc=0; "$HERE/bin/serp" doctor || drc=$?
           [ "$drc" -eq 0 ] || printf '\n%s! serp doctor encontrou problemas (código %s): leia a lista acima.%s\n' "$Y" "$drc" "$Z"
           menu_pause
         fi ;;
      5) menu_mine ;;
      6) menu_confirm "Remover os links e linhas que o Nori instalou? Suas configs e backups ficam. Pacotes do sistema, Rust e eww/matugen compilados NÃO são desfeitos." && menu_run --uninstall ;;
      7) menu_clear; menu_exec --contribute; menu_pause ;;
      8|-1) menu_clear; return 0 ;;
    esac
  done
}
