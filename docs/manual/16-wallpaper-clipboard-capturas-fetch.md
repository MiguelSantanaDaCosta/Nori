# 16 — Wallpaper, clipboard, capturas, terminal suspenso e `nori fetch`

> **Resumo.** Cinco utilitários do dia a dia: o **seletor de wallpapers** (`Super+W`) com troca por dissolução e cores geradas pelo matugen; o **wallpaper em vídeo** (xwinwrap + mpv); o **histórico do clipboard** (`Super+V`); as **capturas de tela** (overlay GTK em Python, OCR, QR, gravação); o **terminal suspenso** (`Super+\``); e o **`nori fetch`**, um fastfetch com um logo girando (a iguana Nori em ASCII por padrão; também letras 3D `arch`/`linux`, cores, ou uma imagem sua).

**Índice**

1. [Visão geral](#1-visão-geral)
2. [Como usar](#2-como-usar)
3. [Como funciona por dentro](#3-como-funciona-por-dentro)
4. [Arquivos, estado e cache](#4-arquivos-estado-e-cache)
5. [Configuração e personalização](#5-configuração-e-personalização)
6. [Instalação e dependências](#6-instalação-e-dependências)
7. [Solução de problemas](#7-solução-de-problemas)
8. [Testes e desenvolvimento](#8-testes-e-desenvolvimento)
9. [Veja também](#veja-também)

![Seletor de wallpapers](../screenshots/picker.jpg)
![Histórico do clipboard](../screenshots/clip.jpg)

---

## 1. Visão geral

| Recurso | Atalho | Código |
|---|---|---|
| Seletor de wallpapers | `Super+W` | `serp/src/picker.rs` → `apply::change_wallpaper` |
| Dissolução ao trocar | (automática) | `serp/src/wallfx.rs` |
| Paleta do matugen | (automática) | `serp/src/palette.rs` |
| Wallpaper em vídeo | (automático para vídeos) | `serp/src/vidwall.rs` |
| Histórico do clipboard | `Super+V` | `serp/src/clip.rs` (daemon) e `serp/src/clippick.rs` (janela) |
| Capturas | `Print`, `Super+Shift+S`... | `scripts/shot.sh` + `scripts/shot_overlay.py` |
| Terminal suspenso | `Super+\`` (tecla `grave`) | `scripts/dropdown.sh` |
| `nori fetch` | comando | `serp/src/fetch.rs`, `serp/src/logos.rs`, `serp/src/logo_mask.rs`, `serp/templates/fastfetch.jsonc.tpl` |

Todos os atalhos vêm de `serp/src/keybinds.rs` (o `sxhkdrc` é gerado).

## 2. Como usar

### 2.1 Seletor de wallpapers (`Super+W`)

Janela própria (x11rb + cairo/pango), com grade de miniaturas. A mesma tecla abre e fecha (arquivo de PID em `$XDG_RUNTIME_DIR/serp-picker.pid`).

| Entrada | Efeito |
|---|---|
| Setas, PgUp/PgDn, Home/End | Navegam |
| `Enter` / duplo clique | Aplica o wallpaper |
| Digitar | Filtra por nome |
| `Esc` | Limpa a busca / fecha |
| `Shift+clique` | Marca para a playlist |
| `Shift+Enter` | Inicia a playlist |
| Clicar fora | Fecha |
| `:` | Abre o modo de comandos (com sugestões; `Tab` completa caminhos em `:setfolder`) |

Comandos (`COMMANDS` em `picker.rs`; os atalhos curtos entre parênteses):

| Comando | Efeito |
|---|---|
| `:help` (`:h`) | Ajuda |
| `:random` (`:r`) / `:randomstatic` (`:rs`) / `:randomfav` (`:rf`) | Aleatório (qualquer / só imagens / só favoritos) |
| `:static` (`:s`) / `:dynamic` (`:d`) / `:all` (`:a`) | Filtra imagens / vídeos e GIFs / sem filtro |
| `:favorite` (`:f`) / `:favorites` (`:fs`) | Marca o atual como favorito / mostra só favoritos |
| `:sort name\|recent\|size` | Ordem |
| `:setfolder CAMINHO` (`:sf`) | Troca a pasta de wallpapers |
| `:scale 50..200` | Tamanho das miniaturas (%) |
| `:playlist MIN` (`:pl`), `:playlistshuffle MIN` (`:pls`), `:playlist stop` | Playlist com os itens marcados, a cada MIN minutos |
| `:clear` | Desmarca a playlist |
| `:reload` | Relê a pasta e refaz miniaturas |
| `:quit` (`:q`) | Fecha |

Linha de comando equivalente: `serp wallpaper set ARQUIVO | restore | random | boot | daemon` (`WallCmd` em `main.rs`).

### 2.2 Clipboard (`Super+V`)

Teclas (cabeçalho de `clippick.rs`): `↑/↓` navegam, `Enter` copia (e cola, se `clipboard.auto_paste`), `Tab` expande/recolhe o item, `Ctrl+P` fixa, `Delete` apaga, `Ctrl+Delete` limpa tudo **menos os fixados** (aperte duas vezes), digite para buscar, `Esc` limpa a busca/fecha. Seções "Fixados" e "Recentes", miniaturas para imagens.

Linha de comando: `serp clip pick | list | clear | copy N | stats` (`ClipCmd`; `daemon` é iniciado sozinho).

### 2.3 Capturas

| Atalho | Comando |
|---|---|
| `Super+Shift+S` ou `Print` | `shot.sh area` — overlay de seleção |
| `Shift+Print` | `shot.sh area --edit` — área e já abre o editor |
| `Super+Print` | `shot.sh full` — tela inteira |
| `Super+Shift+Print` | `shot.sh full --edit` |
| `Super+Alt+Print` | `shot.sh window` — janela em foco |
| `Super+Ctrl+Print` | `shot.sh area --video` — gravar a tela (de novo: **para**) |

No overlay: arraste a região (alças para mover/redimensionar; `Shift` move de 10 em 10 px com as setas), e use os botões **Capturar**, **Editar** (tecla `E`), **Texto** (OCR, tecla `T`) e **QR**; `Enter` captura (ou grava, no modo vídeo); `Esc` cancela. Botões aparecem só se a ferramenta existe (`--can-edit`, `--can-ocr`, `--can-qr`, `--can-record`).

### 2.4 Terminal suspenso

`Super+\`` (`grave`): 1ª vez abre, de novo esconde, escondido/em outro workspace traz para o atual. O terminal continua rodando escondido. Tamanho: variáveis `NORI_DROP_W` (padrão 100) e `NORI_DROP_H` (padrão 45), em % do monitor em foco.

### 2.5 `nori fetch`

```sh
nori fetch                 # gira até apertar uma tecla
nori fetch --once          # um quadro só (para o .zshrc / .bashrc)
nori fetch --seconds 5 --fps 30 --no-icons --logo-only
nori fetch --logo arch|linux|nori|~/seu-logo.png
```

(`nori` é um alias/link de `serp`, criado pelo `install.sh`.) Flags: `--once`, `--seconds N` (0 = até tecla), `--fps` (padrão 24; limitado a 5–60), `--no-icons`, `--logo-only`.

## 3. Como funciona por dentro

### 3.1 Troca de wallpaper (`apply::change_wallpaper`)

```
picker (janela fecha) ──► change_wallpaper(file)
   1. grava o caminho em ~/.local/state/bspwm-serp/wallpaper
   2. pode_dissolver? = theme.wallpaper_fade && bspwm rodando && !SERP_NO_RELOAD
                        && novo NÃO é vídeo && antigo existe, NÃO é vídeo e é diferente
   ├─ não: show_wallpaper (feh/vídeo) + apply completo (regenera tudo)
   └─ sim: thread calcula a paleta (matugen, em cache) enquanto
           wallfx::crossfade mistura old→new quadro a quadro;
           quando a paleta fica pronta, as bordas do bspwm interpolam
           e, no 1/3 final, barra/dunst/kitty/GTK… são regenerados
```

A janela do seletor **fecha antes** da troca (comentário em `picker::run`): a dissolução precisa do fundo à vista.

### 3.2 Seletor (`picker.rs`)

- Varre `theme.wallpaper_dir` até profundidade 2 (`scan`/`walk`): imagens `jpg, jpeg, png, webp`; vídeos `mp4, mkv, webm, mov, avi, gif`.
- **Miniaturas** em segundo plano (`Pool`, entre 2 e 8 threads conforme `available_parallelism`), 360 px (`THUMB`). Cache `~/.cache/bspwm-serp/thumbs-picker/<hash>.png` (hash de caminho + mtime + tamanho). Vídeo: `ffmpeg -ss 1` (cai para o quadro 0); imagem rara: `image` e, se falhar, ImageMagick.
- **Preferências** (`Prefs`: ordem, escala, favoritos) em `~/.local/state/bspwm-serp/picker.json`.
- **Playlist** (`Playlist`: `active, minutes, shuffle, items, idx`) em `~/.local/state/bspwm-serp/playlist.json`. `Shift+Enter`/`:playlist` chama `apply::start_slideshow()`, que lança `serp wallpaper daemon` (se já não existir) e aplica o primeiro item.
- **Daemon** (`apply::slideshow_loop`): acorda a cada 15 s, relê o `settings.toml` e a playlist; a **playlist tem prioridade** sobre o `theme.slideshow`; sai quando ambos estão desligados. Ordem sequencial ou sorteio (`shuffle`).

### 3.3 Dissolução (`wallfx.rs`)

`crossfade(old, new, ms, tick)`: decodifica as duas imagens **em paralelo** (`thread::scope`), ajustadas a cada monitor RandR no modo "preencher" (como `feh --bg-fill`); cada quadro é uma mistura (`blend`, `t` de 0..256) enviada como *pixmap* de fundo da janela raiz (`_XROOTPMAP_ID` e `ESETROOT_PMAP_ID` atualizados), com a curva `[0.4, 0, 0.2, 1]` (`motion::eval`), ~60 quadros/s (dorme 8 ms; se a mistura demorar, quadros são pulados mas a duração é respeitada). O picom repinta por trás, então janelas e barra ficam por cima. O último quadro vira fundo permanente (`RETAIN_PERMANENT`) e o pixmap antigo é descartado. Se uma das imagens não puder ser lida devolve `Err` e **nada muda**. Comando interno: `serp wall-fade OLD NEW [MS]` (oculto; padrão 1100 ms).

### 3.4 Paleta (`palette.rs`)

`palette::resolve(s)`: com `theme.matugen = true` e um wallpaper escolhido, executa

```
matugen image <img> -m <mode> -t <scheme> --prefer <prefer> --dry-run --json hex
```

e converte os papéis do matugen nos papéis do Nori (`MATUGEN_MAP`). Para vídeo/GIF, usa o quadro estático (`vidwall::still`). Sem wallpaper ainda, ou com matugen desligado, cai no tema embutido `theme.static_theme`. **Cache** em `~/.cache/bspwm-serp/palettes/<hash>.json`, hash de *(imagem, mtime, mode, scheme, prefer)*: repetir um wallpaper é instantâneo. Alterar `mode/scheme/prefer` gera outra entrada.

### 3.5 Vídeo como wallpaper (`vidwall.rs`)

- `show_wallpaper` (em `apply.rs`): vídeo → mostra um quadro estático com `feh --bg-fill` por baixo e chama `vidwall::start`; imagem → `vidwall::stop()` + feh. Nos perfis de desempenho "bateria"/"apresentação" (`perf::still_video`) o vídeo **não é decodificado**: só o quadro.
- `start`: um `xwinwrap` **por monitor** (`xrandr --listmonitors`), com `-g WxH+X+Y -ni -fdt -un -s -st -sp -b -nf -- mpv …`; o mpv recebe `-wid WID --no-audio --loop-file=inf --no-osc --no-input-default-bindings --keepaspect=yes --panscan=1.0 --hwdec=auto-safe --really-quiet`. `SERP_VIDWALL_MPV_ARGS` acrescenta argumentos (ex.: `--vo=x11` em X sem GPU). Os PIDs ficam em `$XDG_RUNTIME_DIR/serp-vidwall<DISPLAY>.pids`.
- `freeze`/`freeze_for`: `SIGSTOP`/`SIGCONT` nos `mpv` com `-wid`, usados durante a animação de troca de workspace (o vídeo competia com o picom pela GPU); a retomada é agendada num processo separado (`pkill -CONT -x mpv`), para o vídeo nunca ficar parado se algo falhar.
- Quadro estático (`thumb`): `ffmpeg -ss 1` (ou 0), cache em `~/.cache/bspwm-serp/vidwall/<hash>.png`. É esse quadro que alimenta a paleta, a tela de bloqueio e as prévias.
- **Limitações:** não há dissolução com vídeo (troca direta); sem `xwinwrap` o `start` falha com mensagem; o áudio é sempre desligado.

### 3.6 Clipboard (`clip.rs`, `clippick.rs`)

- **Daemon** `serp clip daemon` (lançado por `clip::start()` no fim de um `serp apply` com reload dentro de uma sessão bspwm — `apply.rs`; parado se `clipboard.enabled = false`; PID em `~/.local/state/bspwm-serp/clip.pid`): a cada **500 ms** lê as seleções com `timeout N xclip -selection … -o`. Texto: aceita `UTF8_STRING/STRING/text/plain`, recusa vazio e acima de `max_item_kb`. Imagem: só `image/png` do `clipboard` (não da seleção primária), até **8 MiB**, se `clipboard.images`. A seleção `primary` só é lida com `clipboard.primary`. Releitura das configurações a cada 20 ciclos (~10 s); se `enabled = false` o daemon encerra.
- **Armazenamento:** `~/.local/share/bspwm-serp/clipboard/history.jsonl` (uma `Entry` JSON por linha: `ts, id, kind, text, file, bytes, pinned`), `id` = FNV-1a 64 bits do conteúdo (deduplica: copiar de novo move para o topo). Imagens em `img/<id>.png`. Diretório `0700`, arquivos `0600`, gravação atômica (`.tmp` + `rename`).
- **Retenção** (`prune`): remove o que passou de `retention_days`; limita a `max_entries` (mínimo 10) removendo os mais antigos *não fixados*; apaga imagens órfãs; roda também a cada ~10 min mesmo sem cópias novas. **Fixados** não expiram, não contam no limite e sobrevivem ao "limpar".
- **Janela** (`clippick.rs`): cartões com ícone/miniatura, botões de fixar e apagar, expansão com `Tab`. Se a janela própria falhar, `clip::pick()` cai no **rofi** (`pick_rofi`, com `rofi/clipboard.rasi`; `Alt+Delete` apaga, `Alt+Shift+Delete` limpa tudo).
- **Privacidade (atenção):** o histórico guarda **tudo** que for copiado, **inclusive senhas** copiadas de gerenciadores, até expirar; o conteúdo fica em texto puro no disco (só permissões de usuário). Não há detecção de campos sensíveis. Para reduzir o risco: diminua `retention_days`, desligue `clipboard.enabled`, ou use `serp clip clear` (apaga também os fixados — `clip::clear()` remove o arquivo e as imagens).

### 3.7 Capturas

`scripts/shot.sh` orquestra; **`scripts/shot_overlay.py` é o único trecho em Python do projeto** (GTK 3 via PyGObject + cairo; exige `python3`, `python3-gi`/`python-gobject` e GTK3 — `LIBS_*` no `install.sh`).

Fluxo de `shot.sh area`:

1. Se há gravação em andamento (`~/.local/state/bspwm-serp/recording.pid`), **qualquer chamada para a gravação** (`kill -INT`, gera miniatura, notifica) e sai.
2. Aguarda `screenshot.delay` s e congela a tela inteira com `maim` (cursor só se `screenshot.cursor`; `-u` o oculta).
3. Chama `python3 shot_overlay.py --image <tela.png> --colors generated/palette.json [--on-release] [--video] --desk 0|1 [--mic 1] --can-… [--geom "x y w h"]`. O overlay imprime uma linha `ação X Y W H [desk=… mic=…]`; `Esc` sai com código ≠ 0 (cancelado).
4. Ações: `capture` (recorta com ImageMagick, salva PNG em `screenshot.dir`, copia com `xclip -t image/png`), `edit` (abre o **satty** com `--copy-command`), `qr` (`zbarimg`; copia o texto e, se for `http*`, oferece abrir), `ocr`, `record`.
5. A última geometria vai para `~/.local/state/bspwm-serp/last-geometry` (usada com `screenshot.remember`).
6. Notificações com ação "Abrir pasta"; no fim, `serp hooks run screenshot`.

**OCR** (`scan_ocr`): `magick -colorspace Gray -resize 200% -normalize` → `tesseract - - -l por+eng --psm 6` (usa só `eng` e avisa se faltar o pacote de português `tesseract-data-por`); copia o texto e mostra a contagem de palavras.

**Gravação** (`record`): `gpu-screen-recorder -w region` (`-f` = `video_fps`, áudio `default_output`/`default_input`) ou, se ausente (ou `SERP_REC_BACKEND=ffmpeg`), `ffmpeg x11grab` + `libx264 ultrafast` (áudio só do sistema, via `pactl get-default-sink`; **microfone não é gravado no backend ffmpeg**). Saída `~/Videos/AAAA-MM-DD_HH-MM-SS.mp4` (`screenshot.video_dir`). Dimensões arredondadas para par. As escolhas de áudio feitas no overlay são salvas com `serp set screenshot.video_* … --no-apply`. Hooks: `recording-start` e `recording-stop`.

### 3.8 Terminal suspenso (`dropdown.sh`)

Classe/instância fixa `nori.dropdown` (com ponto: o ghostty ignora `--class` sem ponto). Procura a janela com `xdotool search` e confirma que o bspwm a conhece. Três casos: **escondida** → `bspc node -d focused -g hidden=off`, flutuante, redimensiona/posiciona; **focada** → `hidden=on` (o picom anima); **outro workspace/sem foco** → traz para o workspace atual. Sem janela: cria regras do bspwm (`bspc rule -a … state=floating rectangle=…`, para a classe e para `*:classe`) e inicia o terminal de `terminal.command` com o flag certo: `ghostty --class=… --gtk-single-instance=false`, `kitty|alacritty --class`, `foot --app-id`, outro `-name`. A geometria desconta `appearance.gap` e, se a barra está no topo, `bar.margin + bar.width`.

### 3.9 `nori fetch` (`fetch.rs`, `logo_mask.rs`)

1. `logo_mask.rs` guarda a máscara 95×90 do logo do Arch (do simple-icons, CC0).
2. `points()` extruda a máscara numa nuvem de pontos (`THICK = 0.20`), gira por `yaw`, projeta com perspectiva e rasteriza com **z-buffer** em células do terminal; a "tinta" (brilho) escolhe um caractere de `RAMP` ("1ilrtv…W8B", do leve ao pesado). Cores do `generated/palette.json` (muda com o wallpaper); *truecolor* se disponível.
3. Informações lidas direto do sistema: `/proc`, `/sys`, `os-release`, pacotes, terminal e WM (por árvore de processos), GPU via `lspci -mm`, disco, bateria.
4. **Reações**: a CPU (`/proc/stat`, suavizada: `usage = 0,7·uso_anterior + 0,3·novo`) acelera o giro; bateria < 20 % **descarregando** gera um "alarme" (0,15–1) que **avermelha** o logo e **desacelera**. `spin_speed = (0,75 + 2,6·uso)·(1 − 0,55·alarme)`; o yaw avança `1,15·spin_speed` rad/s.
5. Fora de um terminal (pipe/arquivo) ou com `--once`, imprime um quadro (sem códigos de cor se redirecionado).
6. `static_logo()` congela um quadro em `generated/nori-logo.ans`, usado por `templates/fastfetch.jsonc.tpl` (`"type": "file-raw"`). O `install.sh` (`do_fastfetch`) liga `~/.config/fastfetch/config.jsonc` a `generated/fastfetch.jsonc` (com backup). Um `fastfetch.user.jsonc` na raiz do projeto substitui o modelo (as `{{cores}}` continuam valendo — `render.rs`).

## 4. Arquivos, estado e cache

| Caminho | Conteúdo |
|---|---|
| `~/.local/state/bspwm-serp/wallpaper` | Wallpaper atual (lido por picker, lock, palette) |
| `~/.local/state/bspwm-serp/picker.json` | Ordem, escala e favoritos do seletor |
| `~/.local/state/bspwm-serp/playlist.json` | Playlist |
| `~/.local/state/bspwm-serp/clip.pid` | PID do daemon do clipboard |
| `~/.local/state/bspwm-serp/recording.pid`, `recording`, `last-geometry`, `thumb.png` | Estado das capturas/gravação |
| `~/.cache/bspwm-serp/thumbs-picker/` | Miniaturas do seletor |
| `~/.cache/bspwm-serp/palettes/` | Paletas do matugen (JSON) |
| `~/.cache/bspwm-serp/vidwall/` | Quadros estáticos de vídeos |
| `~/.local/share/bspwm-serp/clipboard/` | `history.jsonl` e `img/` (0700/0600) |
| `$XDG_RUNTIME_DIR/serp-picker.pid`, `serp-vidwall*.pids` | PIDs |
| `generated/nori-logo.ans`, `generated/fastfetch.jsonc` | Logo congelado e config do fastfetch |
| `~/Pictures/Wallpapers` (padrão), `~/Pictures/Screenshots`, `~/Videos` | Entradas/saídas |

## 5. Configuração e personalização

### `[theme]` (wallpaper)

| Campo | Padrão | Faixa / valores |
|---|---|---|
| `matugen` | `true` | bool |
| `mode` | `dark` | `MODES` (escuro/claro) |
| `scheme` | `scheme-tonal-spot` | `SCHEMES` (variantes do matugen) |
| `prefer` | `saturation` | `PREFERS` |
| `static_theme` | `catppuccin-mocha` | tema embutido (com matugen desligado) |
| `wallpaper_dir` | `~/Pictures/Wallpapers` | texto |
| `wallpaper_mode` | `last` | `last` \| `random` (a cada login) |
| `slideshow` / `slideshow_min` | `false` / 30 | 1–720 min |
| `wallpaper_fade` / `wallpaper_fade_ms` | `true` / 1100 | 200–4000 ms; só imagens |

### `[clipboard]`

| Campo | Padrão | Faixa |
|---|---|---|
| `enabled` | `true` | bool |
| `retention_days` | 3 | 1–30 |
| `max_entries` | 300 | 50–1000 |
| `max_item_kb` | 256 | 16–4096 |
| `images` | `true` | bool |
| `auto_paste` | `false` | bool (`Ctrl+V`; não serve a terminais com `Ctrl+Shift+V`) |
| `primary` | `false` | bool |

### `[screenshot]`

Padrões de `config.rs::Screenshot`: `save` `true`, `dir` `~/Pictures/Screenshots`, `copy` `true`, `notify` `true`, `cursor` `false`, `delay` 0 (faixa 0–15 s), `on_release` `false`, `remember` `false`, `video_dir` `~/Videos`, `video_fps` 60 (faixa 15–144), `video_desktop_audio` `true`, `video_mic` `false`. Se `save` e `copy` forem ambos falsos, o script força `save = true`. O struct tem ainda um campo `freeze` (padrão `true`) que `scripts/shot.sh` não lê e que não aparece no `schema.rs` — resquício, sem efeito observável.

### Como modificar

- **Novo comando do seletor:** entrada em `COMMANDS` + braço no `match` de `picker.rs` (~linha 500); se aceita argumento, inclua em `takes_arg`.
- **Extensões aceitas:** `EXTS_IMG`/`EXTS_VID` em `picker.rs` e `VIDEO_EXTS` em `vidwall.rs` (mantenha as duas listas iguais).
- **Argumentos do mpv:** `vidwall::mpv_args` (teste `mpv_sem_audio_em_loop_e_o_arquivo_por_ultimo`) ou a variável `SERP_VIDWALL_MPV_ARGS`.
- **Novos botões do overlay:** classe `Btn` e `on_key` em `shot_overlay.py` + a flag `--can-…` e o `case` de ação em `shot.sh`.
- **Tamanho do dropdown:** exporte `NORI_DROP_W/H` no ambiente do sxhkd ou edite os padrões do script.
- **Colunas do fetch:** `collect()` em `fetch.rs` (e `fastfetch.jsonc.tpl` para a versão estática).

## 6. Instalação e dependências

| Componente | Comando | Comandos usados |
|---|---|---|
| `wallpaper` | `./install.sh --component wallpaper --deps` | `feh matugen mpv xwinwrap ffmpeg` |
| `capturas` | `./install.sh --component capturas --deps` | `maim satty zbarimg ffmpeg gpu-screen-recorder tesseract` |
| `fetch` | `./install.sh --component fetch --deps` | `fastfetch` |
| `nucleo` | (clipboard e dropdown) | `xclip xdotool jq …` |

| Comando | Arch | Debian/Ubuntu | Fedora |
|---|---|---|---|
| `matugen` | `matugen` | — (compilado) | — (compilado) |
| `xwinwrap` | `xwinwrap` (AUR) | — | — |
| `mpv` | `mpv` | `mpv` | `mpv` |
| `maim` | `maim` | `maim` | `maim` |
| `satty` | `satty` | — | — |
| `zbarimg` | `zbar` | `zbar-tools` | `zbar` |
| `tesseract` | `tesseract` | `tesseract-ocr` | `tesseract` |
| `gpu-screen-recorder` | `gpu-screen-recorder` | — | — |
| `fastfetch` | `fastfetch` | `fastfetch` | `fastfetch` |

("—" = não está nos repositórios; veja `DEPS_TABLE` em `install.sh` e [05](05-instalacao.md) para como o instalador trata cada caso.) Para o overlay: `python3` + PyGObject + GTK3 (`python-gobject` no Arch). O pacote de idioma do OCR (`tesseract-data-por` no Arch) é opcional.

## 7. Solução de problemas

| Sintoma | Causa | O que fazer |
|---|---|---|
| Seletor abre vazio | `theme.wallpaper_dir` errado ou formatos fora da lista | `:setfolder ~/Pictures/...`; só `jpg jpeg png webp mp4 mkv webm mov avi gif`, profundidade 2 |
| Trocou, mas sem dissolução | vídeo envolvido, `wallpaper_fade` off, bspwm parado ou 1º wallpaper | Comportamento esperado (ver 3.1) |
| Cores não mudam | `theme.matugen = false` ou matugen ausente | Ligue/instale; `serp wallpaper restore` |
| "xwinwrap não encontrado" | dependência ausente | Instale o `xwinwrap`; sem ele só o quadro estático aparece |
| Vídeo pesado/engasga | decodificação sem GPU | `SERP_VIDWALL_MPV_ARGS="--vo=x11"` ou perfil de bateria (quadro estático) |
| Super+V sem itens novos | daemon parado ou `clipboard.enabled=false` | `pgrep -f "serp clip daemon"`; `serp apply` o reinicia (`clip::start`) |
| Imagem copiada não entra | acima de 8 MiB ou não é `image/png` | Limitação do daemon |
| Colar automático não funciona | terminal usa `Ctrl+Shift+V` | Desligue `auto_paste` |
| Captura: overlay não abre | falta `python3`/`gi`/GTK3 | Instale PyGObject; teste `python3 scripts/shot_overlay.py -h` |
| Sem botão Texto/QR/Editar | `tesseract`/`zbarimg`/`satty` ausentes | Instale |
| OCR em inglês só | falta o idioma `por` | Instale o pacote de dados do tesseract em português |
| Gravação não inicia | nem `gpu-screen-recorder` nem `ffmpeg` funcionam | Veja a notificação "O gravador não iniciou" |
| Dropdown em tamanho/lugar errado | regra antiga do bspwm | Fechar o terminal `nori.dropdown` e chamar de novo (regras são recriadas) |
| `nori fetch` sem cor | terminal sem *truecolor* | Usa fallback 256 cores (`fg()`); veja `COLORTERM` |

## 8. Testes e desenvolvimento

`cd serp && cargo test` cobre (contagem de `#[test]` por arquivo): `vidwall.rs` 3 (extensões, geometria do xrandr, argumentos do mpv), `fetch.rs` 10 (uptime, memória, `os_value`, `strip_ansi`, uso de CPU e alarme da bateria, tingimento do logo), `clip.rs` 4 e `clippick.rs` 1 (retenção, fixados, `age`, `preview`), `palette.rs` 2 (todos os temas, pares claro/escuro), `wallfx.rs` 2. O `picker.rs` **não tem testes** e o `shot_overlay.py` também não; ambos dependem do X.

Testes à mão **sem efeito colateral:** `serp clip stats`, `serp clip list`, `nori fetch --once`, `nori fetch --once --logo-only`. Com efeito (troca wallpaper/cores): `serp wallpaper set ARQUIVO`. Para testar a dissolução sozinha: `serp wall-fade A.png B.png 1100` (oculto; mexe no fundo da raiz).

Armadilhas:

- `start_slideshow` e `clip::start` usam `std::env::current_exe()` para relançar o próprio binário; recompilar com o daemon vivo pode dar o caminho `(deleted)` — o mesmo problema que o bloqueio resolveu com `/proc/self/exe` (ver [14](14-tela-de-bloqueio.md)). Hoje isso só afeta o *relançamento*, não o daemon já rodando.
- O padrão de `pgrep -f "serp clip daemon"` e `"serp wallpaper daemon"` depende da linha de comando exata.
- O histórico do clipboard contém dados sensíveis: não anexe `history.jsonl` em relatórios de erro.
- `shot_overlay.py` define `GDK_SCALE=1`; telas HiDPI com escala fracionária não foram testadas.

## Veja também

- [01 — Arquitetura](01-arquitetura.md)
- [03 — Configuração](03-configuracao.md)
- [05 — Instalação](05-instalacao.md)
- [13 — Perfis, horário e noturno](13-perfis-horario-noturno.md) (perfis que param o vídeo)
- [14 — Tela de bloqueio](14-tela-de-bloqueio.md) (usa o quadro do wallpaper)
- [15 — Notificações e launcher](15-notificacoes-e-launcher.md)
- [18 — Solução de problemas](18-solucao-de-problemas.md)

### 2.5.1 Logos do `nori fetch` (`logos.rs`, `fetch.rs`)

![a Nori girando em ASCII](../screenshots/fetch.gif)

![estilos e logos](../screenshots/fetch-estilos.jpg)

Em cores, em letras 3D e o Arch: [`fetch-cores.gif`](../screenshots/fetch-cores.gif), [`fetch-letras.gif`](../screenshots/fetch-letras.gif), [`fetch-arch.gif`](../screenshots/fetch-arch.gif). Um logo seu a partir de uma imagem (`--logo ~/logo.png`, exemplo em [`logo-exemplo.png`](../screenshots/logo-exemplo.png)):

![logo próprio](../screenshots/fetch-custom.jpg)

Escolha: `fetch.logo` (`nori` | `arch` | `linux` | `arquivo`), `fetch.logo_file` e `fetch.style` (`auto` | `ascii` | `cores` | `letras`) na aba *Terminal / Apps*, ou `--logo` / `--style` na linha de comando (`--logo` aceita também o caminho direto de uma imagem). Há três jeitos de desenhar:

- **ASCII (padrão da Nori e de imagens suas)**: um `Sprite` (imagem RGBA: o retrato da mascote, ou a sua imagem) é reduzido ao tamanho do terminal e cada célula (1 px de largura × 2 de altura) vira uma **letra ou algarismo** da rampa `RAMP`, mais "pesado" onde o ponto é mais claro (contraste esticado; célula só meio preenchida = letra mais leve; cintilar de ±1 posição ~6×/s), na cor `Theme::ramp` do tema. O giro é de **moeda**: a largura vai com `|cos(yaw)|`; com `cos < 0` a imagem aparece espelhada e mais escura (o verso); de lado vira uma linha fina. Altura máxima 28 linhas. Funciona em 256 cores.
- **Cores** (`--style cores`): o mesmo sprite com blocos de meia altura (`▀`/`▄`, dois "pixels" por célula) em 24 bits, com as cores reais da imagem; flutua 1 pixel. Em terminal sem 24 bits cai nas letras 3D. Altura máxima 24.
- **Letras 3D** (`arch`, `linux`, `--style letras`): cada logo é uma **máscara de bits** (`Mask`) extrudada numa nuvem de pontos, girada com perspectiva e rasterizada com z-buffer; cada célula vira letra/algarismo conforme a luz. Os que não são o `arch` são **"inflados"** (`Logo::inflated`: altura pela distância até a borda, normais do relevo). Altura máxima 30.

A Nori vem de `Iguana::portrait_surface` (cores albinas). Uma imagem sua usa o alfa, ou, sem transparência, tudo que difere da cor do canto; é recortada na forma. O quadro parado (`--once`, fastfetch em `generated/nori-logo.ans`) e o começo do giro usam `rest_yaw()` (de frente). Erros com a imagem (ausente, vazia, formato) caem no logo da Nori sem derrubar o `.zshrc`.

**Custo**: ~1 % de um núcleo e ~16 MB girando a 15 fps (medido num terminal real, qualquer estilo); o sprite é reduzido uma vez por tamanho de terminal. Testes: largura exata de cada linha, só letras e algarismos, giro e verso, reserva sem 24 bits, estilos, imagem própria, máscaras e margem na grade.
