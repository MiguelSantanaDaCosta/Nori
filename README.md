<div align="center">

# Nori

**Um rice de bspwm que se pinta com o seu wallpaper — e um configurador que controla tudo.**

Barra em ilhas, animações no estilo Hyprland, tela de bloqueio com uma iguana albina, seletor de wallpapers com comandos,
histórico do clipboard e muito mais. Tudo gerado a partir de **um único arquivo** (`settings.toml`) pelo `serp`/`nori`, escrito em Rust.

![Nori](docs/screenshots/desktop.jpg)

</div>

> **Nori** é o nome do projeto e da mascote: uma iguana albina em tons pastel que passeia pela tela de bloqueio e espia o
> campo de senha quando você digita. O comando do configurador se chama `serp` (e também `nori`, que é só outro nome para
> o mesmo programa).

<!--
VÍDEO DE DEMONSTRAÇÃO
Quando o vídeo estiver pronto: envie o arquivo arrastando-o para a caixa de edição de qualquer issue/PR do GitHub
(ele gera uma URL https://github.com/user-attachments/...) e cole a URL numa linha sozinha aqui, no lugar deste comentário.
O GitHub passa a exibir o player direto no README.
-->

## Sumário

[Destaques](#destaques) · [Capturas de tela](#capturas-de-tela) · [Instalação](#instalação) · [Primeiros passos](#primeiros-passos) ·
[Como usar o serp/nori](#como-usar-o-serpnori) · [Atalhos](#atalhos-principais) · [Recursos em detalhe](#recursos-em-detalhe) ·
[Documentação](#documentação) · [Solução de problemas](#solução-de-problemas) · [Estrutura](#estrutura-do-projeto) · [Créditos](#créditos)

## Destaques

- **Cores do wallpaper em tudo** (matugen): barra, bordas, notificações, launcher, terminais (kitty/ghostty), GTK/Qt, nvim e VS Code.
  Trocar o wallpaper **dissolve** a imagem e as cores mudam junto. **Tema por horário**: claro de dia, escuro à noite, com
  wallpaper e luz noturna de cada período.
- **Central de controle (`Super+C`)**: a Nori, mídia com capa, Wi-Fi, Bluetooth, não perturbe, caffeine, luz noturna, perfil de
  energia, volume, brilho, volume por aplicativo e as notificações recentes.
- **Player + equalizador de 10 bandas de verdade** (clique no título da faixa na barra): capa, progresso com busca, controles e um
  EQ do PipeWire com espectro ao vivo e predefinições.
- **Seletores de Wi-Fi e Bluetooth** (clique nos ícones da barra): conecte, pareie, esqueça e ligue/desligue sem sair da tela.
- **Menu de energia (`Super+Shift+E`)** com a Nori e confirmação nas ações destrutivas; **visão geral dos workspaces
  (`Super+Ctrl+Tab`)** com miniaturas e arrastar-e-soltar; **Alt+Tab com prévias** das janelas.
- **Tela de bloqueio própria**, toda em Rust, com a iguana Nori (ela dorme quando você some e fica brava com senha errada), chips de
  mídia e de notificações (só o número) e fade suave.
- **Notificações com a Nori**: fundo tingido pelas cores do wallpaper, avatar com humor por urgência, 10 posições à escolha e
  estilos prontos; **launcher** temático com 7 estilos (nori, minimalista, compacto, clássico, spotlight, grade, vidro).
- **Perfis de desempenho (`Super+Ctrl+P`)**: estiloso, rápido, bateria (automático ao tirar o carregador) e apresentação.
- **Seletor de wallpapers (`Super+W`)** em grade, com busca, comandos (`:setfolder`, `:random`…), favoritos, playlist e vídeos/GIFs
  como wallpaper animado; **histórico do clipboard (`Super+V`)** com fixados, imagens e busca; **OCR** na captura de tela.
- **`nori fetch`**: informações do sistema com o **logo do Arch girando em 3D**, só com letras e algarismos, nas cores do tema.
- **Animações do picom** (curvas de Bézier, abrir/fechar/mover, deslize de workspace, tela cheia estilo Hyprland) e **barra em
  ilhas** (eww) com 6 estilos prontos que some em tela cheia.
- **Um configurador para tudo**: TUI com abas agrupadas, busca global (`/`) e interruptores, CLI (`serp set bar.position top`),
  presets, perfis completos, backups automáticos e recuperação se o `settings.toml` quebrar.

## Capturas de tela

| Central de controle (`Super+C`) | Player e equalizador |
|:--:|:--:|
| ![Central de controle](docs/screenshots/control-center.jpg) | ![Player e equalizador](docs/screenshots/media-eq.jpg) |
| **Menu de energia** | **Wi-Fi** |
| ![Energia](docs/screenshots/power.jpg) | ![Wi-Fi](docs/screenshots/wifi.jpg) |

| Visão geral dos workspaces (`Super+Ctrl+Tab`) |
|:--:|
| ![Visão geral](docs/screenshots/overview.jpg) |

| Alt+Tab com prévias |
|:--:|
| ![Alt+Tab](docs/screenshots/switcher.jpg) |

| Tela de bloqueio (digitando) | A Nori dorme | A Nori brava |
|:--:|:--:|:--:|
| ![Bloqueio](docs/screenshots/lock-typing.jpg) | ![Dormindo](docs/screenshots/lock-sleep.jpg) | ![Brava](docs/screenshots/lock-angry.jpg) |

| Notificações | Seletor de wallpapers (`Super+W`) | Clipboard (`Super+V`) |
|:--:|:--:|:--:|
| ![Notificações](docs/screenshots/notifications.jpg) | ![Wallpapers](docs/screenshots/picker.jpg) | ![Clipboard](docs/screenshots/clip.jpg) |

**Launcher — sete estilos prontos** (`serp set launcher.preset NOME`)

| nori (padrão) | minimalista | compacto |
|:--:|:--:|:--:|
| ![nori](docs/screenshots/launcher-nori.jpg) | ![minimalista](docs/screenshots/launcher-minimalista.jpg) | ![compacto](docs/screenshots/launcher-compacto.jpg) |
| **clássico** | **spotlight** | **grade** |
| ![classico](docs/screenshots/launcher-classico.jpg) | ![spotlight](docs/screenshots/launcher-spotlight.jpg) | ![grade](docs/screenshots/launcher-grade.jpg) |

**`nori fetch` — o logo gira, feito de letras e números, nas cores do tema**

![nori fetch](docs/screenshots/fetch.gif)

**O configurador (`serp` / `nori`)** — abas agrupadas, busca global com `/` e interruptores

![Configurador](docs/screenshots/tui-barra.jpg)
![Busca no configurador](docs/screenshots/tui-busca.jpg)

> As capturas dos painéis usam o modo de demonstração (`NORI_DEMO=1`): redes, dispositivos e músicas são de exemplo.

## Instalação

### 1. Distribuições

| Distribuição | Suporte | Observações |
|---|---|---|
| **Arch** e derivadas (Manjaro, EndeavourOS, CachyOS) | ✅ testado | `eww`, `matugen` e `i3lock-color` vêm do AUR (o instalador usa `yay`/`paru`) |
| **Debian / Ubuntu / Mint / Pop!_OS** | ⚠️ suportado, sem testes | `eww` e `matugen` são compilados com cargo; o Rust vem do rustup (o do apt é antigo); `picom` ≥ 12 só no Debian 13+/Ubuntu 25.04+ |
| **Fedora** (e derivadas) | ⚠️ suportado, sem testes | `eww` e `matugen` compilados; o `ffmpeg` completo exige o RPM Fusion |
| Outras (openSUSE, Void, Gentoo…) | manual | `./install.sh --check` lista o que falta; o resto do instalador funciona |

O Nori foi desenvolvido e testado no Arch. Nas outras distribuições o instalador segue a mesma lógica, mas se algum nome de pacote
mudou na sua versão, ele avisa e você instala à mão — e **abra uma issue**, por favor.

### 2. Requisitos

**Obrigatórios:** `bspwm sxhkd picom eww rofi dunst feh xrandr xprop xset setxkbmap xclip xdotool jq imagemagick ffmpeg
notify-send xss-lock i3lock`, **Rust ≥ 1.90** (`cargo`), as bibliotecas `cairo pango libxkbcommon pam chafa` (com cabeçalhos de
desenvolvimento) e uma **Nerd Font**.

**Opcionais:** `matugen` (cores do wallpaper — sem ele o Nori usa temas fixos), `redshift`, `maim satty zbar gpu-screen-recorder`
(capturas), `playerctl brightnessctl` (volume: `wpctl` do PipeWire ou `pactl`), `qalc` (calculadora), `mpv xwinwrap` (wallpaper animado), `docker`/`podman`, `udisks2`.

Detalhes que dependem da distribuição, todos tratados sozinhos:
- **picom ≥ 12** liga as animações; o fork `picom-ftlabs` e versões antigas funcionam com opções mais simples.
- **i3lock simples** (Debian/Fedora) serve: a tela de bloqueio do Nori é própria, o i3lock só é o plano B (visual básico).
- **ImageMagick 6** (`convert`, no Debian/Ubuntu antigos) é aceito no lugar do `magick`.

### 3. Instalar

```bash
git clone https://github.com/MiguelSantanaDaCosta/Nori.git ~/.config/bspwm-serp
cd ~/.config/bspwm-serp
./install.sh --check       # opcional: só mostra o que falta (não altera nada)
./install.sh --deps        # instala as dependências (pergunta antes de usar sudo/rustup)
./install.sh               # compila, gera as configs e liga o bspwm
```

> O Nori procura os arquivos em `~/.config/bspwm-serp`. Se você clonar em outro lugar, o instalador cria o link sozinho.

O `install.sh` aceita:

| Opção | O que faz |
|---|---|
| `--check` | só confere o que está instalado e o que falta, com o nome do pacote da **sua** distribuição |
| `--deps` | instala as dependências: pacman (+AUR) no Arch, apt no Debian/Ubuntu, dnf no Fedora; compila `eww` e `matugen` com cargo quando não há pacote; instala o Rust pelo rustup se faltar; baixa a Symbols Nerd Font |
| `--dry-run` | mostra o que faria, sem alterar nada (combine com `--deps` para ver os comandos) |
| `--no-build` | não compila (usa o `bin/serp` existente) |
| `--uninstall` | remove os links criados (configs e backups ficam) |
| `--components` | lista cada parte do Nori e o que ela precisa, com o estado de cada dependência |
| `--component NOME` | restringe `--check`/`--deps` a UM componente (repita para vários): `./install.sh --component audio --deps` |
| `-y` | não pergunta nada |
| módulos `bspwm` `terminals` `gtk` `fastfetch` | `terminals` inclui o tema no kitty/ghostty; `gtk` liga o `gtk.css` gerado; `fastfetch` usa a configuração do Nori (com backup) |

Ele nunca apaga nada seu: o que já existe vai para `~/.config/bspwm-serp-backup-<data>`.
Escolha **bspwm** na tela de login (ou `exec bspwm` no `~/.xinitrc`).

### 4. Atualizar

```bash
cd ~/.config/bspwm-serp && git pull && ./install.sh   # recompila e reaplica
```

## Primeiros passos

1. Entre no bspwm. A barra, o launcher (`Alt+Espaço`) e os atalhos já funcionam.
2. Aperte **`Super+W`** e escolha um wallpaper: as cores do sistema inteiro acompanham a imagem.
3. Abra o configurador: **`Super+,`** (janela flutuante) ou `nori` num terminal. Navegue com as setas, `Enter` edita, **`s` salva e aplica**.
4. Rode `serp doctor` para ver se falta alguma dependência ou se algum processo caiu.

Seu `settings.toml` é pessoal e fica fora do git; o `settings.example.toml` mostra o formato.

## Como usar o serp/nori

`serp` e `nori` são o mesmo programa. Sem argumentos ele abre a **TUI**; com argumentos, é uma **CLI**.

### A TUI

As seções ficam **agrupadas na barra lateral** (Aparência · Desktop · Sistema · Gerenciar), cada uma com seu ícone, e a Nori no
topo reage ao que você faz (dorme se você some, fica brava num erro). Os valores aparecem como **interruptores** (`━━● ligado`).

| Tecla | Ação |
|---|---|
| `j` `k` / `↓` `↑` | desce / sobe (seções na lateral, campos na lista) |
| `h` `l` / `←` `→` | muda o valor do campo; na lateral, `l` entra nos campos |
| `Esc` | dos campos volta para a lateral; na lateral, sai |
| `5j`, `12G`, `gg`, `G`, `Ctrl+d/u` | contagens e saltos, como no vim |
| `H` `L` / `gt` `gT` / `Tab` | seção anterior / seguinte |
| `Espaço` | liga/desliga um interruptor |
| `Enter` | editar / abrir seletor (fonte, tema, wallpaper, ícone…) |
| `/` | **buscar** qualquer configuração e ir até ela |
| `:` | linha de comando: `:w` `:q` `:wq` `:set chave valor` `:get chave` `:tab nome` |
| `r` | voltar a opção ao padrão |
| `p` | liga/desliga a prévia |
| `s` | **salvar e aplicar** |
| `q` | sair |

O **mouse** também funciona: clique nas seções e nos campos, nas setas `◀ ▶` e nos interruptores; duplo clique edita; a roda rola.

**tmux:** `nori tmux install` acrescenta uma linha no fim do seu `tmux.conf` (com backup; `nori tmux restore` desfaz). Veja `docs/manual/19-tmux.md`.

**Instalar/atualizar:** `./install.sh` abre um menu de texto (instalar, atualizar sem perder as suas edições, reinstalar, dependências, remover). Veja `docs/manual/22-instalador.md`. **Colaborar:** `CONTRIBUTING.md`.

**Sons:** `nori` → *Sons* liga sons de notificação, bloqueio, launcher, captura e mais (tudo desligado por padrão; adicione os seus com `serp sound add`). Veja `docs/manual/21-sons.md`.

Manual completo da TUI: [docs/manual/02b-serp-tui.md](docs/manual/02b-serp-tui.md).

### Comandos mais úteis

```bash
serp                                # abre a TUI
serp apply                          # regenera tudo e recarrega o que estiver rodando
serp get bar.opacity                # lê uma opção
serp set bar.position top           # altera uma opção (e aplica)

serp wallpaper set ~/Pictures/x.png # define o wallpaper (dissolve + cores novas)
serp wallpaper random               # sorteia um da pasta
serp picker                         # o seletor (o mesmo do Super+W)
serp theme list | set nord          # temas fixos (desliga o matugen)
serp theme mode dark|light|toggle   # claro/escuro em tudo (GTK, Qt, nvim, VS Code…)

serp motion preset suave            # nenhuma | sutil | suave | elastica | rapida | hyprland
serp motion toggle                  # liga/desliga todas as animações
serp preset list | load NOME | save NOME [--all]   # presets de visual e perfis completos
serp keys list | set ID "super + Return" | reset ID

serp fetch [--once]                 # informações do sistema com o logo girando (--once: um quadro, bom para o .zshrc)
serp lock                           # bloqueia a tela
serp clip pick | list | clear       # histórico do clipboard
serp dnd toggle | caffeine toggle   # não incomodar / impedir bloqueio e suspensão
serp display list|mirror|extend|external|internal      # monitores e projetor
serp night toggle                   # modo noturno
serp backup list | restore          # backups automáticos das configurações
serp export | import ARQUIVO        # leva (ou traz) as suas configurações
serp doctor [--perf]                # diagnóstico
```

`serp --help` lista tudo; `SERP_NO_RELOAD=1` impede qualquer reload de processos (para scripts e testes).

### Presets, perfis e ganchos

- **Presets** guardam só o *visual*; **perfis** (`serp preset save NOME --all`) guardam *todas* as configurações, incluindo atalhos.
- **Ganchos** (`hooks/`): scripts seus que rodam em eventos (`apply`, `screenshot`, `recording-start`, `recording-stop`).
- **Backups** automáticos antes de mudanças grandes; `serp backup restore` volta a qualquer um.

## Atalhos principais

`Super` é a tecla do Windows. Tudo pode ser trocado em **Atalhos** na TUI (`serp keys`).

| Atalho | Ação |
|---|---|
| `Super+T` / `Super+B` / `Super+E` | terminal / navegador / arquivos |
| `Alt+Espaço` | launcher (`Ctrl+Tab` dentro dele: calculadora) |
| **`Super+W`** | **seletor de wallpapers** |
| **`Super+V`** | **histórico do clipboard** |
| **`Super+C`** | **central de controle** |
| `Alt+Tab` / `Alt+Shift+Tab` | alternar janelas com prévias |
| `Super+\`` | terminal suspenso (Quake) |
| `Super+O` / `Super+.` / `Super+/` | launcher: janelas / emoji / busca na web |
| `Super+Shift+O` / `Super+Ctrl+S` | launcher: arquivos / servidores SSH |
| `Super+,` | configurações (serp) em janela flutuante |
| `Super+L` | bloquear a tela |
| `Super+Shift+E` | menu de energia |
| `Super+Q` / `Super+Shift+Q` | fechar / matar a janela |
| `Super+F` / `Super+G` / `Super+M` | tela cheia / flutuante / monocle |
| `Super+←↓↑→` | foco · `+Shift` move · `+Ctrl` redimensiona |
| `Super+1…0` / `Super+Shift+1…0` | ir para / enviar a janela ao workspace |
| `Super+roda do mouse` | workspace anterior/próximo (`+Shift` leva a janela) |
| `Super+Ctrl+T` | tema claro/escuro |
| `Super+Ctrl+A` | liga/desliga todas as animações |
| `Super+N` | modo noturno |
| `Super+Shift+N` / `Super+Ctrl+N` | não incomodar / histórico de notificações |
| `Super+Ctrl+C` | caffeine (impede bloqueio e suspensão) |
| `Super+=` | calculadora |
| `Super+Shift+S` / `Print` | captura de tela (área, foto/vídeo/editor/QR) |
| `Super+Shift+P` | menu de projetor |
| `Super+Shift+R` | recarregar barra e atalhos |
| `Super+Shift+Ctrl+Esc` | sair do bspwm |

## Recursos em detalhe

### Tema pelo wallpaper

O matugen extrai a paleta da imagem e o Nori a espalha por tudo. Ao trocar de wallpaper, a imagem antiga **se dissolve** na nova
(curva ease-in-out, ajustável em *Tema → Dissolver ao trocar*), a paleta é calculada em paralelo (com cache) e as cores entram no
meio da dissolução: bordas das janelas animadas, barra e notificações recarregadas no lugar, sem reiniciar. Vídeos e GIFs viram
**wallpaper animado** (mpv + xwinwrap); a paleta vem de um quadro do vídeo. `serp theme mode toggle` alterna claro/escuro em tudo.

### Informações do sistema — `nori fetch`

O logo do Arch é uma nuvem de pontos extrudada, girada em 3D com perspectiva e rasterizada com z-buffer no terminal; cada célula vira
uma **letra ou algarismo** mais "pesado" quanto mais clara a luz, e as cores seguem a paleta do wallpaper. Ao lado, SO, kernel, uptime,
pacotes (pacman/dpkg/flatpak), shell, WM, terminal, CPU, GPU, memória e disco (com barras), bateria e o tema em uso.

```bash
nori fetch                  # gira até você apertar uma tecla (o último quadro fica na tela)
nori fetch --once           # um quadro só: ponha no ~/.zshrc ou ~/.bashrc
nori fetch --seconds 5      # gira 5 s e para
nori fetch --no-icons       # sem ícones da Nerd Font · --logo-only: só o logo
```

**Para personalizar sem perder as edições:** copie `generated/fastfetch.jsonc` para `fastfetch.user.jsonc` (na raiz do projeto) e edite à
vontade. Se esse arquivo existe, o Nori o usa no lugar do modelo (as cores do tema continuam valendo: escreva `{{primary_rgb}}`,
`{{text_rgb}}`, `{{secondary_rgb}}`, `{{outline_rgb}}` ou `{{subtext_rgb}}`) e **nunca grava nele**; ele fica fora do git.

Para o `fastfetch` comum: `./install.sh fastfetch` liga a configuração gerada (`generated/fastfetch.jsonc`, com o mesmo logo congelado
e as cores do tema). Ela é regerada a cada `serp apply`, então acompanha o wallpaper.

### Seletor de wallpapers — `Super+W`

Grade de miniaturas com busca. **Enter** ou **duplo clique** aplica; **Shift+clique** marca para a playlist; clicar fora ou `Esc` fecha.
Digite `:` para o modo de comandos (com sugestões e `Tab` para completar):

| Comando | O que faz |
|---|---|
| `:setfolder CAMINHO` (`:sf`) | troca a pasta de wallpapers (completa os caminhos com `Tab`) e salva |
| `:random` `:randomstatic` `:randomfav` | aplica um aleatório (qualquer / só imagens / favoritos) |
| `:static` `:dynamic` `:favorites` `:all` | filtros: imagens, vídeos/GIFs, favoritos, tudo |
| `:favorite` (`:f`) | marca/desmarca o item atual como favorito |
| `:sort name\|recent\|size` | ordem da grade |
| `:scale 50..200` | tamanho das miniaturas |
| `:playlist MIN` · `:playlistshuffle MIN` · `:playlist stop` | playlist com os marcados (`Shift+Enter` também inicia) |
| `:reload` `:help` `:quit` | relê a pasta · ajuda · fecha |

A pasta padrão é `~/Pictures/Wallpapers` (também em *Tema → Pasta de wallpapers*); imagens e vídeos até 2 níveis de profundidade.

### Tela de bloqueio — com a Nori

Relógio grande, data, avatar (`~/.face`), campo de senha em pílula com pontos e a iguana, que passeia pela tela e **espia o campo de
senha** quando você digita. A senha é conferida por PAM, num processo separado com limite de tempo. O fundo é o seu wallpaper; a
interface surge com fade e some ao desbloquear. Se a tela própria falhar, o `i3lock` assume na hora — a tela nunca fica aberta por erro.
Opções (*Bloqueio*): tela (`serp`/`i3lock`), mascote ligado/desligado, tamanho, cores (`albina` pastel ou `tema` do matugen), fade,
apagar o monitor após N segundos.

Extras da Nori no bloqueio: ela **dorme** (olhos fechados e "Zzz") quando você fica parado e fica **brava** com senha errada. Na base
aparecem a mídia tocando e só a **quantidade** de notificações (nunca o conteúdo); ambos desligáveis em *Bloqueio*. Se a senha certa
não passar, `~/.cache/bspwm-serp/lock.log` mostra o que houve (nunca grava senha). As notificações usam o avatar da Nori como ícone
padrão e o `nori fetch` gira mais rápido com a CPU carregada e fica avermelhado com a bateria abaixo de 20 %.

### Central de controle — `Super+C`

Painel no canto superior direito, com a **Nori** (que dorme com o não perturbe e fica brava com notificações críticas), a saudação e a lista das **notificações recentes** (clique numa para apagar, "Limpar" esvazia o histórico). Clique nos cartões (Wi-Fi, Bluetooth, não perturbe, caffeine, luz noturna; *Energia* gira entre os
perfis), arraste ou role sobre as barras de volume, brilho e de cada aplicativo, e controle a mídia (com a capa). `Esc` ou clicar fora
fecha. Usa `nmcli`, `bluetoothctl`, `wpctl`, `pactl`, `brightnessctl`, `powerprofilesctl`, `playerctl` e `dunstctl`.

### Notificações

**Posição à escolha** (*Notificações → Posição*): os quatro cantos, os centros das bordas ou o meio da tela, com a distância da borda
ajustável. **Estilos prontos** (`nori`, `minimalista`, `compacta`, `vidro`, `destaque`) em *Estilo pronto*; a barra também tem os seus
(`ilhas`, `minimalista`, `compacta`, `flutuante`, `vidro`, `cheia`) em *Barra → Estilo pronto*.

Fundo tingido com as cores do matugen (container primário) e levemente translúcido (o picom desfoca atrás), nome do app numa linha
pequena, ícones arredondados e o **avatar da Nori com humor**: normal nas notificações comuns, dormindo (Zzz) nas de baixa urgência e
brava nas críticas (bateria, erros). Em *Notificações*: cor do tema no fundo, opacidade, borda, nome do app e Nori ligados/desligados.

### Tema por horário

Em *Tema por horário*: claro de dia e escuro à noite (horários seus, o padrão é 07:00 e 19:00), com **wallpaper de cada período**
(arquivo, ou uma pasta para sortear) e a **luz noturna** acompanhando o mesmo relógio. É uma camada por cima do seu tema: o
`settings.toml` não muda. `Super+Ctrl+T` troca à mão até a próxima virada. `nori schedule status|now`.

### Menu de energia — `Super+Shift+E`

Painel no mesmo estilo da central (`Super+C`), com a **Nori** (dorme ao passar sobre suspender/desligar e fica brava quando você arma uma
ação), saudação, tempo ligado e quantas janelas estão abertas. Cartões: **Bloquear, Suspender, Hibernar** (só se o sistema suportar),
**Encerrar sessão, Reiniciar e Desligar**. As quatro últimas pedem confirmação (um segundo toque ou Enter, com contagem de 5 s e a Nori
brava), desligável em *Menu de energia*. Atalhos: `L S H E R P`, setas e Enter. Suspender bloqueia a tela antes. `nori power`.

### Perfis de desempenho — `Super+Ctrl+P`

**Estiloso** (tudo como você configurou), **Rápido** (sem blur e animações curtas), **Bateria** (sem blur/sombras/animações, wallpaper em
vídeo parado, taxa de atualização menor e perfil de energia econômico) e **Apresentação** (sem animações, notificações pausadas, tela
sempre ligada, vídeo parado). O **Automático** (padrão) usa Bateria quando o carregador é desconectado e volta ao Estiloso ao plugar.
O perfil é uma camada por cima do `settings.toml`, que nunca é alterado. `nori mode menu|cycle|status|<perfil>`.

### Áudio — `nori audio`

O módulo de volume da barra e as teclas de mídia usam o `nori audio`: `toggle` (mudo), `up [N]`, `down [N]`, `status` e `watch` (a barra
escuta as mudanças na hora). Clique no ícone alterna o mudo, o botão direito abre o painel de mídia com o equalizador e a roda do mouse muda o volume em 5 %. Usa `wpctl` (PipeWire) ou
`pactl` (PulseAudio); não precisa mais de `pamixer` nem de `jq`.

**Equalizador** (dentro do painel de mídia: clique no título da faixa na barra, ou botão direito no volume; também `nori audio panel` abre uma versão só de áudio com o anel de volume): anel de volume, mudo/±5 %, dispositivo de
saída e um **equalizador de 10 bandas de verdade** (−12 a +12 dB) com espectro ao vivo atrás dos faders e predefinições (Flat, Graves,
Vocal, Noite, V). Por baixo, o EQ é um `filter-chain` do PipeWire (filtros `bq_peaking`) que vira a saída padrão e entrega o som
processado ao dispositivo que estava em uso; os ganhos mudam ao vivo, sem cortar o áudio, e ao desligar tudo volta ao que era. O estado é
restaurado no login. `nori audio eq on|off|toggle|status|preset <nome>|set <banda> <dB>`. Precisa de PipeWire (`pipewire`, `pw-cli`, `pw-dump`).

**Tamanho do painel**: na aba *Painel de mídia* do serp (ou `serp set media.width 700`, `serp set media.height 800`) dá para escolher largura e altura; a capa e os faders do equalizador crescem ou encolhem juntos para preencher.

### Wi-Fi e Bluetooth — clique nos ícones

Clicar no ícone de Wi-Fi ou de Bluetooth da barra abre um **seletor**: redes ao alcance com sinal e cadeado, dispositivos pareados e os que
aparecem na busca. Um clique conecta (redes salvas e abertas na hora; as novas pedem a senha ali mesmo, enviada ao `nmcli` pela entrada
padrão, nunca pelos argumentos do processo), clicar numa conectada desconecta, a lixeira esquece, o interruptor liga/desliga o rádio e a
seta recarrega a busca. No Bluetooth, dispositivos novos são pareados, confiados e conectados em sequência. O botão **direito** no ícone
continua ligando/desligando; na central (`Super+C`) o cartão liga/desliga e o `›` (ou o botão direito) abre o seletor.
`nori net wifi|bt`.

### Visão geral dos workspaces — `Super+Ctrl+Tab`

Grade com todos os workspaces do monitor, cada um com as janelas nas **posições reais** e as **miniaturas**. Clique num workspace para ir
até ele, clique numa janela para focá-la e **arraste uma janela para outro workspace** para movê-la. Setas escolhem, `Enter` vai,
`1…0` vão direto, `Esc` fecha; o botão direito nos workspaces da barra também abre. As janelas de workspaces escondidos não podem ser
capturadas ao vivo, então o serp guarda a miniatura de cada janela ao sair do workspace (em `~/.cache/bspwm-serp/ws-thumbs`; desligável
em *Visão geral*); o Alt+Tab usa as mesmas miniaturas. `nori overview`.

### Alt+Tab, terminal suspenso e launcher

- **Alt+Tab**: faixa com a miniatura de cada janela (ordem de uso); `Tab`/setas percorrem, soltar o Alt troca, `Esc` cancela. Um toque
  rápido alterna para a janela anterior.
- **Terminal suspenso** (`Super+\``): desce do topo e some com a mesma tecla.
- **Launcher** (`Alt+Space`), temático do Nori por padrão: **painel lateral** com a iguana inteira e saudação, descrição de cada app, mais usados primeiro, busca aproximada (fuzzy), dicas de teclas, borda de destaque e barra de modos; bem
  personalizável em *Launcher*, com **estilos prontos** (`nori`, `minimalista`, `compacto`, `classico` estilo dmenu, `spotlight`, `grade`, `vidro`; `serp set launcher.preset minimalista`) para ajustar depois: lista ou **grade**, colunas, tamanho dos ícones, borda e cor, item selecionado (preenchido, barra ou
  contorno), arredondamento, espaçamento, fonte, campo de busca em cima/embaixo, avatar, lupa e barra de modos. Modos: janelas, emoji, busca na web (`g`, `yt`, `gh`, `aw`, `w`, `maps`…), arquivos (`fd`) e servidores
  SSH; os extras ligam em *Launcher*.
- **OCR**: no overlay da captura (`Super+Shift+S`), o botão/tecla `T` copia o texto da área (tesseract; para português instale
  `tesseract-data-por`).

### Histórico do clipboard — `Super+V`

Guarda texto e imagens (padrão: 3 dias; em modo restrito ao seu usuário, `600`). Seções **Fixados** e **Recentes**, busca, cartões
com miniatura, **Tab** expande o item inteiro, `Ctrl+P` fixa (fixados não expiram), `Delete` apaga, `Ctrl+Delete` limpa (menos os
fixados), `Enter` copia (e cola, se *auto-colar* estiver ligado). Atenção: o clipboard pode guardar senhas copiadas — ajuste a retenção.

### Animações

O Nori detecta o seu picom e gera o arquivo certo. O **picom oficial** (`extra/picom`, v12+) entende `rules:` e scripts de animação;
o fork **picom-ftlabs-git** ignora isso (o Nori gera opções mais simples para ele). Há presets (`sutil`, `suave`, `elastica`, `rapida`,
`fluida`, `hyprland`), curvas de Bézier próprias e controles por animação: abrir, fechar, mover/redimensionar, foco, deslize de
workspace (slide, slidevert, fade, zoom…) e popups. A aba **Tela cheia** cria a animação de entrada em tela cheia (padrão: a curva
`overshot` de um Hyprland). `Super+Ctrl+A` desliga tudo na hora.

### Barra

Estilo **islands** (uma pílula por módulo sobre uma faixa transparente) ou **solid**. Módulos: workspaces, título da janela, relógio e
data, clima (opcional), mídia, CPU/RAM/temperatura, layout do teclado, Wi-Fi, bluetooth, volume, bateria (ícone ou anel), indicadores de
não incomodar/caffeine e os módulos **Dev**. A barra **some** quando há uma janela em tela cheia no monitor dela e volta depois.

### Capturas, monitores, modo noturno e mais

- **Capturas**: `Super+Shift+S` congela a tela e abre um overlay (arraste para selecionar; foto, vídeo, editor ou QR).
- **Monitores**: layout, resolução, escala, rotação, espelhamento, hotplug; mudanças reversíveis em 15 s.
- **Modo noturno** (redshift; `Super+N` e a central ligam/desligam na hora, mesmo contra a agenda, até `nori night auto` ou botão direito no cartão), **não incomodar** (dunst), **caffeine** (impede bloqueio/suspensão), aviso de bateria baixa.
- **Dev** (opcionais): git do terminal em foco, containers Docker/Podman, portas abertas, VPN/proxy, discos removíveis, recursos.

## Documentação

O Nori tem um **manual completo** em [`docs/manual/`](docs/manual/README.md) (ou [`docs/README.md`](docs/README.md)), com o
funcionamento interno de cada parte, como instalar só o que cada uma precisa e como modificá-la:

| Manual | Assunto |
|---|---|
| [01 Arquitetura](docs/manual/01-arquitetura.md) | o fluxo `settings.toml` → serp → arquivos gerados, processos e padrões |
| [02 serp (CLI)](docs/manual/02-serp-cli.md) · [02b configurador (TUI)](docs/manual/02b-serp-tui.md) | todos os comandos e o configurador |
| [03 Configuração](docs/manual/03-configuracao.md) | referência de **todas** as chaves do `settings.toml` |
| [04 Desenvolvimento](docs/manual/04-desenvolvimento.md) | compilar, testar e receitas para estender |
| [05 Instalação](docs/manual/05-instalacao.md) | o `install.sh`, componentes, distribuições |
| [06 Sessão bspwm](docs/manual/06-sessao-bspwm.md) · [07 Barra](docs/manual/07-barra-eww.md) | bspwm, atalhos, picom, a barra |
| [08 Central](docs/manual/08-central-de-controle.md) · [09 Áudio e EQ](docs/manual/09-audio-equalizador.md) · [10 Wi-Fi/Bluetooth](docs/manual/10-wifi-bluetooth.md) | os painéis novos |
| [11 Energia](docs/manual/11-menu-de-energia.md) · [12 Visão geral e Alt+Tab](docs/manual/12-visao-geral-e-alt-tab.md) · [13 Perfis, horário, noturno](docs/manual/13-perfis-horario-noturno.md) | |
| [14 Bloqueio](docs/manual/14-tela-de-bloqueio.md) · [15 Notificações e launcher](docs/manual/15-notificacoes-e-launcher.md) · [16 Wallpaper, clipboard, capturas, fetch](docs/manual/16-wallpaper-clipboard-capturas-fetch.md) | |
| [17 Referência de arquivos](docs/manual/17-referencia-de-arquivos.md) · [18 Solução de problemas](docs/manual/18-solucao-de-problemas.md) | |

Cada pasta importante também tem um `README.md` próprio: [`serp/`](serp/README.md), [`scripts/`](scripts/README.md),
[`eww/`](eww/README.md), [`rofi/`](rofi/README.md), [`bspwm/`](bspwm/README.md), [`sxhkd/`](sxhkd/README.md) e
[`docs/screenshots/`](docs/screenshots/README.md).

## Solução de problemas

| Sintoma | O que fazer |
|---|---|
| Algo não funciona | `serp doctor` mostra dependências, arquivos e processos; `serp doctor --perf` mede o consumo |
| `settings.toml` quebrou | o `bspwmrc` recupera do último backup sozinho (`serp safe-boot`); ou `serp backup restore` |
| Animações não aparecem | você precisa do picom oficial: `sudo pacman -S picom` (o pacman oferece trocar o fork) |
| Barra sem transparência | o picom precisa estar rodando **antes** do eww abrir (o `bspwmrc` já sobe nessa ordem) |
| Ícones quebrados | instale uma Nerd Font (e `ttf-nerd-fonts-symbols-mono`) |
| Bloqueio com o visual simples | a tela própria precisa de libpam e de um X com RandR; sem ela cai no i3lock. Confira com `./install.sh --check` |
| Perdi o controle | `Super+Shift+R` recarrega; `Super+Ctrl+A` desliga as animações; num TTY, `serp motion toggle` |

## Estrutura do projeto

```
install.sh       instalador (módulos e componentes; veja ./install.sh --help e --components)
settings.toml    SUAS configurações (fora do git) · settings.example.toml = todos os padrões (serp defaults)
serp/            código Rust (cargo build --release) · serp/templates/ = modelos dos arquivos gerados
  src/           main (CLI), config/schema (configurações), render/apply (geração), tui (configurador),
                 painéis: controlcenter, mediapanel, audiopanel, eq, netpick, powerpanel, overview, switcher, picker, clippick,
                 lockui/ (bloqueio + mascote + PAM), vigias: clip, battery, barfs, display, schedule …
bspwm/           bspwmrc e o desktop mínimo de emergência
eww/             a barra (eww.yuck e vars.scss são GERADOS; eww.scss e scripts/ são manuais)
scripts/         bar, launcher, lock, energia, dropdown, capturas… (pontos de contato com o shell)
sxhkd/ picom/ rofi/ dunst/ generated/   arquivos GERADOS pelo serp (edite os templates, não eles)
presets/ hooks/  seus presets e ganchos (scripts que rodam em eventos)
docs/            manual completo (docs/manual) e capturas de tela (docs/screenshots)
```

Cada pasta tem um `README.md`. Para compilar à mão: `cd serp && cargo build --release && cargo test --release`.

## Créditos

- Inspirado no **[Serpantinum](https://github.com/ilyamiro)** (ilyamiro): o visual da barra, do bloqueio e das capturas.
- O seletor de wallpapers é uma releitura, para X11, do **[wallpaper-selector](https://github.com/Aino-Chan/wallpaper-selector)** (Aino-Chan).
- A iguana albina vem de uma animação em Rust/egui, portada para o bloqueio do Nori.
- Cores do wallpaper: **[matugen](https://github.com/InioX/matugen)**. Animações: **[picom](https://github.com/yshui/picom)**. Barra: **[eww](https://github.com/elkowar/eww)**.
- Parâmetros de animação do preset *fluida* vêm do repositório *picom-conf*.

> O comando e as pastas ainda usam o nome `serp` / `bspwm-serp` por dentro (são os mesmos programas de sempre);
> o projeto, o repositório e a mascote se chamam **Nori**.

## Licença

[MIT](LICENSE). O Nori foi inspirado no Serpantinum (ilyamiro), que é AGPL-3.0; veja [NOTICE.md](NOTICE.md).
