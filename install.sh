#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# Copyright (c) 2026 Nori contributors
# Nori — instalador.
#
#   ./install.sh [opções] [módulos]          (sem módulos = bspwm)
#
# Módulos:
#   bspwm      compila o serp, gera as configs e liga ~/.config/bspwm a este repositório (backup do anterior)
#   tmux       acrescenta UMA linha no fim do seu tmux.conf (backup; `nori tmux restore` desfaz)
#   terminals  inclui o tema gerado no kitty e no ghostty (backup antes)
#   gtk        liga gtk-3.0/gtk.css e gtk-4.0/gtk.css ao tema gerado (backup antes)
#   fastfetch  usa a configuração do Nori no fastfetch (logo e cores do tema; backup antes). `nori fetch` é a versão que gira
#
# Opções:
#   --deps       instala as dependências: Arch (pacman + AUR via yay/paru), Debian/Ubuntu (apt) e Fedora (dnf);
#                o que não existe nos repositórios (eww, matugen) é compilado com cargo, e o Rust ≥ 1.90 vem do rustup se faltar
#   --check      só confere o que está instalado e o que falta (não altera nada)
#   --dry-run    mostra o que seria feito, sem fazer
#   --no-build   não compila (usa o bin/serp que já existe)
#   --uninstall  desfaz só o que este instalador criou (links, linhas); suas configs e os backups ficam
#   --menu       interface de texto (é o padrão quando você roda ./install.sh sem argumentos num terminal)
#   --update     atualiza pelo GitHub SEM perder as suas edições: mostra o que muda, instala só módulos novos e, se precisar
#                sobrescrever um arquivo seu, guarda a sua versão + um diff (como git) em ~/.config/bspwm-serp-backup-update-*
#   --plan       só mostra o que a atualização faria (consulta o GitHub; não altera nada)
#   --reinstall  refaz links e configs dos módulos já instalados (com --no-build não recompila)
#   --restore-changes [--all] [PASTA]   traz as suas mudanças de volta em cima da versão nova (git apply --3way)
#   --diff       mostra as suas edições no código (como git diff)    --show-incoming-diff   o que o GitHub traz
#   --make-patch gera um .patch com as suas mudanças para enviar ao projeto     --contribute   como colaborar
#   --components        lista os componentes (cada parte do Nori) e o que cada um precisa, com o estado de cada dependência
#   --component NOME    restringe --check/--deps a UM componente (repita para vários): instala só o que ele precisa
#   -y, --yes    não pergunta nada
#   -h, --help   esta ajuda
#
# Componentes (--component):  nucleo barra bloqueio launcher central audio rede energia notificacoes capturas wallpaper noturno fetch
#
# Tudo é chamado por caminho absoluto pelo bspwmrc, então nada aqui mexe nas configs de outro WM (Hyprland, i3…).
# shellcheck disable=SC2088,SC1090,SC2034  # (SC2034: ALL_MODULES/RESTORE_* são lidas pelos scripts carregados)  # "~" aparece só em mensagens; os `source` são de caminhos dinâmicos
set -euo pipefail

HERE="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
NORI="$HOME/.config/bspwm-serp"          # a raiz que o serp procura por padrão (SERP_DIR muda isso)
TS="$(date +%Y%m%d-%H%M%S)"
DRY=0 YES=0 DEPS=0 CHECK=0 BUILD=1 UNINSTALL=0 LIST=0
MODULES=()
# todos os módulos que este instalador sabe instalar (o --update compara esta lista com a da versão nova para achar os novos)
ALL_MODULES=(bspwm terminals tmux gtk fastfetch)
ACTION=""


if [ -t 1 ]; then B=$'\e[1m' G=$'\e[32m' Y=$'\e[33m' R=$'\e[31m' D=$'\e[2m' Z=$'\e[0m'; else B='' G='' Y='' R='' D='' Z=''; fi
say()  { printf '%s\n' "$*"; }
ok()   { printf '%s✔%s %s\n' "$G" "$Z" "$*"; }
warn() { printf '%s!%s %s\n' "$Y" "$Z" "$*"; }
err()  { printf '%s✘%s %s\n' "$R" "$Z" "$*" >&2; }
step() { printf '\n%s%s%s\n' "$B" "$*" "$Z"; }
# executa (ou só mostra, no --dry-run)
run()  { if [ "$DRY" = 1 ]; then printf '%s[dry-run]%s %s\n' "$D" "$Z" "$*"; else "$@"; fi; }
ask()  { [ "$YES" = 1 ] && return 0; read -r -p "$1 [s/N] " a; [[ "$a" =~ ^[sSyY] ]]; }

usage() { sed -n '2,36p' "$0" | sed 's/^# \{0,1\}//'; }

# ───────────────────────── distribuição ─────────────────────────
# FAMILY = arch | debian | fedora | unknown  (lê o /etc/os-release; NORI_OS_RELEASE aponta outro arquivo, para testes)
detect_family() {
  local f="${NORI_OS_RELEASE:-/etc/os-release}" id="" like=""
  if [ -r "$f" ]; then id="$(. "$f"; echo "${ID:-}")"; like="$(. "$f"; echo "${ID_LIKE:-}")"; fi
  case " $id $like " in
    *" arch "*|*" manjaro "*|*" endeavouros "*|*" cachyos "*) FAMILY=arch ;;
    *" debian "*|*" ubuntu "*|*" linuxmint "*|*" pop "*|*" raspbian "*|*" kali "*) FAMILY=debian ;;
    *" fedora "*|*" rhel "*|*" centos "*|*" rocky "*|*" almalinux "*|*" nobara "*) FAMILY=fedora ;;
    *) FAMILY=unknown ;;
  esac
  DISTRO_NAME="${id:-?}"
}



have() { command -v "$1" >/dev/null 2>&1; }

