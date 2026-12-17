# 05 — Instalação (`install.sh`)

O `install.sh` (raiz do repositório, ~456 linhas de Bash) confere e instala as dependências, compila o `serp`, gera as configurações e liga o Nori ao seu sistema. Este manual descreve cada opção, cada módulo, o modo por componente (`--component`), o que é alterado no sistema e como desfazer.

> **Aviso de honestidade.** Só o **Arch Linux** (e derivados) foi testado de verdade. As tabelas e comandos para **Debian/Ubuntu e Fedora existem no script, mas nunca foram executados numa máquina real**: nomes de pacotes podem estar errados ou mudar entre versões, e a compilação do `eww` nessas distros não foi validada. Trate-os como ponto de partida.

**Índice**

1. [Visão geral](#1-visão-geral)
2. [Como usar](#2-como-usar)
3. [Como funciona por dentro](#3-como-funciona-por-dentro)
4. [Arquivos, estado e cache](#4-arquivos-estado-e-cache)
5. [Componentes e dependências por distribuição](#5-componentes-e-dependências-por-distribuição)
6. [O que cada módulo altera e como reverter](#6-o-que-cada-módulo-altera-e-como-reverter)
7. [Como adicionar/alterar uma dependência ou componente](#7-como-adicionaralterar-uma-dependência-ou-componente)
8. [Instalar à mão, sem o script](#8-instalar-à-mão-sem-o-script)
9. [Solução de problemas](#9-solução-de-problemas)
10. [Testes e desenvolvimento](#10-testes-e-desenvolvimento)

---

## 1. Visão geral

O instalador faz, nesta ordem (função principal no fim do `install.sh`):

1. lê as opções e detecta a distribuição (`detect_family`);
2. opcionalmente instala dependências (`--deps` → `install_deps` ou `install_component_deps`);
3. confere dependências (`check_deps`); sem as obrigatórias, para (exceto em `--dry-run`);
4. garante que `~/.config/bspwm-serp` aponte para o repositório (`ensure_home`);
5. executa os módulos pedidos (`do_bspwm`, `do_terminals`, `do_gtk`, `do_fastfetch`).

Tudo o que o Nori usa é chamado por **caminho absoluto** a partir do `bspwmrc`, então o instalador não mexe em configurações de outros WMs (Hyprland, i3…).

## 2. Como usar

```bash
git clone <repositório> ~/.config/bspwm-serp
cd ~/.config/bspwm-serp
./install.sh --check            # só confere, não altera nada
./install.sh --deps             # instala dependências (pede sudo)
./install.sh                    # módulo padrão: bspwm
./install.sh bspwm terminals gtk fastfetch   # tudo
```

### Opções

| Opção | Efeito (código) |
|---|---|
| `--deps` | Instala dependências: Arch (`pacman` + AUR via `yay`/`paru`), Debian/Ubuntu (`apt-get`), Fedora (`dnf`). O que não existe nos repositórios (`eww`, `matugen`) é compilado com `cargo`; o Rust ≥ 1.90 vem do `rustup` se faltar. |
| `--check` | Só confere o que está instalado/faltando; sai com código ≠ 0 se faltar algo **obrigatório**. |
| `--dry-run`, `-n` | Mostra o que seria feito (`run()` imprime `[dry-run] …` em vez de executar). |
| `--no-build` | Não roda `cargo build --release`; usa o `serp/target/release/serp` existente. |
| `--uninstall` | Desfaz **só o que o manifesto prova ser do Nori**: links que ele *criou* (os que já existiam antes ficam), linhas acrescentadas (devolve os mesmos bytes do arquivo) e arquivos que ele criou; devolve os originais do backup. O que você mudou depois é preservado e avisado. Configs, backups, pacotes do sistema, Rust e eww/matugen compilados **não** são desfeitos. |
| `--update`, `--plan`, `--restore-changes`, … | Atualização pelo GitHub sem perder edições: ver [22-instalador.md](22-instalador.md). `--plan` e `--dry-run` não alteram nada. |
| `--components` | Lista os componentes, com ✔/✘ e os comandos que faltam. |
| `--component NOME` | Restringe `--check`/`--deps` a um componente. Repetível. |
| `-y`, `--yes` | Não pergunta (afeta só a pergunta do `rustup`, função `ask`). |
| `-h`, `--help` | Imprime as linhas 2–27 do próprio script (`usage`). |

Combinações úteis:

```bash
./install.sh --dry-run bspwm terminals     # ensaio completo
./install.sh --components                  # painel de componentes
./install.sh --component audio --deps      # instala só o que o áudio precisa
./install.sh --component rede --check      # confere só Wi-Fi/Bluetooth
./install.sh --component barra --component bloqueio --check
```

Ao terminar, o script sugere: abrir o configurador (`nori`/`serp`), escolher wallpaper (`Super+W`), `serp doctor` e escolher "bspwm" no login.

### Módulos

Sem módulo informado, `MODULES=(bspwm)`. Os nomes aceitos são exatamente `bspwm|terminals|gtk|fastfetch` (o `case` do laço de argumentos).

| Módulo | Função | O que faz |
|---|---|---|
| `bspwm` | `do_bspwm` | `do_build` (compila, links, `settings.toml`, `serp apply --no-reload`) e liga `~/.config/bspwm` ao repositório. |
| `terminals` | `do_terminals` | Acrescenta uma linha de `include`/`config-file` em `kitty.conf` e `ghostty/config`. |
| `gtk` | `do_gtk` | Links `gtk-3.0/gtk.css` e `gtk-4.0/gtk.css` → `generated/gtk.css`. |
| `fastfetch` | `do_fastfetch` | Link `fastfetch/config.jsonc` → `generated/fastfetch.jsonc`. |

## 3. Como funciona por dentro

### 3.1 Fluxo geral

```
./install.sh [opções] [módulos]
   │
   ├─ parse de argumentos ──► MODULES, ONLY (comandos do componente), flags
   ├─ detect_family ────────► FAMILY = arch | debian | fedora | unknown
   │
   ├─ --uninstall? ─► do_uninstall ─► fim
   ├─ --components? ─► list_components ─► fim
   ├─ --component? ─► [--deps: install_component_deps] ─► check_deps ─► fim
   ├─ --check? ─► check_deps ─► fim
   │
   ├─ --deps? ─► install_deps
   ├─ check_deps ── falhou? ─► "instale o que falta" (exit 1, salvo --dry-run)
   ├─ ensure_home
   └─ do_<módulo> para cada módulo ─► mensagem final
```

### 3.2 Detecção de distribuição (`detect_family`)

Lê `ID` e `ID_LIKE` de `/etc/os-release` (ou do arquivo apontado por **`NORI_OS_RELEASE`**, usado em testes) e casa com:

| `FAMILY` | IDs reconhecidos |
|---|---|
| `arch` | arch, manjaro, endeavouros, cachyos |
| `debian` | debian, ubuntu, linuxmint, pop, raspbian, kali |
| `fedora` | fedora, rhel, centos, rocky, almalinux, nobara |
| `unknown` | qualquer outro: `pkg_of` devolve `-`; `--deps` só avisa para instalar à mão |

`DISTRO_NAME` recebe o `ID` (ou `?`).

### 3.3 Tabelas centrais

- **`DEPS_TABLE`**: linhas `comando|obrigatório|pacote Arch|pacote Debian|pacote Fedora`. `-` significa "não existe nos repositórios". `pkg_of` escolhe a coluna da família.
- **`COMPONENTS`**: linhas `nome|descrição|comandos` (os comandos referem a `DEPS_TABLE`).
- **`LIBS_arch/debian/fedora`**: bibliotecas e ferramentas para **compilar** o `serp` (cairo, pango, xkbcommon, PAM, fontconfig, Python/GObject usados por `scripts/shot_overlay.py`…).
- **`EWW_LIBS_debian/fedora`**: GTK3, gdk-pixbuf e glib para compilar o eww.
- **`MIN_RUST="1.90"`** (edição 2024, ver `serp/Cargo.toml`), **`EWW_TAG="v0.5.0"`** (versão do eww para a qual a barra foi escrita).

### 3.4 `check_deps`

Para cada linha em escopo imprime ✔ ou, se faltar, `✘ obrigatório` / `! opcional` com o pacote da distro (ou "o instalador compila" quando o pacote é `-`). `cmd_ok` trata dois casos: `magick` aceita `convert` (ImageMagick 6) e `fd` aceita `fdfind` (Debian/Ubuntu). Sem `--component`, ainda confere: Rust ≥ 1.90 (`rust_ok`), `pkg-config` de `cairo`, `pangocairo`, `xkbcommon`, o cabeçalho `/usr/include/security/pam_appl.h`, presença de alguma Nerd Font (`fc-list`), aviso se o `i3lock` não for o `-color`, e aviso se o `picom` for < 12 (animações exigem ≥ 12).

Com `--component`, as checagens de Rust/bibliotecas/fonte são puladas: só vale a tabela. O código de saída é 0 enquanto não faltar **obrigatório** do escopo.

### 3.5 Instalação de dependências

| Situação | Função | Comportamento |
|---|---|---|
| `--deps` (completo), Arch | `install_deps` | `sudo pacman -S --needed --noconfirm` com os pacotes oficiais + `LIBS_arch`; depois AUR (`eww matugen i3lock-color xwinwrap gpu-screen-recorder satty` que faltarem) via `yay` ou `paru`; se não houver helper, só avisa. Se o Rust for antigo, `install_rust`. |
| `--deps`, Debian | `install_deps` | `sudo apt-get update` + `apt-get install -y` (pacotes + `LIBS_debian` + `EWW_LIBS_debian`); `symbols_font`; `install_rust`; `cargo_tool` compila `eww` e `matugen`. |
| `--deps`, Fedora | `install_deps` | `sudo dnf install -y` (pacotes + `LIBS_fedora` + `EWW_LIBS_fedora`); mesmo fluxo de Rust/cargo. O aviso lembra que o `ffmpeg` completo exige RPM Fusion. |
| `--component X --deps` | `install_component_deps` | Instala **apenas** os pacotes dos comandos do componente que faltam. Sem libs de compilação, Rust ou fontes. Itens sem pacote (`-`) só geram aviso — **não são compilados** nesse modo. No Arch, os pacotes `eww matugen i3lock-color satty xwinwrap gpu-screen-recorder` vão pelo AUR. |

**`install_rust`**: se `rust_ok` falha, pergunta (`ask`, a menos que `-y`) e roda `curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh -s -- -y --profile minimal`, depois `. ~/.cargo/env`. Recusar encerra com erro.

**`cargo_tool`**: `cargo install --locked …`, depois liga `~/.cargo/bin/<cmd>` em `~/.local/bin/<cmd>`. O eww é compilado com `--git https://github.com/elkowar/eww --tag v0.5.0 --no-default-features --features x11 eww` (só X11, sem Wayland). Falha de compilação vira aviso, não erro.

**`symbols_font`**: fora do Arch (onde `ttf-nerd-fonts-symbols-mono` está em `LIBS_arch`), baixa `NerdFontsSymbolsOnly.tar.xz` da release mais recente de `ryanoasis/nerd-fonts` para `~/.local/share/fonts/nori` e roda `fc-cache`. Em falha, orienta a instalar uma Nerd Font à mão. Isto exige internet e usa a release `latest` (não fixa versão).

### 3.6 Etapas de instalação

- **`ensure_home`**: o `serp` procura o projeto em `~/.config/bspwm-serp` (`serp/src/paths.rs::root`, mudável com `SERP_DIR`). Se o repositório estiver em outro lugar, cria o symlink `~/.config/bspwm-serp → repositório`. Se esse caminho já existir e **não** for o repositório, o script aborta com instrução (nunca sobrescreve). *Nota:* `SERP_DIR` afeta o binário `serp`, não o `NORI` do instalador, que é fixo.
- **`do_build`**: `chmod +x` em `bspwmrc`, `install.sh`, `scripts/*.sh`, `eww/scripts/*.sh`; `cargo build --release` em `serp/` (a menos que `--no-build`); links `bin/serp`, `~/.local/bin/serp`, `~/.local/bin/nori`; avisa se `~/.local/bin` não está no `PATH`; copia `settings.example.toml` → `settings.toml` se não existir; roda `bin/serp apply --no-reload` para gerar picom/eww/rofi/dunst/sxhkd etc.
- **`do_bspwm`**: após `do_build`, se `~/.config/bspwm` já aponta para `<repo>/bspwm` não faz nada; senão faz **backup** e cria o link. Avisa se não existe `/usr/share/xsessions/bspwm.desktop` (então use `startx` com `exec bspwm`).

### 3.7 Backups do instalador (`bk_dir`, `safe_link`, `append_once`)

Pasta **exclusiva por execução**, `~/.config/bspwm-serp-backup-AAAAMMDD-HHMMSS-XXXXXX` (`mktemp -d`, modo `700`: o carimbo em segundos sozinho não garante unicidade; a pasta só nasce quando algo precisa ser guardado). `safe_link` **move** (`mv`) o alvo para lá com o caminho achatado (`/` → `_`), por exemplo `_home_usuario_.config_bspwm`, e registra o movimento no diário *antes* de mover. `append_once` (kitty/ghostty): copia o arquivo (`cp -p`, preserva modo e datas), **confere a cópia com `cmp`** e só então prepara a nova versão **num arquivo temporário na mesma pasta** (cópia + a linha) e a publica com `mv` (troca atômica). Se qualquer passo falhar — cópia, conferência, gravação, registro no manifesto — o instalador **aborta e desfaz** o que já fez nesta execução. Se o arquivo é um **link simbólico** (dotfiles), a linha entra no arquivo de destino, o link continua link e a remoção restaura o destino; link quebrado é recusado. É idempotente (`grep -qxF`). Não confundir com os backups automáticos do **settings.toml** (`serp backup`, `serp/src/backup.rs`, pasta `backups/` do projeto).

## 4. Arquivos, estado e cache

| Caminho | Quem cria | Observação |
|---|---|---|
| `~/.config/bspwm-serp` | usuário ou `ensure_home` | raiz do projeto (symlink se clonado fora) |
| `~/.config/bspwm` | `do_bspwm` | symlink → `<repo>/bspwm` |
| `<repo>/serp/target/release/serp` | `cargo build` | binário |
| `<repo>/bin/serp` | `do_build` | symlink → binário |
| `~/.local/bin/serp`, `~/.local/bin/nori` | `do_build` | symlinks → `bin/serp` |
| `~/.local/bin/eww`, `~/.local/bin/matugen` | `cargo_tool` (não-Arch) | symlinks para `~/.cargo/bin` |
| `~/.local/share/fonts/nori/` | `symbols_font` | Symbols Nerd Font (não-Arch) |
| `<repo>/settings.toml` | `do_build` | cópia de `settings.example.toml` |
| `<repo>/generated/`, `picom/`, `eww/eww.yuck`, `eww/vars.scss`, `rofi/*.rasi`, `dunst/dunstrc`, `sxhkd/sxhkdrc` | `serp apply` | arquivos gerados |
| `~/.config/kitty/kitty.conf`, `~/.config/ghostty/config` | `do_terminals` | linha acrescentada |
| `~/.config/gtk-3.0/gtk.css`, `~/.config/gtk-4.0/gtk.css` | `do_gtk` | symlinks |
| `~/.config/fastfetch/config.jsonc` | `do_fastfetch` | symlink |
| `~/.config/bspwm-serp-backup-*` | `backup`/`append_once` | cópias do que existia |
| `~/.local/state/bspwm-serp`, `~/.cache/bspwm-serp` | `serp` em uso | não criados pelo instalador (ver [17-referencia-de-arquivos.md](17-referencia-de-arquivos.md)) |

Variáveis de ambiente do instalador:

| Variável | Uso |
|---|---|
| `NORI_OS_RELEASE` | arquivo no formato `os-release` lido no lugar de `/etc/os-release` (simular outra distro) |
| `NORI_FORCE_MISSING` | lista de comandos separados por espaço tratados como ausentes (`cmd_ok`); a palavra `rust` força `rust_ok` a falhar |

## 5. Componentes e dependências por distribuição

`./install.sh --components` (saída real no Arch, tudo instalado):

```
Componentes do Nori  (arch → arch)
  ✔ nucleo        serp, bspwm, sxhkd, picom, rofi, dunst e wallpaper (o mínimo ...)
  ✔ barra         barra de ilhas (eww)
  ...
```

### 5.1 Componentes (`COMPONENTS`)

| Componente | Descrição | Comandos verificados |
|---|---|---|
| `nucleo` | o mínimo: serp, bspwm, sxhkd, picom, rofi, dunst, wallpaper | bspwm sxhkd picom rofi dunst feh xrandr xprop xset setxkbmap xclip xdotool jq magick ffmpeg notify-send matugen |
| `barra` | barra de ilhas (eww) — ver [07-barra-eww.md](07-barra-eww.md) | eww jq |
| `bloqueio` | tela de bloqueio e `i3lock` de reserva — [14](14-tela-de-bloqueio.md) | xss-lock i3lock |
| `launcher` | launcher e modos extras — [15](15-notificacoes-e-launcher.md) | rofi fd qalc xdotool |
| `central` | central de controle (Super+C) — [08](08-central-de-controle.md) | nmcli bluetoothctl brightnessctl powerprofilesctl playerctl wpctl pactl dunstctl |
| `audio` | áudio, painel de mídia, equalizador — [09](09-audio-equalizador.md) | wpctl pactl pw-cli pw-dump pw-cat playerctl |
| `rede` | seletores Wi-Fi/Bluetooth — [10](10-wifi-bluetooth.md) | nmcli bluetoothctl |
| `energia` | menu de energia, perfis — [11](11-menu-de-energia.md) | powerprofilesctl |
| `notificacoes` | notificações — [15](15-notificacoes-e-launcher.md) | dunst dunstctl notify-send |
| `capturas` | captura, gravação, QR, OCR — [16](16-wallpaper-clipboard-capturas-fetch.md) | maim satty zbarimg ffmpeg gpu-screen-recorder tesseract |
| `wallpaper` | wallpapers, vídeo animado, cores do tema | feh matugen mpv xwinwrap ffmpeg |
| `noturno` | modo noturno — [13](13-perfis-horario-noturno.md) | redshift |
| `fetch` | `nori fetch` e fastfetch | fastfetch |

### 5.2 Pacotes por distribuição (`DEPS_TABLE`)

`obr.` = 1 se a linha é obrigatória (`✘` em `--check`), 0 se opcional (`!`). `—` = sem pacote nos repositórios (o instalador completo compila, ou é preciso instalar à mão). **Debian/Fedora: nunca testado.**

| Comando | obr. | Arch | Debian/Ubuntu | Fedora | Componentes |
|---|---|---|---|---|---|
| bspwm | 1 | bspwm | bspwm | bspwm | nucleo |
| sxhkd | 1 | sxhkd | sxhkd | sxhkd | nucleo |
| picom | 1 | picom | picom | picom | nucleo |
| eww | 1 | eww (AUR) | — (cargo) | — (cargo) | barra |
| rofi | 1 | rofi | rofi | rofi | nucleo, launcher |
| dunst | 1 | dunst | dunst | dunst | nucleo, notificacoes |
| feh | 1 | feh | feh | feh | nucleo, wallpaper |
| xrandr | 1 | xorg-xrandr | x11-xserver-utils | xrandr | nucleo |
| xprop | 1 | xorg-xprop | x11-utils | xprop | nucleo |
| xset | 1 | xorg-xset | x11-xserver-utils | xset | nucleo |
| setxkbmap | 1 | xorg-setxkbmap | x11-xkb-utils | setxkbmap | nucleo |
| xclip | 1 | xclip | xclip | xclip | nucleo |
| xdotool | 1 | xdotool | xdotool | xdotool | nucleo, launcher |
| jq | 1 | jq | jq | jq | nucleo, barra |
| magick | 1 | imagemagick | imagemagick | ImageMagick | nucleo |
| ffmpeg | 1 | ffmpeg | ffmpeg | ffmpeg-free | nucleo, capturas, wallpaper |
| notify-send | 1 | libnotify | libnotify-bin | libnotify | nucleo, notificacoes |
| xss-lock | 1 | xss-lock | xss-lock | xss-lock | bloqueio |
| i3lock | 1 | i3lock-color (AUR) | i3lock | i3lock | bloqueio |
| matugen | 0 | matugen (AUR) | — (cargo) | — (cargo) | nucleo, wallpaper |
| redshift | 0 | redshift | redshift | redshift | noturno |
| maim | 0 | maim | maim | maim | capturas |
| satty | 0 | satty (AUR) | — | — | capturas |
| zbarimg | 0 | zbar | zbar-tools | zbar | capturas |
| playerctl | 0 | playerctl | playerctl | playerctl | central, audio |
| wpctl | 0 | wireplumber | wireplumber | wireplumber | central, audio |
| pactl | 0 | libpulse | pulseaudio-utils | pulseaudio-utils | central, audio |
| pw-cli / pw-dump / pw-cat | 0 | pipewire | pipewire-bin | pipewire-utils | audio |
| nmcli | 0 | networkmanager | network-manager | NetworkManager | central, rede |
| bluetoothctl | 0 | bluez-utils | bluez | bluez | central, rede |
| powerprofilesctl | 0 | power-profiles-daemon | power-profiles-daemon | power-profiles-daemon | central, energia |
| dunstctl | 0 | dunst | dunst | dunst | central, notificacoes |
| fd | 0 | fd | fd-find | fd-find | launcher |
| tesseract | 0 | tesseract | tesseract-ocr | tesseract | capturas |
| fastfetch | 0 | fastfetch | fastfetch | fastfetch | fetch |
| brightnessctl | 0 | brightnessctl | brightnessctl | brightnessctl | central |
| qalc | 0 | libqalculate | qalc | libqalculate | launcher |
| mpv | 0 | mpv | mpv | mpv | wallpaper |
| xwinwrap | 0 | xwinwrap (AUR) | — | — | wallpaper |
| gpu-screen-recorder | 0 | gpu-screen-recorder (AUR) | — | — | capturas |

Observações:

- No Arch, o script trata como AUR exatamente: `eww matugen i3lock-color satty xwinwrap gpu-screen-recorder`.
- `matugen` é opcional na tabela (`0`), embora conste no componente `nucleo` e seja a fonte das cores do tema.
- Bibliotecas de compilação: ver `LIBS_*` em §3.3 (Arch: `rust cairo pango libxkbcommon pam fontconfig base-devel python python-gobject` + fontes).
- Nem todo programa que o Nori **chama** está na tabela (p. ex. `polkit-gnome` e `nm-applet`, iniciados pelo `bspwmrc`; ver [06-sessao-bspwm.md](06-sessao-bspwm.md)). `serp doctor` confere mais itens (`serp/src/doctor.rs`).

## 6. O que cada módulo altera e como reverter

| Módulo | Altera | Reverter à mão |
|---|---|---|
| `bspwm` | links `bin/serp`, `~/.local/bin/{serp,nori}`, `~/.config/bspwm`; cria `settings.toml`; gera arquivos | `./install.sh --uninstall`; o `bspwm` anterior fica em `~/.config/bspwm-serp-backup-*/…_bspwm` (o `--uninstall` informa o mais recente): `mv` de volta para `~/.config/bspwm` |
| `terminals` | acrescenta `include <repo>/generated/kitty-colors.conf` e `config-file = <repo>/generated/ghostty-colors` | `./install.sh --uninstall` tira exatamente essas linhas (e o arquivo, se foi o instalador que o criou) |
| `gtk` | `gtk.css` (3.0 e 4.0) viram links; o arquivo antigo vai para o backup | `./install.sh --uninstall` remove o link e devolve o arquivo original do backup (se você trocou o link depois, ele é preservado) |
| `fastfetch` | `config.jsonc` vira link; antigo vai para o backup | idem. **O `--uninstall` NÃO faz isto.** |
| `--deps` | pacotes do sistema, `rustup`/`~/.cargo`, eww/matugen em `~/.cargo/bin`, fonte em `~/.local/share/fonts/nori` | desinstale pelo gerenciador; `rustup self uninstall`; apague a pasta de fontes e rode `fc-cache -f` |

### `--uninstall`

`do_uninstall` lê o manifesto do fim para o começo e desfaz **só o que o Nori criou**:

- **links** (`~/.local/bin/{serp,nori}`, `~/.config/bspwm`, `gtk.css`, `config.jsonc` do fastfetch e `~/.config/bspwm-serp` quando o repositório está fora do padrão): remove o link **se ainda aponta para o mesmo destino** e devolve o original do backup; link trocado por você é preservado. Um link que **já existia igual** antes da instalação é registrado como `kept` e **nunca** é removido (nem depois de duas instalações e duas remoções);
- **linhas** (kitty/ghostty): devolve os mesmos bytes do arquivo original (com ou sem quebra de linha final, CRLF…). Se você editou o arquivo depois, tira só o trecho comprovado; se há mais de uma cópia da linha e não dá para saber qual é a do Nori, **preserva o arquivo** e pede revisão manual;
- o arquivo que o instalador criou some (e a pasta, se foi ele quem a criou) quando fica só com o trecho dele.

**Não** remove: `bin/serp`, `settings.toml`, `generated/`, os backups, **pacotes do sistema** (pacman/apt/dnf), Rust/rustup, eww e matugen compilados pelo cargo nem a fonte em `~/.local/share/fonts/nori`: o instalador não consegue reverter isso com segurança (veja a tabela acima). Depois de uma remoção o manifesto é arquivado (`install.manifest.removido-XXXXXX`) e uma segunda remoção não faz nada. Sem manifesto e sem arquivo arquivado (instalação **antiga**), remove apenas links que apontam para este projeto. Funciona com `--dry-run`.

## 7. Como adicionar/alterar uma dependência ou componente

**Adicionar uma dependência a um componente existente**

1. Em `DEPS_TABLE` acrescente `"comando|obrigatório|pacote_arch|pacote_debian|pacote_fedora"` (use `-` onde não houver pacote). O primeiro campo é o **nome do executável** testado por `command -v`, não o do pacote.
2. Se for obrigatório (`1`), saiba que `./install.sh` (completo) **aborta** sem ele; use `0` para recursos opcionais.
3. Em `COMPONENTS`, acrescente o comando à terceira coluna do componente (separado por espaço).
4. Se o pacote for do AUR, inclua o nome nas **duas** listas de AUR: o `case` em `install_component_deps` (`eww|matugen|i3lock-color|…`) e o `grep -vx` + o `for p in …` em `install_deps` (Arch).
5. Se o executável tem nome diferente por distro (como `fd`/`fdfind`), trate-o em `cmd_ok`.
6. Confira: `./install.sh --components`, `./install.sh --component NOME --check` e `NORI_FORCE_MISSING="comando" ./install.sh --component NOME --check` (deve mostrar o aviso). Se `serp doctor` deve conferir o novo comando, edite a lista em `serp/src/doctor.rs` (veja [04-desenvolvimento.md](04-desenvolvimento.md)).

**Novo componente**: acrescente uma linha `"nome|descrição|cmds"` em `COMPONENTS`; o nome passa a ser aceito por `--component` automaticamente (`component_cmds`). Atualize o comentário do cabeçalho ("Componentes (--component): …") — o `--help` imprime esse cabeçalho — e a tabela de §5.1.

**Nova distribuição**: ajuste o `case` de `detect_family`, adicione coluna/ramo em `pkg_of`, `install_deps`, `install_component_deps` e a variável `LIBS_<família>`.

**Novo módulo** (`./install.sh nome`): crie `do_nome()`, inclua `nome` no `case` do laço de argumentos (`bspwm|terminals|gtk|fastfetch)`) e documente o que reverter; lembre-se de usar `backup`/`append_once` e `run` (para respeitar `--dry-run`).

## 8. Instalar à mão, sem o script

Exemplo no Arch (os mesmos passos que o script faz):

```bash
# 1. dependências
sudo pacman -S --needed bspwm sxhkd picom rofi dunst feh xorg-xrandr xorg-xprop xorg-xset \
  xorg-setxkbmap xclip xdotool jq imagemagick ffmpeg libnotify xss-lock \
  rust cairo pango libxkbcommon pam fontconfig base-devel python python-gobject \
  ttf-jetbrains-mono-nerd ttf-nerd-fonts-symbols-mono
yay -S eww matugen i3lock-color            # AUR (satty, xwinwrap, gpu-screen-recorder são opcionais)

# 2. projeto em ~/.config/bspwm-serp (ou ln -s do clone para lá)
cd ~/.config/bspwm-serp
chmod +x bspwm/bspwmrc install.sh scripts/*.sh eww/scripts/*.sh

# 3. compilar e criar os comandos
( cd serp && cargo build --release )
mkdir -p bin ~/.local/bin
ln -sf "$PWD/serp/target/release/serp" bin/serp
ln -sf "$PWD/bin/serp" ~/.local/bin/serp
ln -sf "$PWD/bin/serp" ~/.local/bin/nori

# 4. configuração e arquivos gerados
cp -n settings.example.toml settings.toml
bin/serp apply --no-reload

# 5. sessão
mv ~/.config/bspwm ~/.config/bspwm.antigo 2>/dev/null
ln -s ~/.config/bspwm-serp/bspwm ~/.config/bspwm
```

Em Debian/Fedora (não testado), instale os pacotes da §5.2 e as `LIBS_*`, instale Rust ≥ 1.90 (rustup) e compile o eww e o matugen:

```bash
cargo install --locked --git https://github.com/elkowar/eww --tag v0.5.0 \
  --no-default-features --features x11 eww
cargo install --locked matugen
ln -sf ~/.cargo/bin/eww ~/.cargo/bin/matugen ~/.local/bin/ 
```

Opcionais manuais: `echo 'include ~/.config/bspwm-serp/generated/kitty-colors.conf' >> ~/.config/kitty/kitty.conf`; `echo 'config-file = ~/.config/bspwm-serp/generated/ghostty-colors' >> ~/.config/ghostty/config` (o script grava o caminho absoluto do repositório; confira se o seu terminal aceita `~`); links de `gtk.css` e `fastfetch.jsonc` como na §6.

## 9. Solução de problemas

| Sintoma | Causa provável | O que fazer |
|---|---|---|
| `✘ eww (obrigatório · não está nos repositórios…)` | eww não existe em apt/dnf; no Arch é AUR | `./install.sh --deps` (compila no Debian/Fedora; AUR com `yay`/`paru` no Arch) |
| `rust ≥ 1.90 … antigo demais` | pacote da distro antigo | `./install.sh --deps` oferece o rustup; ou `rustup update` |
| `lib cairo/pangocairo/xkbcommon` ✘ | cabeçalhos `-dev` ausentes | `./install.sh --deps` (instala `LIBS_*`) |
| `libpam (cabeçalhos)` ✘ | `libpam0g-dev`/`pam-devel`/`pam` ausente | instalar o pacote; o teste olha `/usr/include/security/pam_appl.h` |
| `cargo não encontrado` ao instalar | PATH sem `~/.cargo/bin` | `. ~/.cargo/env` e repita |
| `~/.config/bspwm-serp já existe e não é este repositório` | pasta ocupada | mova-a (`mv … .antigo`) ou clone direto lá |
| `~/.local/bin não está no seu PATH` | aviso do `do_build` | `export PATH="$HOME/.local/bin:$PATH"` no shell |
| Sessão "bspwm" não aparece no login | falta `/usr/share/xsessions/bspwm.desktop` | reinstale o pacote `bspwm` ou use `startx` com `exec bspwm` no `~/.xinitrc` |
| `picom N é antigo` | picom < 12 | animações precisam do ≥ 12; compile `yshui/picom` |
| `i3lock simples` | não é o `-color` | o bloqueio do Nori usa tela própria; o i3lock é só plano B |
| Ícones quebrados na barra | sem Nerd Font | `--deps` baixa a Symbols Nerd Font (não-Arch); no Arch, os pacotes `ttf-*` de `LIBS_arch` |
| `o apt/dnf reclamou de algum pacote` | nome mudou na sua versão | veja a mensagem e ajuste `DEPS_TABLE`; lembre que esses ramos nunca foram testados |
| `--component X --deps` não instalou eww/matugen | nesse modo itens sem pacote só geram aviso | rode `./install.sh --deps` (completo) ou compile à mão (§8) |
| Quero ver tudo sem alterar nada | — | `./install.sh --dry-run …` (nota: o `ask` do rustup ainda pergunta, use `-y`) |

## 10. Testes e desenvolvimento

Suítes automatizadas (todas num HOME descartável, sem DISPLAY/D-Bus, com `cp`, `cargo`, `serp` e `git` de mentira onde preciso e um "GitHub" local; rodam no CI):

| Suíte | O que cobre |
|---|---|
| `tests/installer.sh` | 8 cenários: duas instalações, duas remoções, dois ciclos, arquivo/link preexistente, link trocado depois, falha no meio, `--dry-run` |
| `tests/installer_regressoes.sh` | falha de backup (todas as cópias; a segunda cópia; link simbólico e link quebrado), link da raiz fora do diretório padrão, propriedade dos links, remoção byte a byte do kitty/ghostty (LF, sem LF, CRLF, edições posteriores, duplicadas, ambíguas), backup exclusivo, trava, diário de uma execução morta |
| `tests/update.sh` | relatório, conflito, backup, módulo novo, restauração, commits locais, menu por teclas |
| `tests/update_regressoes.sh` | divergência sem perder edições (HEAD, índice, árvore, binário, deleção, link, colisões), código de saída e recompilação, restauração de binários, renomeações e nomes difíceis, `--plan`/`--dry-run`, referência em cache, estado que muda, menu |
| `tests/deps_catalog.sh` | todo comando de componente tem pacote |

`tests/regr_lib.sh` reúne as funções comuns; `NORI_SRC=/outra/árvore tests/…_regressoes.sh` testa outra revisão (por exemplo um `git archive` antigo, para provar que o teste falha nela). Para testar mudanças à mão sem arriscar o sistema:

```bash
bash -n install.sh                                          # sintaxe
./install.sh --components                                   # lista
./install.sh --check --component nucleo                     # só leitura
NORI_FORCE_MISSING="eww matugen" ./install.sh --component barra --check   # simula falta
printf 'ID=debian\n' > /tmp/os-debian
NORI_OS_RELEASE=/tmp/os-debian ./install.sh --components    # simula Debian (só a detecção e os nomes)
./install.sh --dry-run --no-build bspwm terminals gtk fastfetch            # ensaio dos módulos
```

`NORI_OS_RELEASE` + `--check`/`--components` exercitam a leitura das colunas Debian/Fedora, mas **não** validam que os pacotes existam. A única validação real é rodar numa VM/contêiner da distro (não feita até aqui). Para o binário `serp`: `cd serp && cargo test` (ver [04-desenvolvimento.md](04-desenvolvimento.md)).

## Veja também

- [01-arquitetura.md](01-arquitetura.md) — visão geral do projeto
- [02-serp-cli.md](02-serp-cli.md) — comandos do `serp` (inclui `doctor`, `apply`)
- [03-configuracao.md](03-configuracao.md) — `settings.toml`
- [04-desenvolvimento.md](04-desenvolvimento.md) — compilar e testar o `serp`
- [06-sessao-bspwm.md](06-sessao-bspwm.md) — o que roda no login
- [07-barra-eww.md](07-barra-eww.md) — barra e compilação do eww
- [17-referencia-de-arquivos.md](17-referencia-de-arquivos.md) · [18-solucao-de-problemas.md](18-solucao-de-problemas.md)


## Instalação reversível (manifesto)

O instalador registra tudo em `~/.local/state/bspwm-serp/install.manifest`. **Formato 2** (cabeçalho `# nori-manifest v2`; campos em base64, para caminhos com espaço, tabulação ou quebra de linha): `link2` (caminho, destino, backup, `created` ou `kept`) e `line2` (arquivo, o trecho **exato** acrescentado com o separador, deslocamento, sha256 do arquivo antes, se faltava LF final, se o arquivo/pasta era novo, backup). Os registros do formato 1 (`link`, `line`, `module`, em texto puro) continuam sendo lidos. Cada execução que escreve:

- toma uma **trava** (`~/.local/state/bspwm-serp/install.lock`, com o PID): uma por vez; trava de processo morto é descartada; o filho do próprio instalador (módulo novo na atualização) herda a do pai;
- grava um **diário** em disco (`install.journal.<pid>`) *antes* de cada mudança; se a execução morrer (SIGKILL, queda de energia), a próxima desfaz o que ficou, conferindo o estado antes de cada passo;
- usa uma pasta de backup **exclusiva** (modo 700).

Regras de propriedade e remoção:

- **Links** (`~/.local/bin/{serp,nori}`, `~/.config/bspwm`, `gtk.css`, `fastfetch`): se já existe algo no caminho (arquivo, pasta, link de outro programa, link quebrado), o original vai para `~/.config/bspwm-serp-backup-<data>/` **antes** de o link ser criado. O primeiro backup nunca é sobrescrito ao reinstalar.
- **Linhas** acrescentadas (Kitty, Ghostty): registradas; se o instalador criou o arquivo, ele some na remoção quando fica vazio.
- **Falha no meio**: as mudanças daquela execução são desfeitas (rollback) e o instalador diz isso.
- **`--uninstall`**: só remove o que o manifesto prova ser do Nori. Um link que você trocou depois, ou um arquivo editado, é **preservado** e listado. Sem manifesto (instalação antiga), remove apenas links que apontam para este projeto.
- **`--dry-run` e `--check`** não criam arquivos nem instalam pacotes.
- Requisitos de compilação verificados antes do build: **Rust ≥ 1.90** e **Chafa ≥ 1.8** (`libchafa-dev` no Debian/Ubuntu, `chafa-devel` no Fedora, `chafa` no Arch), usados pelas prévias de imagem da TUI.

Testes: veja a tabela da seção 10 (`tests/installer.sh`, `tests/installer_regressoes.sh`, `tests/update.sh`, `tests/update_regressoes.sh`, `tests/deps_catalog.sh`).
