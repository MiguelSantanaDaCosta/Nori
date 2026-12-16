# 07 — A barra (eww): ilhas, módulos e `bar.sh`

A barra do Nori é uma janela do **eww** (widgets em Yuck + CSS/SCSS) escrita a partir de um template que o `serp` preenche com as suas configurações. Este manual explica como ela é gerada, abre e reabre; quais dados ela consome (e o custo de cada um); o que cada clique e rolagem faz; como ligar/desligar módulos e como criar um módulo novo.

**Índice**

1. [Visão geral](#1-visão-geral)
2. [Como usar](#2-como-usar)
3. [Como funciona por dentro](#3-como-funciona-por-dentro)
4. [Arquivos, estado e cache](#4-arquivos-estado-e-cache)
5. [Configuração e personalização](#5-configuração-e-personalização)
6. [Instalação e dependências](#6-instalação-e-dependências)
7. [Solução de problemas](#7-solução-de-problemas)
8. [Testes e desenvolvimento](#8-testes-e-desenvolvimento)

---

## 1. Visão geral

```
settings.toml ──► serp apply ──► render.rs::vars ──┬─► eww/eww.yuck   (de serp/templates/eww.yuck.tpl)
   (bar.*)                                          └─► eww/vars.scss  (de serp/templates/vars.scss.tpl)
                                                              │
eww/eww.scss  (estático, @import "vars.scss") ────────────────┤
eww/scripts/*.sh  (dados: workspaces, janela, rede, CPU…) ────┤
                                                              ▼
                         scripts/bar.sh ──► eww daemon ──► eww open topbar  (e canvas)
                                                              ▲
                         serp barfs ── baixa a barra quando há tela cheia
```

Dois **estilos** (`bar.style`):

- `islands` (padrão): `bar-islands` — um `centerbox` com *pílulas* (`pill`) independentes: início (energia/engrenagem, workspaces, título), centro (relógio, clima, mídia), fim (flags, dev, CPU/RAM/temp, teclado, rede, bluetooth, volume, bateria). Em barra **horizontal** as pílulas mostram texto (SSID, volume %, bateria %, título).
- `solid`: `bar` — uma faixa única só com ícones: início (energia, workspaces, mídia, relógio, clima) e fim (`status`).

A barra pode ser vertical (`left`/`right`, padrão `left`) ou horizontal (`top`/`bottom`). O mesmo arquivo `eww.yuck` define também o **canvas** (widgets de desktop *atrás* das janelas), tratado no manual de configuração ([03](03-configuracao.md)).

## 2. Como usar

- Ligar/desligar a barra, mudar posição, estilo e módulos: configurador (`nori`, aba **Barra**) ou:

```bash
serp set bar.position top
serp set bar.modules.sysmon false   # valida, grava e aplica (a barra é reaberta)
serp get bar.style
serp apply                          # regera eww.yuck/vars.scss e reabre a barra se mudaram
```

- **Estilos prontos** (`bar.preset`, `config.rs::BAR_PRESETS`): `ilhas`, `minimalista`, `compacta`, `flutuante`, `vidro`, `cheia`. Trocam estilo, espessura, margem, comprimento, opacidades, raio, workspaces, segundos e bateria de uma vez (posição e monitor ficam). `minimalista` também desliga `media`, `weather`, `keyboard`, `bluetooth`, `settings` e `sysmon`; os módulos de dev nunca são tocados (`Bar::with_preset`).
- Recarregar só a barra: `Super+Shift+R` (roda `scripts/bar.sh`).
- Ver erros do eww: `eww -c ~/.config/bspwm-serp/eww logs` (comando do próprio eww).

### O que cada clique e rolagem faz

Extraído de `serp/templates/eww.yuck.tpl` (vale para os dois estilos, salvo indicação). `serp` = `~/.config/bspwm-serp/bin/serp`.

| Elemento | Clique | Botão direito | Rolagem |
|---|---|---|---|
| Energia (`power-btn`) | `setsid -f serp power` (menu de energia) | — | — |
| Engrenagem (`settings-btn`) | `scripts/settings-term.sh` (abre/esconde terminal flutuante com o serp) | — | — |
| Bolinha de workspace | `serp ws goto '<id>' \|\| bspc desktop -f '<id>'` | — | — |
| Área dos workspaces | — | `setsid -f serp overview` (visão geral) | `eww/scripts/ws-scroll.sh {}`: cima = `serp ws prev`, baixo = `serp ws next` (ignora eventos a menos de 180 ms) |
| Mídia: ⏮ / ⏯ / ⏭ | `playerctl previous` / `play-pause` / `next` | — | — |
| Título da faixa (ilhas, horizontal, com player) | `setsid -f serp media` (painel de mídia) | — | — |
| Rede | `setsid -f serp net wifi` (seletor de Wi-Fi) | `scripts/toggle.sh wifi` (liga/desliga o rádio) | — |
| Bluetooth | `setsid -f serp net bt` (seletor) | `scripts/toggle.sh bt` (liga/desliga `power`) | — |
| Volume | `serp audio toggle` (mudo) | `setsid -f serp media` | `serp audio up 5` / `serp audio down 5` |
| Git / containers / portas / VPN / discos / recursos | `serp dev menu git\|containers\|ports\|vpn\|disks\|resources` | — | — |
| Flag "Não incomodar" (só visível se ligado) | `serp dnd toggle` | — | — |
| Flag "Caffeine" (só visível se ligado) | `serp caffeine toggle` | — | — |
| Relógio, clima, título da janela, CPU/RAM/temp, teclado, bateria | — (só informativos; tooltips em alguns) | — | — |

Notas: a **central de controle** (`Super+C`) não é aberta por clique na barra, só por atalho. Os cliques de dev (`serp dev menu …`) **não** usam `setsid -f`; os que abrem painéis gráficos próprios (energia, visão geral, mídia, Wi-Fi, Bluetooth) usam — veja §3.3.

## 3. Como funciona por dentro

### 3.1 Variáveis de dados (`deflisten` / `defpoll`) e custo

O `eww.yuck.tpl` declara as variáveis no topo. `deflisten` mantém um processo vivo que emite uma linha a cada evento; `defpoll` executa um comando periodicamente (`:run-while` suspende a coleta quando a condição é falsa).

| Variável | Tipo / origem | Frequência | Custo e observações |
|---|---|---|---|
| `ws` | `deflisten` `eww/scripts/workspaces.sh` | por evento do bspwm (`desktop node_add node_remove node_transfer node_state`) | baixo: 2 chamadas `bspc` por evento, sem `jq` (de propósito, para a bolinha acompanhar na hora) |
| `focus` | `deflisten` `eww/scripts/focus.sh` | por evento (`node_focus desktop_focus node_remove node_add`) **e** um laço `sleep 1` | médio: a cada segundo roda `bspc query` + `xdotool getwindowname` (para pegar mudança de título, p. ex. aba do navegador). Só reemite se o JSON mudou. É declarada sempre, mesmo com o módulo `title` desligado (se o eww a suspende nesse caso: não verificado) |
| `vol` | `deflisten` `serp audio watch --json` | por evento de áudio | baixo (um processo `serp`) |
| `dev` | `defpoll` `serp dev bar` | `dev.interval` s (mín. 2; padrão 5); `:run-while` só se algum de git/containers/ports/vpn/disks estiver ligado | médio/alto conforme os módulos: cada um consulta o sistema (docker/podman, portas, NetworkManager, discos). Por isso vêm **desligados** |
| `clock` | `defpoll` `date` | 1 s | baixo (1 processo/s); `%H` ou `%I` conforme `bar.clock_24h` |
| `sys` | `defpoll` `eww/scripts/sys.sh` | 5 s | **o mais caro**: vários `nmcli`, `bluetoothctl`, `dunstctl`, `jq` por execução (rede, sinal, SSID, bluetooth, bateria, DND, caffeine) |
| `kb` | `defpoll` `setxkbmap -query \| awk` | 1 s | baixo, mas 2 processos por segundo, sempre |
| `player` | `defpoll` `playerctl status` | 2 s | baixo; define o estado ▶/⏸ e a classe `idle` |
| `weather` | `defpoll` `serp weather` | `weather.interval_min` min (mín. 1; padrão 15); `:run-while` só se o módulo (ou o canvas) usa e `weather.enabled` | baixo (usa cache `~/.cache/bspwm-serp/weather.json`) |
| `stats` | `defpoll` `eww/scripts/stats.sh` | 3 s; `:run-while` = canvas com estatísticas **ou** (barra horizontal em ilhas com `sysmon`) | médio: `stats.sh` amostra `/proc/stat` com `sleep 0.5`, roda `free`, `df`, `jq` |
| `cdate` | `defpoll` `date` | 60 s | desprezível |
| `nowplaying` | `defpoll` `eww/scripts/media.sh` | 2 s; `:run-while` = canvas com música **ou** (horizontal em ilhas com `media`) | baixo: 2–3 chamadas `playerctl` |

Os `:run-while` vêm de `render.rs`: `run_dev`, `run_weather`, `cv_run_stats`, `cv_run_media`. Resumo prático: com tudo no padrão, a barra gera dezenas de processos curtos por minuto (principalmente `sys` e `kb`); desligar `sysmon`, `media` e os módulos de dev elimina as coletas extras.

### 3.2 Widgets e geração do `eww.yuck`

`serp/src/render.rs`:

1. `vars()` monta um mapa `chave → texto` (cores do `Palette`, medidas, `show_*`, ícones…).
2. `fill()` substitui cada `{{chave}}` do template. **Chave desconhecida é erro**: o `serp apply` falha *antes* de gravar (nada fica pela metade).
3. `write_all()` só regrava os arquivos cujo conteúdo mudou.

Variáveis específicas da barra (em `render.rs::vars`):

| Variável do template | De onde vem |
|---|---|
| `{{o}}` | `"v"` para `left`/`right`, `"h"` para `top`/`bottom` |
| `{{bar_anchor}}`, `{{bar_x}}`, `{{bar_y}}`, `{{bar_w}}`, `{{bar_h}}`, `{{bar_side}}`, `{{bar_reserve}}` | geometria: margem `bar.margin`, espessura `bar.width`, comprimento `bar.length` (%, travado em 10–100); `bar_reserve = margin + width` px (struts) |
| `{{bar_widget}}` | `bar-islands` ou `bar` conforme `bar.style` |
| `{{center_attr}}`, `{{fill_attr}}`, `{{start_attr}}`, `{{end_attr}}` | alinhamentos `:halign`/`:valign` conforme a orientação |
| `{{show_<módulo>}}` | `true`/`false` de `bar.modules.*` (o clima também exige `weather.enabled`) |
| `{{ws_class}}`, `{{ws_label}}` | `bar.workspace_style`: `numbers` → classe `num` e rótulo com o número |
| `{{ramp_wifi}}` etc., `{{ic_*}}` | ícones por nível (`icons.rs`); `icons::yuck_safe` remove `"`, `\` e quebras de linha |
| `{{battery_icon}}` / `{{battery_circle}}` | `bar.battery_style` (`icon` ou `circle`); `{{bat_low}}` = `battery.low` |

Geometria por posição (`render.rs`): `left` → âncora `left center`, offset +margem; `right` → `right center`, offset **negativo** (no eww/X11 o offset é medido para fora a partir de âncora direita/base); `top` → `top center`; `bottom` → `bottom center`, offset negativo.

A janela:

```yuck
(defwindow topbar
  :monitor 0
  :geometry (geometry :x … :y … :width … :height … :anchor …)
  :stacking "fg"
  :windowtype "dock"
  :reserve (struts :side "<lado>" :distance "<margem+espessura>px")
  ({{bar_widget}}))
```

`:monitor 0` é só o padrão do arquivo; o monitor real é passado por `--screen` no `eww open` (§3.3). Como é `dock` com `struts`, o bspwm reserva o espaço — por isso o `bspwmrc` mantém `*_padding 0`.

### 3.3 `scripts/bar.sh`: como a barra abre e reabre

`bar.sh` é chamado pelo `bspwmrc`, por `Super+Shift+R`, e pelo `serp apply` quando `eww.yuck`/`vars.scss` mudam (exceto troca só de cores, que usa `eww reload`; ver §3.5). Sequência exata:

```
1. lê bar.enabled, canvas.enabled, bar.monitor, canvas.monitor via `serp get`
2. eww -c ~/.config/bspwm-serp/eww kill ; sleep 0.3        ← mata o daemon anterior
3. zera top/right/bottom/left_padding de todos os monitores ← o bspwm não devolve o padding de docks que sumiram
4. se nem barra nem canvas estão ligados: sai
5. eww daemon                                              ← UM único daemon
6. espera `eww ping` responder (até 360 × 0,25 s ≈ 90 s; cada ping com timeout 2 s); se não responder: exit 1
7. para cada monitor alvo: eww open topbar --screen N --id barN
8. (canvas) eww open canvas --screen N --id canvasN ; xdotool windowlower nas janelas "Eww - canvas"
```

Por que **não pode haver dois daemons eww**: o próprio script avisa que `eww open` sem daemon pronto sobe um *segundo* servidor e os dois travam. Por isso (a) o primeiro passo é `kill`, (b) o `daemon` é lançado explicitamente e (c) só se abre janela depois de o `ping` responder. A espera é longa porque o GTK só inicia quando o X está utilizável (com o VT do X em segundo plano ele bloqueia até você voltar). **Nunca** rode `eww open topbar` à mão com a barra fechada; use `scripts/bar.sh`.

Monitores (`targets`): índices como o eww/GDK numera (ordem de `xrandr --listmonitors`): `bar.monitor = primary` (padrão; o marcado com `*`, ou `0`), `all` (todos) ou um número. O canvas aceita `primary` ou número (`all` vira `primary`).

**`setsid -f` nos cliques.** O eww encerra os processos filhos de longa duração iniciados por cliques; um painel gráfico aberto direto pelo `:onclick` morreria junto ou ficaria preso ao eww. Por isso, no template, os painéis (`serp power`, `serp overview`, `serp media`, `serp net wifi`, `serp net bt`) são lançados com `setsid -f …`, que os desanexa do eww. Ao criar um clique que abre algo persistente, use o mesmo padrão. (O `bar.sh` e o `settings-term.sh` também usam `setsid -f` ao lançar terminais/daemons.)

### 3.4 Esconder em tela cheia (`serp/src/barfs.rs`)

A barra é `dock` com *struts*; desmapeá-la mudaria o layout das janelas. Em vez disso, o daemon `serp barfs` (iniciado pelo `bspwmrc` e por `serp apply` via `barfs::start`, sem duplicar: `pgrep -f "serp barfs"`) joga a janela da barra para o **fundo da pilha** (`StackMode::BELOW`) quando o monitor dela tem uma janela `.fullscreen` no desktop em foco, e a devolve ao topo (`ABOVE`) depois.

- Encontra as janelas cujo nome começa com `Eww - topbar` (X11 via `x11rb`) e o monitor de cada uma pelo centro da janela.
- Reage aos eventos `bspc subscribe node_state node_focus node_add node_remove node_transfer desktop_focus monitor_focus monitor_geometry` (agrupa rajadas com 25 ms) e reconfere a cada **3 s** (a barra pode ter sido reaberta).
- Termina sozinho quando o `bspc subscribe` fecha (o bspwm saiu). Depuração: `SERP_BARFS_DEBUG=1 serp barfs`.

### 3.5 Recarga ao aplicar

Em `apply.rs`: se `eww/eww.yuck` ou `eww/vars.scss` mudaram, chama-se `scripts/bar.sh` (reabre tudo). Exceção: na troca de wallpaper com dissolução (`soft`) em que só as cores mudaram (`vars.scss`), tenta `eww -c <raiz>/eww reload` (com `XDG_SESSION_TYPE=x11`) para recarregar o CSS sem fechar a barra; se falhar, cai no `bar.sh`.

### 3.6 Estilo (SCSS)

`eww/eww.scss` é estático e começa com `@import "vars.scss";` (o comentário do cabeçalho do arquivo ainda diz `colors.scss`, resquício). `vars.scss` (gerado de `vars.scss.tpl`) define as cores Material (`$bg`, `$surface`, `$surface-hi`, `$text`, `$subtext`, `$outline`, `$primary`/`on-primary`, `$secondary`, `$tertiary`, `$error`…), `$bar-opacity`, `$pill-opacity`, `$ws-ms`, `$ws-curve` (animação da bolinha, igual à do deslize), `$bar-radius`, `$bar-width`, `$font`, `$font-size`, `$cv-scale`, `$cv-opacity`. A fonte de ícones é `$icon-font: "Symbols Nerd Font Mono", "JetBrainsMono Nerd Font", $font, monospace` (definida no próprio `eww.scss`). Classes principais: `.bar`, `.ibar`, `.pill` (+ `.pill.wsp`, `.pill.sysmon`…), `.btn`, `.ws-dot` (`.focused`, `.occupied`, `.empty`, `.num`), `.ring-box`/`.bat-prog` (anel de bateria), `.cv-*` (canvas). As classes de estado vêm do yuck (`on`/`off`, `charging`/`low`, `idle`).

## 4. Arquivos, estado e cache

| Arquivo | Tipo | Observação |
|---|---|---|
| `serp/templates/eww.yuck.tpl` | template (editar aqui) | embutido no binário (`include_str!`): recompile |
| `serp/templates/vars.scss.tpl` | template | idem |
| `eww/eww.yuck`, `eww/vars.scss` | **gerados** | não edite |
| `eww/eww.scss` | manual | estilo; lido pelo eww a cada abertura/`reload` |
| `eww/scripts/{workspaces,focus,sys,stats,media,ws-scroll}.sh` | manual | dados e rolagem |
| `scripts/bar.sh` | manual | abre/reabre; `scripts/toggle.sh` (rádios), `scripts/settings-term.sh` |
| `serp/src/barfs.rs` | código | esconder em tela cheia |
| `$XDG_RUNTIME_DIR/serp-ws-scroll` | efêmero | carimbo do último evento de rolagem (180 ms) |
| `~/.local/state/bspwm-serp/caffeine` | estado | PID lido por `sys.sh` (flag caffeine) |
| `~/.cache/bspwm-serp/weather.json` | cache | clima |

## 5. Configuração e personalização

Seção **Barra** do configurador (`schema.rs`); padrões de `impl Default for Bar` e `Modules` em `config.rs`.

| Campo | Padrão | Faixa / valores |
|---|---|---|
| `bar.enabled` | `true` | bool |
| `bar.preset` | `ilhas` | `ilhas minimalista compacta flutuante vidro cheia` |
| `bar.position` | `left` | `left right top bottom` |
| `bar.monitor` | `primary` | `primary all 0 1 2` |
| `bar.width` (espessura) | 44 | 28–96 px (passo 2) |
| `bar.length` | 98 | 30–100 % (o render trava em 10–100) |
| `bar.margin` | 8 | 0–40 px |
| `bar.opacity` | 88 | 0–100 % (só no `solid`) |
| `bar.radius` | 18 | 0–40 px |
| `bar.style` | `islands` | `islands solid` |
| `bar.island_opacity` | 92 | 30–100 % (só no `islands`) |
| `bar.battery_style` | `circle` | `circle icon` |
| `bar.workspace_style` | `dots` | `dots numbers` |
| `bar.clock_24h` | `true` | bool |
| `bar.show_seconds` | `true` | bool |
| `bar.ws_anim_ms` | 140 | 0–600 ms (0 = instantâneo) |
| `dev.interval` | 5 | 2–60 s |
| `weather.enabled` / `interval_min` | `false` / 15 | bool / 5–180 min |
| `battery.low` | 20 | limiar (%) da cor "baixa" na barra |

**Módulos** (`bar.modules.*`, todos bool): ligados por padrão — `power settings workspaces media clock weather keyboard network bluetooth volume battery title sysmon`; desligados — `git containers ports vpn disks resources`. Observações verificadas: `weather` só aparece com `weather.enabled = true` (desligado por padrão); `battery` só aparece se existir `/sys/class/power_supply/BAT*` (`sys.hasbat`); `title` e `sysmon` só existem no estilo `islands` em barra **horizontal**; `settings` fica dentro da pílula de energia; módulos de dev têm botões `dev` que só ficam coloridos (`on`) quando há algo (containers>0, portas>0…).

Ligar/desligar: `serp set bar.modules.<nome> true|false` (o `set` valida contra o `schema.rs` e, por padrão, já aplica; `--no-apply` só grava — ver [02-serp-cli.md](02-serp-cli.md)) ou pela aba Barra.

### Como criar um módulo novo (passo a passo)

Exemplo: módulo **uptime** (tempo ligado), em ilhas.

1. **Dado** — em `serp/templates/eww.yuck.tpl`, junto das outras variáveis, escolha o tipo pelo custo:
   ```yuck
   (defpoll uptime :interval "60s" :run-while {{run_uptime}} :initial ""
     `uptime -p | sed 's/^up //'`)
   ```
   Prefira `deflisten` quando existir um evento para escutar; use `defpoll` com `:run-while` para não gastar CPU com o módulo desligado. Se o comando for longo, crie `eww/scripts/uptime.sh` (e `chmod +x`; o `install.sh` já faz `chmod +x eww/scripts/*.sh`) e chame por `$HOME/.config/bspwm-serp/eww/scripts/uptime.sh`.
2. **Widget** — defina `(defwidget uptimew [] (label :text uptime))`. Use `{{o}}` para a orientação e `{{center_attr}}` para alinhar. Se houver clique que abra algo persistente, use `setsid -f` (§3.3).
3. **Encaixe** — no `bar-islands`, uma pílula: `(box :visible {{show_uptime}} (pill :cls "uptimep" (uptimew)))` no grupo desejado (início/centro/fim); no `bar` (solid), um `(box :visible {{show_uptime}} (uptimew))`. Se só fizer sentido na horizontal: `:visible {"{{o}}" == "h" && {{show_uptime}}}`.
4. **Campo de configuração** — `serp/src/config.rs`: `pub uptime: bool` em `struct Modules` e `uptime: false` em `impl Default for Modules` (o `#[serde(default)]` mantém `settings.toml` antigos válidos).
5. **Schema** — `serp/src/schema.rs`, seção "Barra": `f!("bar.modules.uptime", "Módulo: uptime", Bool, "", "Tempo ligado"),`.
6. **Variáveis do render** — `serp/src/render.rs`, em `vars()`: acrescente `("uptime", mo.uptime)` à lista que gera `show_*` e `put("run_uptime", b(mo.uptime));` perto de `run_dev`. (Esquecer qualquer `{{chave}}` faz o `serp apply` falhar com `variável desconhecida 'run_uptime'`, o que é bom: nada é gravado.)
7. **Estilo** — em `eww/eww.scss`, por exemplo `.pill.uptimep { … }` (veja `.pill.weatherp` como modelo); cores via variáveis `$…`.
8. **Presets** — se algum preset de barra deve desligá-lo (como o `minimalista`), edite `Bar::with_preset` em `config.rs`.
9. **Compilar e testar** — `cd serp && cargo build --release && cargo test`, depois `serp set bar.modules.uptime true` (aplica). Confira `eww/eww.yuck` (o bloco aparece e os `{{…}}` sumiram) e `eww -c ~/.config/bspwm-serp/eww logs` para erros de Yuck.
10. **Documentação** — acrescente o módulo às tabelas desta seção e da §2.

Dicas de Yuck: aspas internas precisam de `\"` dentro de strings; strings de ícones passam por `icons::yuck_safe`; expressões `{ ... }` aceitam ternário (`cond ? a : b`) e acesso a JSON (`sys.net`) quando a variável é um objeto JSON (o eww converte automaticamente).

## 6. Instalação e dependências

Componente `barra` (`eww`, `jq`) e, para a CLI que alimenta os módulos, `central`/`rede`/`audio` conforme o uso (`nmcli`, `bluetoothctl`, `playerctl`, `wpctl`/`pactl`, `dunstctl`). Também `xdotool` (título da janela e canvas), `xrandr`, `setxkbmap`.

```bash
./install.sh --component barra --deps
./install.sh --component barra --check
```

| | Arch | Debian/Ubuntu | Fedora |
|---|---|---|---|
| eww | `eww` (AUR, via `yay`/`paru`) | compilar com cargo | compilar com cargo |
| jq | `jq` | `jq` | `jq` |

Compilar o eww à mão (o que o `install.sh --deps` faz fora do Arch; **Debian/Fedora nunca testados**; exige `libgtk-3-dev libgdk-pixbuf-2.0-dev libglib2.0-dev` / `gtk3-devel gdk-pixbuf2-devel glib2-devel`):

```bash
cargo install --locked --git https://github.com/elkowar/eww --tag v0.5.0 \
  --no-default-features --features x11 eww
```

O instalador fixa `EWW_TAG="v0.5.0"` (a versão para a qual a barra foi escrita) e só X11. `--component barra --deps` **não** compila o eww (só avisa); use `./install.sh --deps` completo. Detalhes em [05-instalacao.md](05-instalacao.md). Fonte de ícones: uma Nerd Font (`Symbols Nerd Font Mono`).

## 7. Solução de problemas

| Sintoma | Causa provável | O que fazer |
|---|---|---|
| Barra não aparece no login | eww ausente, ou o `ping` não respondeu em ~90 s | `eww --version`; rode `scripts/bar.sh` num terminal e veja a saída; `serp doctor` |
| Duas barras / barra travada | dois daemons eww (alguém rodou `eww open` à mão) | `eww -c ~/.config/bspwm-serp/eww kill; pkill -x eww`, depois `scripts/bar.sh` |
| Clique abre painel que fecha logo | painel iniciado sem `setsid -f` | desanexe o comando com `setsid -f` (§3.3) |
| Ícones viram quadrados | falta Nerd Font | `./install.sh --deps` (não-Arch) ou instale `ttf-nerd-fonts-symbols-mono` |
| Janelas passam por baixo da barra / sobra espaço fantasma | struts antigos | `scripts/bar.sh` zera os paddings; ou `bspc config -m <mon> left_padding 0` |
| Mudei `eww.yuck` à mão e sumiu | arquivo gerado é sobrescrito | edite `serp/templates/eww.yuck.tpl`, recompile, `serp apply` |
| `serp apply`: `variável desconhecida 'xyz'` | `{{xyz}}` no template sem `put` no `render.rs` | acrescente a variável em `render.rs::vars` |
| Módulo de clima não aparece | `weather.enabled=false` (padrão) | `serp set weather.enabled true` |
| Barra continua visível sobre vídeo em tela cheia | `serp barfs` não está rodando | `pgrep -f "serp barfs"`; `serp apply` o reinicia (`barfs::start`) |
| Título da janela não atualiza / barra "pesada" | laço de 1 s do `focus.sh`, `sys.sh` a cada 5 s | desligue módulos que não usa (`sysmon`, `media`, dev) |
| Barra no monitor errado | `bar.monitor` e a numeração do eww diferem do bspwm | use `all` ou o índice de `xrandr --listmonitors` |
| Barra horizontal sem título/CPU | só existem em `islands` + horizontal | `bar.style islands` e `bar.position top|bottom` |
| Deslize de workspace e bolinha desencontrados | `bar.ws_anim_ms` vs `motion.workspace_ms` | ajuste `bar.ws_anim_ms` (a bolinha tem tempo próprio) |

## 8. Testes e desenvolvimento

- Ciclo curto: editar template → `cd serp && cargo build --release` → `serp apply` → olhar `eww/eww.yuck`.
- `cargo test` (em `serp/`) cobre ícones (`icons.rs`), temas, presets etc.; não há teste do `eww.yuck.tpl` em si além do erro de `fill` para variável desconhecida. Gere sem recarregar a sessão: `SERP_NO_RELOAD=1 serp apply`.
- Abrir só o SCSS novo: edite `eww/eww.scss` e rode `eww -c ~/.config/bspwm-serp/eww reload` (não exige recompilar).
- Scripts de dados são independentes: `bash eww/scripts/sys.sh` imprime o JSON; `bash eww/scripts/stats.sh`; `bash eww/scripts/workspaces.sh` (fica escutando).
- Depuração da tela cheia: `SERP_BARFS_DEBUG=1 serp barfs`.
- Inconsistências conhecidas (só documentadas, não corrigidas): cabeçalho de `eww.scss` cita `colors.scss`; `focus.sh` é executado mesmo com o módulo `title` desligado.

## Veja também

- [01-arquitetura.md](01-arquitetura.md) · [03-configuracao.md](03-configuracao.md) (canvas, ícones)
- [05-instalacao.md](05-instalacao.md) — compilação do eww
- [06-sessao-bspwm.md](06-sessao-bspwm.md) — ordem de início, struts e `bspwmrc`
- [08-central-de-controle.md](08-central-de-controle.md) · [09-audio-equalizador.md](09-audio-equalizador.md) · [10-wifi-bluetooth.md](10-wifi-bluetooth.md) · [11-menu-de-energia.md](11-menu-de-energia.md) · [12-visao-geral-e-alt-tab.md](12-visao-geral-e-alt-tab.md) — painéis abertos pela barra
- [17-referencia-de-arquivos.md](17-referencia-de-arquivos.md) · [18-solucao-de-problemas.md](18-solucao-de-problemas.md)