# ───────────────────────── dependências ─────────────────────────
# comando|obrigatório|pacote no Arch|no Debian/Ubuntu|no Fedora     ("-" = não há nos repositórios: o instalador compila)
DEPS_TABLE=(
  "bspwm|1|bspwm|bspwm|bspwm"
  "sxhkd|1|sxhkd|sxhkd|sxhkd"
  "picom|1|picom|picom|picom"
  "eww|1|eww|-|-"
  "rofi|1|rofi|rofi|rofi"
  "dunst|1|dunst|dunst|dunst"
  "feh|1|feh|feh|feh"
  "xrandr|1|xorg-xrandr|x11-xserver-utils|xrandr"
  "xprop|1|xorg-xprop|x11-utils|xprop"
  "xset|1|xorg-xset|x11-xserver-utils|xset"
  "setxkbmap|1|xorg-setxkbmap|x11-xkb-utils|setxkbmap"
  "xclip|1|xclip|xclip|xclip"
  "xdotool|1|xdotool|xdotool|xdotool"
  "jq|1|jq|jq|jq"
  "magick|1|imagemagick|imagemagick|ImageMagick"
  "ffmpeg|1|ffmpeg|ffmpeg|ffmpeg-free"
  "notify-send|1|libnotify|libnotify-bin|libnotify"
  "xss-lock|1|xss-lock|xss-lock|xss-lock"
  "i3lock|1|i3lock-color|i3lock|i3lock"
  "matugen|0|matugen|-|-"
  "redshift|0|redshift|redshift|redshift"
  "maim|0|maim|maim|maim"
  "satty|0|satty|-|-"
  "zbarimg|0|zbar|zbar-tools|zbar"
  "playerctl|0|playerctl|playerctl|playerctl"
  "wpctl|0|wireplumber|wireplumber|wireplumber"
  "pactl|0|libpulse|pulseaudio-utils|pulseaudio-utils"
  "pw-cli|0|pipewire|pipewire-bin|pipewire-utils"
  "pw-dump|0|pipewire|pipewire-bin|pipewire-utils"
  "pw-cat|0|pipewire|pipewire-bin|pipewire-utils"
  "nmcli|0|networkmanager|network-manager|NetworkManager"
  "bluetoothctl|0|bluez-utils|bluez|bluez"
  "powerprofilesctl|0|power-profiles-daemon|power-profiles-daemon|power-profiles-daemon"
  "dunstctl|0|dunst|dunst|dunst"
  "fd|0|fd|fd-find|fd-find"
  "tesseract|0|tesseract|tesseract-ocr|tesseract"
  "fastfetch|0|fastfetch|fastfetch|fastfetch"
  "brightnessctl|0|brightnessctl|brightnessctl|brightnessctl"
  "qalc|0|libqalculate|qalc|libqalculate"
  "mpv|0|mpv|mpv|mpv"
  "tmux|0|tmux|tmux|tmux"
  "xwinwrap|0|xwinwrap|-|-"
  "gpu-screen-recorder|0|gpu-screen-recorder|-|-"
)
# bibliotecas e ferramentas para COMPILAR o serp (e o eww), por distribuição
LIBS_arch=(rust chafa cairo pango libxkbcommon pam fontconfig base-devel python python-gobject ttf-jetbrains-mono-nerd ttf-nerd-fonts-symbols-mono)
LIBS_debian=(build-essential pkg-config libcairo2-dev libpango1.0-dev libxkbcommon-dev libpam0g-dev libfontconfig-dev libchafa-dev python3 python3-gi python3-gi-cairo gir1.2-gtk-3.0 fonts-jetbrains-mono curl xz-utils git)
LIBS_fedora=(gcc pkgconf-pkg-config chafa-devel cairo-devel pango-devel libxkbcommon-devel pam-devel fontconfig-devel python3 python3-gobject python3-cairo gtk3 jetbrains-mono-fonts curl xz git)
# extras só para compilar o eww (GTK3)
EWW_LIBS_debian=(libgtk-3-dev libgdk-pixbuf-2.0-dev libglib2.0-dev)
EWW_LIBS_fedora=(gtk3-devel gdk-pixbuf2-devel glib2-devel)
# nome|descrição|comandos que ele usa (da DEPS_TABLE)
COMPONENTS=(
  "nucleo|serp, bspwm, sxhkd, picom, rofi, dunst e wallpaper (o mínimo para o Nori funcionar)|bspwm sxhkd picom rofi dunst feh xrandr xprop xset setxkbmap xclip xdotool jq magick ffmpeg notify-send matugen"
  "barra|barra de ilhas (eww)|eww jq"
  "bloqueio|tela de bloqueio (Nori) e i3lock de reserva|xss-lock i3lock"
  "launcher|launcher e modos extras (janelas, SSH, emoji, arquivos, web, calculadora)|rofi fd qalc xdotool"
  "central|central de controle (Super+C)|nmcli bluetoothctl brightnessctl powerprofilesctl playerctl wpctl pactl dunstctl"
  "audio|módulo de áudio, painel de mídia e equalizador de 10 bandas|wpctl pactl pw-cli pw-dump pw-cat playerctl"
  "rede|seletores de Wi-Fi e Bluetooth|nmcli bluetoothctl"
  "tmux|tema do tmux, uma sessão por terminal e visão geral (Super+Alt+Tab)|tmux xdotool"
  "energia|menu de energia, perfis de desempenho|powerprofilesctl"
  "notificacoes|notificações com a Nori|dunst dunstctl notify-send"
  "capturas|capturas de tela, gravação, QR e OCR|maim satty zbarimg ffmpeg gpu-screen-recorder tesseract"
  "wallpaper|wallpapers, vídeo animado e cores do tema|feh matugen mpv xwinwrap ffmpeg"
  "noturno|modo noturno (luz azul)|redshift"
  "fetch|nori fetch e fastfetch|fastfetch"
)
ONLY=()              # comandos do(s) componente(s) escolhido(s) com --component (vazio = tudo)
ONLY_NAMES=()
MIN_RUST="1.90"      # edição 2024; 1.90 é o que as dependências (quantette, ordered-float) exigem (rust-version no Cargo.toml)
MIN_CHAFA="1.8"      # ratatui-image (prévias da TUI) liga a libchafa por pkg-config
EWW_TAG="v0.5.0"     # a versão para a qual a barra foi escrita

pkg_of() {           # pkg_of "<linha da tabela>"  → pacote da família atual (ou "-")
  local c r a d f; IFS='|' read -r c r a d f <<<"$1"
  case "$FAMILY" in arch) echo "$a" ;; debian) echo "$d" ;; fedora) echo "$f" ;; *) echo "-" ;; esac
}
# NORI_FORCE_MISSING="eww matugen" finge que esses comandos não existem (para testar as mensagens)
cmd_ok() {
  case " ${NORI_FORCE_MISSING:-} " in *" $1 "*) return 1 ;; esac
  case "$1" in
    magick) have magick || have convert ;;
    fd)     have fd || have fdfind ;;      # no Debian/Ubuntu o binário se chama fdfind
    *)      have "$1" ;;
  esac
}
# o comando está no(s) componente(s) escolhido(s)? (sem --component, tudo vale)
in_scope() { [ "${#ONLY[@]}" -eq 0 ] && return 0; local c; for c in "${ONLY[@]}"; do [ "$c" = "$1" ] && return 0; done; return 1; }
# lista de comandos de um componente
component_cmds() { local e n d c; for e in "${COMPONENTS[@]}"; do IFS='|' read -r n d c <<<"$e"; [ "$n" = "$1" ] && { echo "$c"; return 0; }; done; return 1; }

list_components() {
  step "Componentes do Nori  ($DISTRO_NAME → $FAMILY)"
  local e n d c cmd miss
  for e in "${COMPONENTS[@]}"; do
    IFS='|' read -r n d c <<<"$e"; miss=()
    for cmd in $c; do cmd_ok "$cmd" || miss+=("$cmd"); done
    if [ "${#miss[@]}" -eq 0 ]; then printf '  %s✔%s %-13s %s\n' "$G" "$Z" "$n" "$d"; else printf '  %s✘%s %-13s %s\n      %sfalta:%s %s\n' "$R" "$Z" "$n" "$d" "$Y" "$Z" "${miss[*]}"; fi
  done
  say ""
  say "  Instalar só um:   ./install.sh --component audio --deps      Conferir só um:   ./install.sh --component rede --check"
}

rust_ok() {
  case " ${NORI_FORCE_MISSING:-} " in *" rust "*) return 1 ;; esac
  have cargo && have rustc || return 1
  local v; v="$(rustc --version 2>/dev/null | awk '{print $2}')"
  [ -n "$v" ] && [ "$(printf '%s\n%s\n' "$MIN_RUST" "$v" | sort -V | head -1)" = "$MIN_RUST" ]
}

chafa_ok() {
  case " ${NORI_FORCE_MISSING:-} " in *" chafa "*) return 1 ;; esac
  pkg-config --atleast-version="$MIN_CHAFA" chafa 2>/dev/null
}
chafa_pkg() { case "$FAMILY" in arch) echo chafa ;; debian) echo libchafa-dev ;; fedora) echo chafa-devel ;; *) echo "chafa (com cabeçalhos de desenvolvimento)" ;; esac; }

check_deps() {
  step "Dependências  ($DISTRO_NAME → $FAMILY)"
  MISS_REQ=() MISS_SRC=() MISS_OPT=()
  local e c r p
  for e in "${DEPS_TABLE[@]}"; do
    IFS='|' read -r c r _ <<<"$e"; p="$(pkg_of "$e")"
    in_scope "$c" || continue
    if cmd_ok "$c"; then
      ok "$c"
    else
      local how="pacote: $p"; [ "$p" = "-" ] && how="não está nos repositórios — o instalador compila (./install.sh --deps)"
      [ "$FAMILY" = unknown ] && how="instale pelo gerenciador da sua distribuição"
      if [ "$r" = 1 ]; then err "$c  (obrigatório · $how)"; MISS_REQ+=("$c"); else warn "$c  (opcional · $how)"; MISS_OPT+=("$c"); fi
      [ "$p" = "-" ] && MISS_SRC+=("$c")
    fi
  done
  if [ "${#ONLY[@]}" -gt 0 ]; then
    say ""
    if [ "${#MISS_REQ[@]}" -eq 0 ] && [ "${#MISS_OPT[@]}" -eq 0 ]; then ok "componente(s) ${ONLY_NAMES[*]}: tudo instalado"; else warn "componente(s) ${ONLY_NAMES[*]}: faltam ${#MISS_OPT[@]} opcional(is) e ${#MISS_REQ[@]} obrigatório(s)"; fi
    # quem pede UM módulo precisa de todos os comandos dele: faltar qualquer um (mesmo "opcional" no geral) é falha
    [ "${#MISS_REQ[@]}" -eq 0 ] && [ "${#MISS_OPT[@]}" -eq 0 ]
    return
  fi
  if rust_ok; then ok "rust $(rustc --version | awk '{print $2}')"; else
    err "rust ≥ $MIN_RUST  (obrigatório · $(have rustc && echo "encontrei $(rustc --version | awk '{print $2}'), antigo demais" || echo "não encontrado") — ./install.sh --deps instala pelo rustup)"; MISS_REQ+=(rust)
  fi
  for lib in cairo pangocairo xkbcommon; do
    if pkg-config --exists "$lib" 2>/dev/null; then ok "lib$lib"; else err "lib$lib  (obrigatória para compilar)"; MISS_REQ+=("lib$lib"); fi
  done
  if chafa_ok; then ok "libchafa $(pkg-config --modversion chafa)"; else err "libchafa ≥ $MIN_CHAFA  (obrigatória para compilar as prévias da TUI · pacote: $(chafa_pkg))"; MISS_REQ+=(libchafa); fi
  [ -e /usr/include/security/pam_appl.h ] && ok "libpam (cabeçalhos)" || { err "libpam (cabeçalhos)  (obrigatória para compilar)"; MISS_REQ+=(libpam); }
  local fonts; fonts="$(fc-list 2>/dev/null || true)"
  grep -qi "Symbols Nerd Font\|Nerd Font" <<<"$fonts" && ok "Nerd Font" || warn "nenhuma Nerd Font encontrada (os ícones da barra dependem dela; --deps baixa a Symbols Nerd Font)"
  if have i3lock && ! grep -qi "\.c\.\|color" <<<"$(i3lock --version 2>&1)"; then
    warn "i3lock simples (não é o -color): o bloqueio do Nori usa a tela própria, o i3lock só é o plano B (visual básico)"
  fi
  local pv; pv="$(picom --version 2>/dev/null | sed 's/^v//' | cut -d. -f1 | grep -o '^[0-9]*' || true)"
  if [ -n "$pv" ] && [ "$pv" -lt 12 ]; then warn "picom $pv é antigo: as animações precisam do picom ≥ 12 (compile o do GitHub: yshui/picom); o resto funciona"; fi
  say ""
  if [ "${#MISS_REQ[@]}" -eq 0 ]; then ok "tudo o que é obrigatório está instalado"; else err "faltam ${#MISS_REQ[@]} item(ns) obrigatório(s): ${MISS_REQ[*]}"; fi
  [ "${#MISS_REQ[@]}" -eq 0 ]
}

# ───────────────────────── instalação das dependências ─────────────────────────
distro_packages() {  # imprime os pacotes (repositório oficial) da família atual, sem o que não existe lá
  local e p out=()
  for e in "${DEPS_TABLE[@]}"; do in_scope "${e%%|*}" || continue; p="$(pkg_of "$e")"; [ "$p" = "-" ] || out+=("$p"); done
  printf '%s\n' "${out[@]}" | sort -u
}

install_rust() {
  rust_ok && return 0
  warn "rust ≥ $MIN_RUST não encontrado (o pacote da distribuição costuma ser antigo)"
  if ask "Instalar o Rust pelo rustup (https://sh.rustup.rs) na sua pasta pessoal?"; then
    if [ "$DRY" = 1 ]; then say "${D}[dry-run]${Z} curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh -s -- -y --profile minimal"; else
      curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh -s -- -y --profile minimal
      # shellcheck disable=SC1091
      . "$HOME/.cargo/env"
    fi
  else
    err "sem o Rust ≥ $MIN_RUST não dá para compilar o serp"; exit 1
  fi
}

cargo_tool() {       # cargo_tool <comando> <args do cargo install…>
  local cmd="$1"; shift
  cmd_ok "$cmd" && return 0
  step "Compilando $cmd (cargo — leva alguns minutos)"
  run cargo install --locked "$@" || { warn "não consegui compilar $cmd; veja a mensagem acima"; return 0; }
  run mkdir -p "$HOME/.local/bin"
  [ -x "$HOME/.cargo/bin/$cmd" ] && safe_link "$HOME/.cargo/bin/$cmd" "$HOME/.local/bin/$cmd"
  return 0
}

symbols_font() {     # Arch tem pacote; nas outras, baixa só a Symbols Nerd Font (~3 MB)
  grep -qi "Symbols Nerd Font" <<<"$(fc-list 2>/dev/null)" && return 0
  [ "$FAMILY" = arch ] && return 0
  step "Fonte de ícones (Symbols Nerd Font)"
  local d="$HOME/.local/share/fonts/nori"; run mkdir -p "$d"
  if [ "$DRY" = 1 ]; then say "${D}[dry-run]${Z} baixar NerdFontsSymbolsOnly.tar.xz do GitHub (ryanoasis/nerd-fonts) para $d e rodar fc-cache"; return 0; fi
  local tmp; tmp="$(mktemp -d)"
  if curl -fsSL "https://github.com/ryanoasis/nerd-fonts/releases/latest/download/NerdFontsSymbolsOnly.tar.xz" -o "$tmp/s.tar.xz" && tar -xJf "$tmp/s.tar.xz" -C "$d" --wildcards '*.ttf' 2>/dev/null; then
    fc-cache -f "$d" >/dev/null 2>&1 || true; ok "fonte instalada em $d"
  else warn "não consegui baixar a fonte; instale uma Nerd Font à mão (nerdfonts.com)"; fi
  rm -rf "$tmp"
}

# só os pacotes do(s) componente(s) escolhido(s): nada de bibliotecas de compilação, Rust ou fontes
install_component_deps() {
  step "Instalando as dependências de: ${ONLY_NAMES[*]}  ($DISTRO_NAME → $FAMILY)"
  local pk=() e c p src=()
  for e in "${DEPS_TABLE[@]}"; do
    c="${e%%|*}"; in_scope "$c" || continue; cmd_ok "$c" && continue
    p="$(pkg_of "$e")"; if [ "$p" = "-" ]; then src+=("$c"); else pk+=("$p"); fi
  done
  mapfile -t pk < <(printf '%s\n' "${pk[@]}" | sort -u | sed '/^$/d')
  if [ "${#pk[@]}" -eq 0 ] && [ "${#src[@]}" -eq 0 ]; then ok "nada a instalar"; return 0; fi
  case "$FAMILY" in
    arch)
      local aur=() off=() x
      for x in "${pk[@]}"; do case "$x" in eww|matugen|i3lock-color|satty|xwinwrap|gpu-screen-recorder) aur+=("$x") ;; *) off+=("$x") ;; esac; done
      [ "${#off[@]}" -gt 0 ] && run sudo pacman -S --needed --noconfirm "${off[@]}"
      if [ "${#aur[@]}" -gt 0 ]; then
        if have yay; then run yay -S --needed --noconfirm "${aur[@]}"; elif have paru; then run paru -S --needed --noconfirm "${aur[@]}"; else warn "do AUR: ${aur[*]} (instale com yay/paru)"; fi
      fi ;;
    debian) [ "${#pk[@]}" -gt 0 ] && { run sudo apt-get update; run sudo apt-get install -y "${pk[@]}"; } ;;
    fedora) [ "${#pk[@]}" -gt 0 ] && run sudo dnf install -y "${pk[@]}" ;;
    *) warn "distribuição não reconhecida: instale à mão: ${pk[*]}" ;;
  esac
  [ "${#src[@]}" -gt 0 ] && warn "sem pacote nesta distribuição (compile à mão): ${src[*]}  — o instalador completo (--deps sem --component) compila eww e matugen"
  return 0
}

install_deps() {
  step "Instalando dependências  ($DISTRO_NAME → $FAMILY)"
  local pk=()
  case "$FAMILY" in
    arch)
      mapfile -t pk < <(distro_packages | grep -vx 'eww\|matugen\|i3lock-color\|satty\|xwinwrap\|gpu-screen-recorder')
      run sudo pacman -S --needed --noconfirm "${pk[@]}" "${LIBS_arch[@]}" || warn "o pacman reclamou de algum pacote; confira acima"
      local aur=() p
      for p in eww matugen i3lock-color xwinwrap gpu-screen-recorder satty; do have "$p" || pacman -Qq "$p" >/dev/null 2>&1 || aur+=("$p"); done
      if [ "${#aur[@]}" -gt 0 ]; then
        if have yay; then run yay -S --needed --noconfirm "${aur[@]}"
        elif have paru; then run paru -S --needed --noconfirm "${aur[@]}"
        else warn "pacotes do AUR que faltam: ${aur[*]}"; say "  instale com um helper (yay/paru):  yay -S ${aur[*]}"; fi
      fi ;;
    debian)
      mapfile -t pk < <(distro_packages)
      run sudo apt-get update
      run sudo apt-get install -y "${pk[@]}" "${LIBS_debian[@]}" "${EWW_LIBS_debian[@]}" || warn "o apt reclamou de algum pacote; confira acima (alguns nomes mudam entre versões)" ;;
    fedora)
      mapfile -t pk < <(distro_packages)
      run sudo dnf install -y "${pk[@]}" "${LIBS_fedora[@]}" "${EWW_LIBS_fedora[@]}" || warn "o dnf reclamou de algum pacote; confira acima (o ffmpeg completo exige o RPM Fusion)" ;;
    *)
      warn "distribuição não reconhecida: instale à mão o que ./install.sh --check apontar"
      return 0 ;;
  esac
  symbols_font
  if [ "$FAMILY" != arch ]; then
    install_rust
    export PATH="$HOME/.cargo/bin:$PATH"
    cmd_ok eww     || cargo_tool eww --git https://github.com/elkowar/eww --tag "$EWW_TAG" --no-default-features --features x11 eww
    cmd_ok matugen || cargo_tool matugen matugen
  elif ! rust_ok; then install_rust; fi
}

# ───────────────────────── etapas ─────────────────────────
# ── instalação reversível ──────────────────────────────────────────────────────
# Tudo o que o instalador cria fica registrado em ~/.local/state/bspwm-serp/install.manifest (formato 2: cabeçalho "# nori-manifest v2",
# campos em base64; os registros antigos — link, line, module em texto puro — continuam sendo lidos). A remoção só desfaz o que o
# manifesto prova ser do Nori; o que mudou depois (link trocado, arquivo editado) é preservado e relatado.
#   link2 <caminho> <destino> <backup> created|kept   created = o Nori criou (e remove); kept = já existia igual (nunca é removido)
#   line2 <arquivo> <trecho> <deslocamento> <sha-antes> <sem-LF> <novo> <pasta-nova> <backup>   o trecho EXATO acrescentado
# Se uma etapa falha, as mudanças DESTA execução são desfeitas pelo diário (JOURNAL, também gravado em disco: se o processo morrer, a
# próxima execução desfaz o que ficou). Uma trava impede duas execuções ao mesmo tempo. Nada é restaurado à força sobre o que o
# usuário alterou depois.
STATE="${XDG_STATE_HOME:-$HOME/.local/state}/bspwm-serp"
MAN="$STATE/install.manifest"
LOCKD="$STATE/install.lock"
JFILE="$STATE/install.journal.$$"
MAN_VERSION=2
JOURNAL=()
CLEAN=()              # pastas temporárias a apagar na saída
LOCK_OWNED=0
MAN0=0
BKR=""                # pasta de backup DESTA execução (exclusiva, só do dono); criada quando algo precisa ser guardado
TAB=$'\t'

# campos do manifesto/diário: base64 numa linha só ("-" = vazio), para caminhos com espaço, tabulação ou quebra de linha
b64() { if [ -z "$1" ]; then printf -- '-'; else printf '%s' "$1" | base64 -w0; fi; }
dec() { # dec VAR campo → VAR recebe o texto original (inclusive quebras de linha finais)
  if [ "$2" = "-" ] || [ -z "$2" ]; then printf -v "$1" '%s' ""; return 0; fi
  local _t; _t="$(printf '%s' "$2" | base64 -d 2>/dev/null; printf x)"; printf -v "$1" '%s' "${_t%x}"
}

man_add() { # tipo campo… → uma linha no manifesto (≠0 se não gravou)
  [ "$DRY" = 1 ] && return 0
  mkdir -p "$STATE" || return 1
  [ -f "$MAN" ] || printf '# nori-manifest v%s\n' "$MAN_VERSION" >> "$MAN" || return 1
  local line="$1" f; shift
  for f in "$@"; do line+="$TAB$f"; done
  printf '%s\n' "$line" >> "$MAN"
}
man_has() { [ -f "$MAN" ] && awk -F'\t' -v k="$1" -v p="$2" '$1==k && $2==p {f=1} END {exit !f}' "$MAN"; }
# o Nori CRIOU este link (registro legado "link" ou "link2 … created")?
man_owns_link() {
  [ -f "$MAN" ] || return 1
  local e; e="$(b64 "$1")"
  awk -F'\t' -v p="$1" -v e="$e" '($1=="link" && $2==p) || ($1=="link2" && $2==e && $5=="created") {f=1} END {exit !f}' "$MAN"
}

jr_add() { # tipo campo… → desfazível; gravado em disco ANTES da mudança (o desfazer é idempotente e confere o estado)
  local line="$1" f; shift
  for f in "$@"; do line+="$TAB$f"; done
  JOURNAL+=("$line")
  [ "$DRY" = 1 ] && return 0
  mkdir -p "$STATE" || return 1
  [ -f "$JFILE" ] || printf 'man0\t%s\n' "$MAN0" > "$JFILE" || return 1
  printf '%s\n' "$line" >> "$JFILE"
}

# pasta de backup exclusiva desta execução (0700): o carimbo em segundos não basta para ser único
bk_dir() {
  [ -n "$BKR" ] && return 0
  mkdir -p "$HOME/.config" || return 1
  BKR="$(umask 077; mktemp -d "$HOME/.config/bspwm-serp-backup-$TS-XXXXXX")" || { err "não consegui criar a pasta de backup em $HOME/.config"; return 1; }
  chmod 700 "$BKR" || return 1
}
bk_name() { # bk_name <caminho> → BKNAME = caminho livre dentro da pasta de backup
  local base n=0; base="$BKR/$(printf '%s' "$1" | tr '/\n' '__')"; BKNAME="$base"
  while [ -e "$BKNAME" ] || [ -L "$BKNAME" ]; do n=$((n + 1)); BKNAME="$base.$n"; done
}

# ── desfazer uma linha acrescentada (ver append_once) ──────────────────────────
# Restaura o arquivo ao que era: se nada mudou depois, devolve os bytes originais; se há edições suas depois, tira só o trecho
# comprovado; se não dá para ter certeza (trecho repetido), preserva o arquivo. Devolve 0 (feito / nada a fazer) ou 2 (preservado).
line_unapply() { # $1=caminho(b64) $2=trecho(b64) $3=deslocamento $4=sha-antes $5=sem-LF $6=arquivo-novo $7=pasta-nova $8=quieto
  local path blk pos="$3" sha="$4" nolf="$5" created="$6" dirnew="$7" quiet="${8:-}" real size L bf="" res="" text pre
  dec path "$1"; dec blk "$2"
  [ -f "$path" ] || { [ -n "$quiet" ] || say "  (não encontrei $path: nada a desfazer)"; return 0; }
  real="$(readlink -f -- "$path")"
  bf="$(mktemp)" || return 1; printf '%s' "$blk" > "$bf"
  L="$(stat -c%s -- "$bf")"; size="$(stat -c%s -- "$real")"
  text="${blk#?}"; text="${text%?}"
  pre=0
  if [ "$size" -ge "$pos" ] && [ "$(head -c "$pos" -- "$real" | sha256sum | cut -d' ' -f1)" = "$sha" ]; then pre=1; fi
  res="$(mktemp "$(dirname "$real")/.nori-tmp.XXXXXX")" || { rm -f "$bf"; return 1; }
  local rc=0 done_=0
  if [ "$pre" = 1 ] && [ "$size" -eq $((pos + L)) ] && tail -c "$L" -- "$real" | cmp -s - "$bf"; then
    # nada mudou depois: devolve exatamente o original
    if [ "$created" = 1 ]; then
      rm -f -- "$real" "$res"; [ "$dirnew" = 1 ] && rmdir "$(dirname "$real")" 2>/dev/null
    else
      cp -p -- "$real" "$res" && head -c "$pos" -- "$real" > "$res" && [ "$(sha256sum < "$res" | cut -d' ' -f1)" = "$sha" ] && mv -f -- "$res" "$real" || rc=1
    fi
    done_=1
  elif [ "$pre" = 1 ] && [ "$size" -gt $((pos + L)) ] && tail -c +$((pos + 1)) -- "$real" | head -c "$L" | cmp -s - "$bf"; then
    # o trecho está onde foi posto e você escreveu depois dele: tira só ele
    if cp -p -- "$real" "$res" && { head -c "$pos" -- "$real"; [ "$nolf" = 1 ] && printf '\n'; tail -c +$((pos + L + 1)) -- "$real"; } > "$res"; then mv -f -- "$res" "$real" || rc=1; else rc=1; fi
    done_=1
  fi
  if [ "$done_" = 0 ]; then
    # você editou o começo do arquivo: só dá para agir se a linha do Nori aparece UMA vez
    local n ln prev
    n="$(grep -c -x -F --binary-files=text -- "$text" "$real" || true)"
    if [ "$n" = 0 ]; then
      [ -n "$quiet" ] || say "  (a linha do Nori já não está em $path)"
    elif [ "$n" = 1 ] && [ "$size" -ge "$L" ] && tail -c "$L" -- "$real" | cmp -s - "$bf"; then
      # a única ocorrência é o trecho inteiro no fim do arquivo (você mexeu só no começo): tira exatamente ele
      if cp -p -- "$real" "$res" && head -c $((size - L)) -- "$real" > "$res"; then
        if [ "$created" = 1 ] && ! grep -q '[^[:space:]]' "$res"; then rm -f -- "$real" "$res"; [ "$dirnew" = 1 ] && rmdir "$(dirname "$real")" 2>/dev/null; else mv -f -- "$res" "$real" || rc=1; fi
      else rc=1; fi
    elif [ "$n" = 1 ]; then
      ln="$(grep -n -x -F --binary-files=text -- "$text" "$real" | head -1 | cut -d: -f1)"
      prev=""; [ "$ln" -gt 1 ] && prev="$(sed -n "$((ln - 1))p" -- "$real")"
      if cp -p -- "$real" "$res"; then
        if [ "$ln" -gt 1 ] && [ -z "$prev" ] && [ "$nolf" != 1 ]; then sed "$((ln - 1)),${ln}d" -- "$real" > "$res"; else sed "${ln}d" -- "$real" > "$res"; fi
        if [ "$created" = 1 ] && ! grep -q '[^[:space:]]' "$res"; then rm -f -- "$real" "$res"; [ "$dirnew" = 1 ] && rmdir "$(dirname "$real")" 2>/dev/null; else mv -f -- "$res" "$real" || rc=1; fi
      else rc=1; fi
    else
      warn "preservado: $path tem a linha do Nori $n vezes e foi editado; remova à mão a que foi acrescentada pelo instalador (a última do bloco que ele pôs): $text"
      rc=2
    fi
  fi
  rm -f -- "$bf" "$res" 2>/dev/null
  return "$rc"
}

# desfaz o diário (do fim para o começo). Cada passo confere o estado antes: nunca sobrescreve o que o usuário mudou.
rollback() {
  local i k a b c d e f g p t had_e=0
  case $- in *e*) had_e=1 ;; esac
  set +e
  for ((i = ${#JOURNAL[@]} - 1; i >= 0; i--)); do
    IFS="$TAB" read -r k a b c d e f g <<<"${JOURNAL[$i]}"
    case "$k" in
      link) dec p "$a"; dec t "$b"; [ -L "$p" ] && [ "$(readlink "$p")" = "$t" ] && rm -f -- "$p" ;;
      mv)   dec p "$a"; dec t "$b"   # p = backup, t = lugar original
            if [ -e "$p" ] || [ -L "$p" ]; then
              if [ -e "$t" ] || [ -L "$t" ]; then warn "não restaurei $t: já existe algo ali (o original está em $p)"; else mv -- "$p" "$t"; fi
            fi ;;
      line) line_unapply "$a" "$b" "$c" "$d" "$e" "$f" "$g" quieto ;;
    esac
  done
  if [ -f "$MAN" ]; then if [ "${MAN0:-0}" -eq 0 ]; then rm -f "$MAN"; else truncate -s "$MAN0" "$MAN" 2>/dev/null; fi; fi
  JOURNAL=()
  [ "$had_e" = 1 ] && set -e
  return 0
}

# execução anterior que morreu no meio (SIGKILL, queda de energia): desfaz o que ela deixou, com a mesma conferência de estado
recover_journals() {
  local j pid m0
  for j in "$STATE"/install.journal.*; do
    [ -f "$j" ] || continue
    pid="${j##*.}"; kill -0 "$pid" 2>/dev/null && continue        # de uma execução ainda viva
    warn "encontrei uma execução INTERROMPIDA do instalador ($(basename "$j")): desfazendo o que ficou pela metade"
    m0="$(sed -n 's/^man0\t//p' "$j" | head -1)"
    mapfile -t JOURNAL < <(grep -v '^man0' "$j" || true)
    MAN0="${m0:-$MAN0}"; rollback; MAN0="$(stat -c%s "$MAN" 2>/dev/null || echo 0)"
    rm -f "$j"; ok "execução interrompida desfeita"
  done
  JOURNAL=()
}

# trava: uma execução que escreve por vez. O filho do próprio instalador (ex.: instalar módulo novo na atualização) herda a do pai.
acquire_lock() {
  [ "$DRY" = 1 ] && return 0
  if [ -n "${NORI_LOCK_PID:-}" ] && [ "$(cat "$LOCKD/pid" 2>/dev/null)" = "$NORI_LOCK_PID" ] && kill -0 "$NORI_LOCK_PID" 2>/dev/null; then return 0; fi
  mkdir -p "$STATE" || { err "não consegui criar $STATE"; return 1; }
  local tries=0 old
  while ! mkdir "$LOCKD" 2>/dev/null; do
    old="$(cat "$LOCKD/pid" 2>/dev/null || true)"
    if [ -n "$old" ] && kill -0 "$old" 2>/dev/null && [[ "$(tr "\0" " " < "/proc/$old/cmdline" 2>/dev/null)" == *install* ]]; then
      err "outra execução do instalador está em andamento (PID $old): espere terminar. Se não houver nenhuma, apague $LOCKD"
      return 1
    fi
    tries=$((tries + 1))
    [ "$tries" -gt 4 ] && { err "não consegui obter a trava em $LOCKD (apague a pasta se nenhuma execução estiver rodando)"; return 1; }
    if [ -z "$old" ] && [ "$tries" -le 1 ]; then sleep 0.3; continue; fi   # a outra execução acabou de criar a trava e ainda vai gravar o PID
    rm -f "$LOCKD/pid"; rmdir "$LOCKD" 2>/dev/null || true               # trava de processo que já morreu
  done
  echo $$ > "$LOCKD/pid" || return 1
  LOCK_OWNED=1; export NORI_LOCK_PID=$$
  MAN0="$(stat -c%s "$MAN" 2>/dev/null || echo 0)"
  recover_journals
}

on_exit() {
  local rc=$? d
  set +e
  trap - EXIT
  if [ "$rc" -ne 0 ] && [ "$DRY" = 0 ] && [ "${#JOURNAL[@]}" -gt 0 ]; then err "falhou (código $rc): desfazendo as mudanças desta execução"; rollback; fi
  [ "$DRY" = 0 ] && rm -f "$JFILE"
  for d in "${CLEAN[@]}"; do [ -n "$d" ] && rm -rf -- "$d"; done
  if [ "$LOCK_OWNED" = 1 ]; then rm -f "$LOCKD/pid"; rmdir "$LOCKD" 2>/dev/null; fi
  return 0
}
trap on_exit EXIT
trap 'exit 130' INT
trap 'exit 143' TERM
trap 'exit 129' HUP

# link atômico: cria ao lado e troca de nome (sem janela em que o caminho não existe)
atomic_link() { # alvo caminho
  local tmp="$2.nori-tmp.$$"
  ln -s -- "$1" "$tmp" && mv -T -f -- "$tmp" "$2"
}

# cria o link CAMINHO → ALVO; se já existe outra coisa ali (arquivo, pasta, link de outro programa, link quebrado), guarda no backup ANTES.
# Um link que já existia igual NÃO passa a ser do Nori (a remoção não o apaga).
safe_link() {
  local target="$1" path="$2" bkp=""
  if [ -L "$path" ] && [ "$(readlink "$path")" = "$target" ]; then
    say "  já está: $path"
    man_owns_link "$path" || man_add link2 "$(b64 "$path")" "$(b64 "$target")" - kept || return 1
    return 0
  fi
  if [ -e "$path" ] || [ -L "$path" ]; then
    if [ "$DRY" = 1 ]; then say "  [dry-run] backup de $path"; else
      bk_dir || return 1; bk_name "$path"; bkp="$BKNAME"
      jr_add mv "$(b64 "$bkp")" "$(b64 "$path")" || return 1
      mv -- "$path" "$bkp" || { err "não consegui guardar $path em $bkp"; return 1; }
      say "  backup: $path → $bkp"
    fi
  fi
  run mkdir -p "$(dirname "$path")" || return 1
  jr_add link "$(b64 "$path")" "$(b64 "$target")" || return 1
  run ln -s "$target" "$path" || return 1
  man_add link2 "$(b64 "$path")" "$(b64 "$target")" "$(b64 "$bkp")" created || return 1
}

# acrescenta UMA linha no fim do arquivo (kitty, ghostty). Backup verificado ANTES; escrita numa cópia e troca atômica; o trecho exato
# (separador incluso) vai para o manifesto, para a remoção devolver os mesmos bytes.
append_once() { # arquivo linha
  local f="$1" text="$2" real dir dirnew=0 created=0 nolf=0 pos=0 sha tmp block bkp="" m
  if grep -qxF -- "$text" "$f" 2>/dev/null; then say "  já está: $f"; return 0; fi
  if [ "$DRY" = 1 ]; then printf '%s[dry-run]%s acrescentar em %s: %s\n' "$D" "$Z" "$f" "$text"; return 0; fi
  real="$f"
  if [ -L "$f" ]; then
    real="$(readlink -f -- "$f")"
    if [ ! -f "$real" ] || [ ! -w "$real" ]; then err "$f é um link simbólico para $real, que não existe ou não pode ser alterado: não mexi em nada"; return 1; fi
    warn "$f é um link simbólico: a linha entra no arquivo de destino ($real)"
  elif [ -e "$f" ] && [ ! -f "$f" ]; then
    err "$f existe mas não é um arquivo comum: não mexi em nada"; return 1
  fi
  dir="$(dirname -- "$real")"
  [ -d "$dir" ] || { mkdir -p "$dir" || return 1; dirnew=1; }
  block=$'\n'"$text"$'\n'
  tmp="$(mktemp "$dir/.nori-tmp.XXXXXX")" || { err "não consegui criar um arquivo temporário em $dir"; return 1; }
  if [ -e "$real" ]; then
    bk_dir || { rm -f "$tmp"; return 1; }; bk_name "$real"; bkp="$BKNAME"
    if ! cp -p -- "$real" "$bkp"; then err "não consegui copiar o backup de $real para $bkp: nada foi alterado"; rm -f "$tmp" "$bkp"; return 1; fi
    if ! cmp -s -- "$real" "$bkp"; then err "o backup de $real não confere com o original: nada foi alterado"; rm -f "$tmp" "$bkp"; return 1; fi
    pos="$(stat -c%s -- "$real")"; sha="$(sha256sum < "$real" | cut -d' ' -f1)"
    if [ "$pos" -gt 0 ] && [ "$(tail -c1 -- "$real" | od -An -tx1 | tr -d ' \n')" != 0a ]; then nolf=1; fi
    if ! cp -p -- "$real" "$tmp" || ! printf '%s' "$block" >> "$tmp" || ! cmp -s -n "$pos" -- "$real" "$tmp"; then err "não consegui preparar a nova versão de $real: nada foi alterado"; rm -f "$tmp"; return 1; fi
  else
    created=1; sha="$(printf '' | sha256sum | cut -d' ' -f1)"
    m="$(printf '%o' $((0666 & ~$(umask))))"
    if ! printf '%s' "$block" > "$tmp" || ! chmod "$m" "$tmp"; then err "não consegui preparar $real"; rm -f "$tmp"; return 1; fi
  fi
  jr_add line "$(b64 "$f")" "$(b64 "$block")" "$pos" "$sha" "$nolf" "$created" "$dirnew" || { rm -f "$tmp"; return 1; }
  mv -f -- "$tmp" "$real" || { err "não consegui gravar $real"; rm -f "$tmp"; return 1; }
  man_add line2 "$(b64 "$f")" "$(b64 "$block")" "$pos" "$sha" "$nolf" "$created" "$dirnew" "$(b64 "$bkp")" || { err "não consegui registrar a alteração no manifesto"; return 1; }
  ok "$f"
}

# o serp procura o rice em ~/.config/bspwm-serp: se o repositório foi clonado em outro lugar, liga para lá
ensure_home() {
  step "Pasta do projeto"
  if [ "$HERE" = "$NORI" ]; then ok "$NORI"; return 0; fi
  if [ -L "$NORI" ] && [ "$(readlink -f "$NORI")" = "$HERE" ]; then
    ok "$NORI → $HERE"
    man_owns_link "$NORI" || man_add link2 "$(b64 "$NORI")" "$(b64 "$(readlink "$NORI")")" - kept || return 1
    return 0
  fi
  if [ -e "$NORI" ] || [ -L "$NORI" ]; then
    err "$NORI já existe e não é este repositório."
    say "  mova-o (mv $NORI $NORI.antigo) ou clone o Nori direto em $NORI"
    exit 1
  fi
  run mkdir -p "$(dirname "$NORI")" || return 1
  jr_add link "$(b64 "$NORI")" "$(b64 "$HERE")" || return 1
  run ln -s "$HERE" "$NORI" || return 1
  man_add link2 "$(b64 "$NORI")" "$(b64 "$HERE")" - created || return 1
  ok "$NORI → $HERE"
}

do_build() {
  step "Compilando o serp (Rust)"
  run chmod +x "$HERE/bspwm/bspwmrc" "$HERE/install.sh" "$HERE"/scripts/*.sh "$HERE"/eww/scripts/*.sh || return 1
  if [ "$BUILD" = 1 ]; then
    have cargo || { err "cargo não encontrado (instale o Rust: ./install.sh --deps  ou  https://rustup.rs)"; return 1; }
    # se a compilação falhar o cargo não troca o binário: o serp anterior continua valendo
    ( cd "$HERE/serp" && run cargo build --release --locked ) || { err "a compilação do serp falhou (o serp que já estava instalado continua em uso)"; return 1; }
  fi
  run mkdir -p "$HERE/bin" "$HOME/.local/bin" || return 1
  if [ "$DRY" = 1 ]; then run ln -sf "$HERE/serp/target/release/serp" "$HERE/bin/serp"; else atomic_link "$HERE/serp/target/release/serp" "$HERE/bin/serp" || { err "não consegui ligar $HERE/bin/serp"; return 1; }; fi
  safe_link "$HERE/bin/serp" "$HOME/.local/bin/serp" || return 1
  safe_link "$HERE/bin/serp" "$HOME/.local/bin/nori" || return 1
  ok "comandos: serp e nori (em ~/.local/bin)"
  case ":$PATH:" in *":$HOME/.local/bin:"*) ;; *) warn "~/.local/bin não está no seu PATH; acrescente ao seu shell:  export PATH=\"\$HOME/.local/bin:\$PATH\"" ;; esac
  if [ ! -f "$HERE/settings.toml" ]; then run cp "$HERE/settings.example.toml" "$HERE/settings.toml" || return 1; ok "settings.toml criado a partir do exemplo"; fi
  if [ "$DRY" = 0 ]; then
    "$HERE/bin/serp" apply --no-reload >/dev/null || { err "o serp apply falhou: as configs não foram geradas"; return 1; }
    ok "configs geradas (serp apply)"
  else run "$HERE/bin/serp" apply --no-reload; fi
}

do_bspwm() {
  do_build || return 1
  step "bspwm"
  if [ "$(readlink -f "$HOME/.config/bspwm" 2>/dev/null)" = "$HERE/bspwm" ]; then ok "~/.config/bspwm já aponta para o Nori"; else
    safe_link "$HERE/bspwm" "$HOME/.config/bspwm" || return 1
    ok "~/.config/bspwm → $HERE/bspwm"
  fi
  if [ -e /usr/share/xsessions/bspwm.desktop ]; then ok "sessão bspwm disponível no login"; else warn "não achei /usr/share/xsessions/bspwm.desktop: o pacote bspwm cria; sem ele, inicie com  startx (exec bspwm no ~/.xinitrc)"; fi
}

do_terminals() {
  step "Terminais"
  append_once "$HOME/.config/kitty/kitty.conf" "include $HERE/generated/kitty-colors.conf" || return 1
  append_once "$HOME/.config/ghostty/config"   "config-file = $HERE/generated/ghostty-colors" || return 1
}

do_tmux() {
  step "tmux"
  if [ -x "$HERE/bin/serp" ]; then run "$HERE/bin/serp" tmux install; else warn "serp ainda não compilado: rode ./install.sh antes"; fi
  say "  desfazer: nori tmux restore (devolve o tmux.conf como estava)"
}

do_gtk() {
  step "GTK"
  for v in 3.0 4.0; do
    f="$HOME/.config/gtk-$v/gtk.css"
    [ "$(readlink -f "$f" 2>/dev/null)" = "$HERE/generated/gtk.css" ] && { say "  já está: $f"; continue; }
    safe_link "$HERE/generated/gtk.css" "$f" || return 1
    ok "$f"
  done
}

do_fastfetch() {
  step "fastfetch"
  local f="$HOME/.config/fastfetch/config.jsonc"
  if [ "$(readlink -f "$f" 2>/dev/null)" = "$HERE/generated/fastfetch.jsonc" ]; then say "  já está: $f"; return; fi
  safe_link "$HERE/generated/fastfetch.jsonc" "$f" || return 1
  ok "$f → generated/fastfetch.jsonc"
  say "  dica: ${B}nori fetch${Z} mostra o mesmo, com o logo girando (coloque no .zshrc/.bashrc: nori fetch --once)"
}

do_uninstall() {
  step "Removendo o que o Nori instalou"
  local kept=0 fail=0
  # remove um link que o Nori criou, só se ainda aponta para o mesmo destino; devolve o original, se havia backup
  unlink_owned() { # caminho destino backup
    local p="$1" t="$2" b="$3"
    if [ -L "$p" ] && [ "$(readlink "$p")" = "$t" ]; then
      if run rm -f -- "$p"; then ok "removido $p"; else fail=1; return 0; fi
      if [ -n "$b" ] && { [ -e "$b" ] || [ -L "$b" ]; }; then
        if run mv -- "$b" "$p"; then ok "restaurado o original em $p"; else fail=1; warn "não consegui restaurar $p; o original continua em $b"; fi
      fi
    elif [ -e "$p" ] || [ -L "$p" ]; then
      warn "preservado: $p não aponta mais para o Nori (alterado depois); o backup, se houver, continua em ${b:-—}"; kept=1
    fi
    return 0
  }
  if [ -f "$MAN" ]; then
    local lines=() l k a b c d e f g h p t bk rc
    mapfile -t lines < <(tac "$MAN")
    for l in "${lines[@]}"; do
      case "$l" in '#'*|'') continue ;; esac
      IFS="$TAB" read -r k a b c d e f g h <<<"$l"
      case "$k" in
        link) unlink_owned "$a" "$b" "$c" ;;
        link2)
          dec p "$a"; dec t "$b"; dec bk "$c"
          if [ "$d" = created ]; then unlink_owned "$p" "$t" "$bk"
          else say "  preservado: $p já existia antes do Nori (não é dele, fica como está)"; fi ;;
        line)   # registro legado: só o texto da linha (sem o trecho exato)
          if grep -qxF "$b" "$a" 2>/dev/null; then
            if [ "$DRY" = 1 ]; then say "${D}[dry-run]${Z} tiraria a linha do Nori de $a"; else
              t="$(mktemp)"; awk -v text="$b" '{ if ($0 == text) { if (n>0 && buf[n]=="") n--; next } n++; buf[n]=$0 } END { for (i=1;i<=n;i++) print buf[i] }' "$a" > "$t" && cat "$t" > "$a"; rm -f "$t"
              if [ "$c" = novo ] && ! grep -q '[^[:space:]]' "$a"; then rm -f "$a"; rmdir "$(dirname "$a")" 2>/dev/null || true; fi
              ok "tirada a linha do Nori de $a"
            fi
          fi ;;
        line2)
          if [ "$DRY" = 1 ]; then say "${D}[dry-run]${Z} desfaria a linha do Nori em $(dec p "$a"; echo "$p")"; else
            rc=0; line_unapply "$a" "$b" "$c" "$d" "$e" "$f" "$g" || rc=$?
            case "$rc" in 0) dec p "$a"; ok "linha do Nori retirada de $p" ;; 2) kept=1 ;; *) fail=1; dec p "$a"; warn "não consegui desfazer a alteração em $p" ;; esac
          fi ;;
      esac
    done
    if [ "$DRY" = 0 ]; then
      local arq; arq="$(mktemp "$MAN.removido-XXXXXX")" && mv -f -- "$MAN" "$arq" || { fail=1; warn "não consegui arquivar o manifesto"; }
    fi
  elif compgen -G "$MAN.removido-*" >/dev/null; then
    # o manifesto já foi usado numa remoção anterior: não há mais o que provar que é do Nori, então nada é apagado
    ok "o Nori já foi removido antes (manifesto arquivado em $(dirname "$MAN")): nada a fazer"
    say "  Links como ~/.local/bin/nori que ainda existirem não são tocados: eram seus ou foram refeitos por você."
  else
    # instalação antiga, sem manifesto: só remove o que COMPROVADAMENTE aponta para este projeto
    warn "sem manifesto de instalação (instalação antiga): removendo só links que apontam para $HERE"
    local c f t
    for c in "$HOME/.local/bin/serp:$HERE/bin/serp" "$HOME/.local/bin/nori:$HERE/bin/serp" "$HOME/.config/bspwm:$HERE/bspwm" \
             "$HOME/.config/gtk-3.0/gtk.css:$HERE/generated/gtk.css" "$HOME/.config/gtk-4.0/gtk.css:$HERE/generated/gtk.css" \
             "$HOME/.config/fastfetch/config.jsonc:$HERE/generated/fastfetch.jsonc"; do
      f="${c%%:*}"; t="${c#*:}"
      if [ -L "$f" ] && [ "$(readlink "$f")" = "$t" ]; then run rm -f "$f"; ok "removido $f"
      elif [ -e "$f" ] || [ -L "$f" ]; then say "  preservado (não é do Nori): $f"; fi
    done
    local last; last="$(ls -dt "$HOME"/.config/bspwm-serp-backup-* 2>/dev/null | head -1 || true)"
    [ -n "$last" ] && say "  os arquivos que você tinha antes estão em $last"
  fi
  if [ -x "$HERE/bin/serp" ] && [ "$DRY" = 0 ]; then "$HERE/bin/serp" tmux restore 2>/dev/null || true; fi
  [ "$kept" = 1 ] && say "Itens marcados como preservados foram mexidos por você depois da instalação: confira à mão."
  say "As configs (settings.toml, generated/) e os backups ficaram. Apague a pasta do projeto à mão se quiser."
  say "${D}O que o instalador NÃO desfaz: pacotes do sistema (pacman/apt/dnf), Rust/rustup, eww e matugen compilados pelo cargo e a fonte em"
  say "~/.local/share/fonts/nori. Remova-os com o gerenciador de pacotes ou à mão (veja docs/manual/05-instalacao.md).${Z}"
  return "$fail"
}

# atualização, menu de texto e colaboração moram em scripts/ (o instalador continua funcionando mesmo sem eles, só sem essas opções)
for lib in update menu; do [ -f "$HERE/scripts/$lib.sh" ] && source "$HERE/scripts/$lib.sh"; done

ORIG_ARGC=$#
# módulos já instalados (do manifesto); sem registro (instalação antiga), só o bspwm
installed_modules() {
  local m out=()
  if [ -f "$MAN" ]; then while IFS=$'\t' read -r k m _; do [ "$k" = module ] && out+=("$m"); done < "$MAN"; fi
  [ "${#out[@]}" -gt 0 ] || out=(bspwm)
  printf '%s\n' "${out[@]}" | sort -u | tr '\n' ' '
}
do_reinstall() {
  local mods; read -ra mods <<<"$(installed_modules)"
  step "Reinstalando: ${mods[*]}"
  ensure_home || return 1
  local m; for m in "${mods[@]}"; do "do_$m" || return 1; done
  ok "pronto"
}

# ───────────────────────── principal ─────────────────────────
while [ $# -gt 0 ]; do
  case "$1" in
    --deps) DEPS=1 ;; --check) CHECK=1 ;; --dry-run|-n) DRY=1 ;; --no-build) BUILD=0 ;; --uninstall) UNINSTALL=1 ;;
    --components) LIST=1 ;;
    --component) shift; [ $# -gt 0 ] || { err "--component precisa de um nome"; exit 1; }
      cs="$(component_cmds "$1")" || { err "componente desconhecido: $1 (veja ./install.sh --components)"; exit 1; }
      ONLY_NAMES+=("$1"); for c in $cs; do ONLY+=("$c"); done ;;
    --menu) ACTION="menu" ;; --update) ACTION="update" ;; --plan) ACTION="plan" ;; --reinstall) ACTION="reinstall" ;;
    --restore-changes) ACTION="restore" ;; --all) RESTORE_ALL=1 ;; --make-patch) ACTION="patch" ;;
    --diff) ACTION="diff" ;; --show-incoming-diff) ACTION="incoming" ;; --contribute) ACTION="contribute" ;;
    -y|--yes) YES=1 ;; -h|--help) usage; exit 0 ;;
    bspwm|terminals|tmux|gtk|fastfetch) MODULES+=("$1") ;;
    /*|~/*|./*) RESTORE_DIR="$1" ;;    # pasta de backup (só vale com --restore-changes)
    *) err "opção desconhecida: $1"; usage; exit 1 ;;
  esac
  shift
done
# sem argumentos, num terminal: abre o menu
[ -z "$ACTION" ] && [ "$ORIG_ARGC" -eq 0 ] && [ -t 0 ] && [ -t 1 ] && ACTION="menu"
[ "${#MODULES[@]}" -gt 0 ] || MODULES=(bspwm)

detect_family
export PATH="$HOME/.cargo/bin:$HOME/.local/bin:$PATH"
say "${B}Nori${Z} — instalador"
[ "$DRY" = 1 ] && warn "modo --dry-run: nada será alterado"

case "$ACTION" in
  menu) menu_main; exit $? ;;
  update) acquire_lock || exit 1; do_update; exit $? ;;
  plan) upd_need_git && upd_pending_load && upd_analyze && upd_report; exit $? ;;
  reinstall) acquire_lock || exit 1; do_reinstall; exit $? ;;
  restore) acquire_lock || exit 1; do_restore_changes; exit $? ;;
  patch) do_make_patch; exit $? ;;
  diff) do_show_diff; exit $? ;;
  incoming) upd_need_git && upd_analyze && upd_show_incoming_diff; exit $? ;;
  contribute) do_contribute; exit 0 ;;
esac
if [ "$UNINSTALL" = 1 ]; then acquire_lock || exit 1; do_uninstall; exit $?; fi
if [ "$LIST" = 1 ]; then list_components; exit 0; fi
# --component: só confere/instala as dependências daquele componente e termina
if [ "${#ONLY[@]}" -gt 0 ]; then
  [ "$DEPS" = 1 ] && install_component_deps
  check_deps && exit 0 || exit 1
fi
if [ "$CHECK" = 1 ]; then check_deps && exit 0 || exit 1; fi
if [ "$DEPS" = 1 ]; then acquire_lock || exit 1; install_deps; fi
if [ -z "${NORI_SKIP_DEPS:-}" ] && ! check_deps; then   # NORI_SKIP_DEPS: só para os testes (tests/installer.sh)
  say ""
  say "Instale o que falta (no Arch:  ./install.sh --deps) e rode de novo."
  [ "$DRY" = 1 ] || exit 1
fi
acquire_lock || exit 1
ensure_home
for m in "${MODULES[@]}"; do
  "do_$m"
  if [ "$DRY" = 0 ] && ! man_has module "$m"; then man_add module "$m" || exit 1; fi
done
step "Pronto"
say "  • Abra o configurador:      ${B}nori${Z}   (ou serp)   — ${B}s${Z} salva e aplica"
say "  • Escolha um wallpaper:     ${B}Super+W${Z}   (as cores do tema vêm dele)"
say "  • Confira a instalação:     ${B}serp doctor${Z}"
say "  • Escolha \"bspwm\" na tela de login e entre."
