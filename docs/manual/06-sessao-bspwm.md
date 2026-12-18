# 06 — Sessão bspwm: login, atalhos, picom, regras e monitores

Este manual descreve o que acontece quando você entra na sessão "bspwm" do Nori: a ordem do `bspwm/bspwmrc`, como o `sxhkd` recebe os atalhos (registro em `serp/src/keybinds.rs`), como o `picom` é configurado e animado (`serp/src/motion.rs`, `picomx.rs`, `ws.rs`), regras por aplicativo, autostart e gerenciamento de monitores (`serp/src/display.rs`).

**Índice**

1. [Visão geral](#1-visão-geral)
2. [Como usar](#2-como-usar)
3. [Como funciona por dentro](#3-como-funciona-por-dentro)
4. [Arquivos, estado e cache](#4-arquivos-estado-e-cache)
5. [Configuração e personalização](#5-configuração-e-personalização)
6. [Tabela de atalhos padrão](#6-tabela-de-atalhos-padrão)
7. [Instalação e dependências](#7-instalação-e-dependências)
8. [Solução de problemas](#8-solução-de-problemas)
9. [Testes e desenvolvimento](#9-testes-e-desenvolvimento)

---

## 1. Visão geral

A sessão é um bspwm comum cujo `bspwmrc` é pequeno e delega ao `serp` tudo o que é configurável:

| Peça | Papel | Quem escreve a configuração |
|---|---|---|
| `bspwm` | gerenciador de janelas em árvore | `bspwm/bspwmrc` (fixo) + `generated/bspwm.sh` (gerado) |
| `sxhkd` | atalhos de teclado/mouse | `sxhkd/sxhkdrc` (**gerado** pelo `serp`) |
| `picom` | sombras, cantos, blur, animações | `picom/picom.conf` (**gerado**) |
| `dunst` | notificações | `dunst/dunstrc` (**gerado**) — ver [15](15-notificacoes-e-launcher.md) |
| `eww` | barra | `scripts/bar.sh` — ver [07](07-barra-eww.md) |

Regra de ouro: **não edite os arquivos gerados** (têm cabeçalho "GERADO pelo serp"); mude `settings.toml` (pelo configurador ou por `serp set`) ou o template/código que os produz. O `serp apply` regrava só o que mudou e recarrega o que estiver rodando.

## 2. Como usar

### Mudar um atalho

```bash
serp keys list                              # id, combinação, descrição (* = personalizado)
serp keys set terminal "super + Return"     # grava em settings.toml, regera e envia SIGUSR1 ao sxhkd
serp keys reset terminal
```

Também é possível editar pela aba de atalhos do configurador (ver [02b-serp-tui.md](02b-serp-tui.md)); o `tui.rs` usa `keybinds::conflicts` para marcar colisões.

### Ligar/desligar animações

`Super+Ctrl+A` (`serp motion toggle`) alterna **todas** as animações — é a "saída de emergência" descrita no schema. Presets: `serp motion preset NOME` (ou o campo `motion.preset`; o texto de ajuda do `main.rs` omite `fluida`, mas ela está em `MOTION_PRESETS`); `serp motion status` mostra o estado.

### Monitores e projetor

```bash
serp display list                  # saídas detectadas e configuração atual
serp display mirror                # duplica (projetor)
serp display extend                # cada monitor à direita do anterior
serp display external | internal   # só o externo / só o interno
serp display only NOME
serp display set HDMI-A-0 scale 150      # campos: enabled primary mode rate scale rotate position
serp display apply --dry-run       # mostra o comando xrandr sem executar
```

`Super+Shift+P` abre o menu rápido (rofi): duplicar, estender para a direita, só externo, só interno, reaplicar.

### Recarregar

`Super+Shift+R` roda `scripts/bar.sh` (reabre a barra) e `pkill -USR1 -x sxhkd` (relê o sxhkdrc). Não relê o `bspwmrc`; para isso use `bspc wm -r` ou relogue.

## 3. Como funciona por dentro

### 3.1 O que roda no login, em ordem (`bspwm/bspwmrc`)

```
bspwmrc
 1. SERP=~/.config/bspwm-serp; PATH += ~/.local/bin:~/.cargo/bin; XDG_SESSION_TYPE=x11
 2. serp safe-boot            ← recupera settings.toml quebrado; sem o binário: exec bspwm/fallback.sh
 3. serp wallpaper boot       ← define o wallpaper e roda `serp apply` (gera picom, eww, sxhkdrc…)
 4. serp display boot         ← aplica o layout de monitores salvo e inicia o vigia de hotplug
 5. monitores/workspaces      ← 10 workspaces no principal (ou "split" entre monitores)
 6. bspc config …             ← geometria, foco/mouse, cores padrão
 7. bash generated/bspwm.sh   ← valores do settings (gap, borda, cores, regras por app, cursor)
 8. bspc rule -a …            ← regras fixas (Pavucontrol, Eww, PiP…)
 9. setxkbmap -model abnt2 -layout br; xset r rate 600 25; xsetroot -cursor_name left_ptr
10. dbus-update-activation-environment --systemd DISPLAY XAUTHORITY
11. sxhkd -c sxhkd/sxhkdrc    ← (ou bspwm/fallback-sxhkdrc se o sxhkdrc estiver vazio/ausente)
12. picom --config picom/picom.conf -b
13. dunst -conf dunst/dunstrc
14. polkit-gnome, nm-applet --indicator, xss-lock -l -- scripts/lock.sh  (só se ainda não rodam)
15. bash generated/autostart.sh   ← apps do usuário
16. scripts/bar.sh &          ← barra/canvas do eww
17. serp barfs &              ← esconde a barra em tela cheia
18. se algo essencial falhou: notify-send crítico ("serp: falha no login …")
```

Pontos importantes (todos verificados no `bspwmrc`):

- **À prova de falha**: `serp safe-boot` (`serp/src/doctor.rs::safe_boot`) valida o TOML; se estiver inválido, copia o arquivo ruim para `settings.quebrado-<data>.toml`, restaura o backup mais recente legível (ou apaga o arquivo e volta ao padrão) e notifica. Se `bin/serp` não existe, `bspwm/fallback.sh` sobe um desktop mínimo (10 workspaces, `sxhkd` com `fallback-sxhkdrc`, primeiro terminal entre `ghostty kitty alacritty xterm`).
- **Fallback de atalhos** (`bspwm/fallback-sxhkdrc`): `Super+Return`/`Super+T` terminal, `Super+Q` fechar, `Super+H/J/K/L` foco, `Super+1-9,0` workspaces, `Super+Shift+R` `bspc wm -r`, `Super+Shift+E` `bspc quit`.
- **Workspaces**: lê `display.workspaces`; em `split` com mais de um monitor, divide os 10 workspaces entre eles (numeração global, 1-5 / 6-10…). Em `primary`, o principal fica com `1…10` e os demais com um desktop chamado pelo nome do monitor.
- **Geometria fixa** do `bspwmrc`: `split_ratio 0.50`, `automatic_scheme longest_side`, `initial_polarity second_child`, `borderless_monocle true`, `gapless_monocle false`, `pointer_modifier mod4` (`Super`+botão 1 move, botão 3 redimensiona pelo canto), `click_to_focus button1`, `pointer_follows_focus false`.
- **Gerado** (`serp/templates/bspwm.sh.tpl` → `generated/bspwm.sh`): `border_width`, `window_gap`, `focus_follows_pointer`, cores das bordas (`primary`, `outline`, `surface_hi`, `tertiary`), as regras por app (`{{bspc_rules}}`) e o cursor (`xrdb -merge` se `appearance.cursor_theme` ≠ `default`). É reaplicado a cada `serp apply` (`bash generated/bspwm.sh`).
- **Regras fixas** do `bspwmrc`: `Pavucontrol`, `Nm-connection-editor`, `Blueman-manager`, `Polkit-gnome-authentication-agent-1`, `Gcr-prompter` flutuantes e centralizados; `Xmessage` flutuante; `*:*:Picture-in-Picture` flutuante e *sticky*; `Eww` com `layer=above manage=off`.
- Teclado fixo: `setxkbmap -model abnt2 -layout br` — **não é configurável pelo settings** (edite o `bspwmrc` se usar outro layout).

### 3.2 Atalhos: registro `BINDS` → `sxhkdrc`

`serp/src/keybinds.rs` define `pub const BINDS: &[Bind]` com `{ id, group, desc, key, cmd }` (macro `b!`). `render_sxhkdrc(&Settings)` percorre `BINDS` na ordem e escreve, para cada um:

```
# <desc>
<combinação efetiva>
	<comando>
```

- A **combinação efetiva** é `key_of`: o valor de `[keybinds]` no `settings.toml` (chave = `id`) ou o padrão `key`.
- No comando, `{terminal}`, `{files}` e `{browser}` são trocados por `terminal.command`, `apps.file_manager` e `apps.browser`.
- A cada mudança de `group` imprime um cabeçalho `# ── Grupo ──`; como `BINDS` intercala grupos (Programas/Sessão/Dev/Workspaces…), o mesmo grupo pode aparecer em vários cabeçalhos.
- **Deslize de workspace**: com `appearance.animations && motion.workspace` e picom **Stock** (`picomx::detect()`), os binds `ws_goto`, `ws_prev`, `ws_next`, `ws_wheel` e `ws_send_wheel` passam a chamar `serp ws …` (que marca janelas para o picom). Sem deslize, `ws_wheel`/`ws_send_wheel` ainda usam `serp ws {prev,next} --drop-late` para descartar giros em excesso da roda.
- **Padrões `{a,b}`**: binds cujo `key` contém `{` (`focus_dir`, `swap_dir`, `resize_dir`, `presel_dir`, `ws_goto`, `ws_send`, `ws_wheel`, `ws_send_wheel`) são "padrões" (`is_pattern`): só o **modificador** é remapeável; as teclas entre chaves casam com as chaves do comando.
- **Conflitos**: `conflicts(s, id)` compara `normalize(key)` (minúsculas, sem espaços em torno de `+`) com todos os outros binds. `serp keys set` imprime `aviso: mesma combinação de: …` mas **grava mesmo assim**; o TUI marca em destaque. Nada impede dois binds iguais — o comportamento do sxhkd com duas combinações iguais não foi verificado; evite duplicatas.
- Recarga: `serp apply` envia `pkill -USR1 -x sxhkd` quando o `sxhkd/sxhkdrc` mudou (`apply.rs`).

### 3.3 picom

`render.rs::outputs` escolhe o template pelo "sabor" do picom (`picomx::detect`):

| Sabor | Detecção (`picomx::classify`) | Template | Animações |
|---|---|---|---|
| **Stock** (picom v12/v13, yshui) | padrão (e quando não há picom) | `picom.conf.tpl` (sintaxe `rules:`) | scripts de animação por regra |
| **FtLabs** (fork `picom-ftlabs-git`) | `picom --help` contém `--animation-stiffness` ou `--animation-for-open-window` | `picom-ftlabs.conf.tpl` (opções antigas) | física de mola (`motion::ftlabs_block`) |

`SERP_PICOM_FLAVOR=stock|ftlabs` força o sabor e `SERP_PICOM_BIN` troca o executável consultado (testes). O fork **ignora `rules:` em silêncio**, por isso há dois arquivos. O deslize de workspace **só existe no Stock**.

Estrutura do `picom.conf.tpl`: sombras (`shadows`, `shadow_radius`), `fading = false` (abrir/fechar/foco são das animações), `corner-radius`, `blur-method` (`dual_kawase` ou `none`), `backend = "glx"` (troque para `egl` se falhar), `vsync`, e a lista `rules:` com, nesta ordem: dock/desktop/Eww sem sombra/blur/canto; popups sem sombra; blur nas janelas normais/diálogos; Rofi/Dunst sem canto; `{{inactive_rule}}` (opacidade das inativas); `{{app_rules}}` (opacidade por app); `{{anim_rule}}` (animações); e por último a regra `SerpLock` (tela de bloqueio sempre opaca, com `{{lock_anim}}`). O canvas "ver através" (`canvas.see_through`) desliga o blur de propósito.

**Animações por regras (`motion::rules`)** — com `appearance.animations` desligado devolve vazio. Gera, em ordem: janelas `window_type = 'normal'` (abrir/mostrar, fechar/esconder, geometria, foco); a variante `normal && fullscreen` (animação de tela cheia); popups (`Rofi`, `Dunst`, tooltip, diálogo, utility, e menus se `menu_roll` desligado); duas regras de deslize de workspace (`slide_rule(m, 1)` avançando e `(m, 2)` voltando); `menu_roll_rule` (experimental) e `lock_rule`.

**Presets de movimento** (`config.rs::MOTION_PRESETS`, `Motion::from_preset`; `serp motion preset NOME` ou `motion.preset`): `nenhuma` · `sutil` · `suave` (padrão: é a base `from_preset`) · `fluida` · `elastica` · `rapida` · `hyprland`. Valores-base (preset `suave`): curva `ease-out`, `speed` 100, abrir 220 ms (zoom a 90 %), fechar 160 ms, geometria 280 ms, tela cheia 800 ms (curva `hypr-overshot`), foco 180 ms, workspace 300 ms (estilo `slide`), popups 180 ms. Variantes (diferenças verificadas):

| Preset | Diferenças principais |
|---|---|
| `nenhuma` | `open/close/geometry/focus/workspace/popups/menu_roll/lock` desligados; `appearance.animations = false` |
| `sutil` | abrir/fechar/popups em `fade` (160/120/140 ms), geometria 200 ms, foco 150 ms, **sem** deslize de workspace |
| `fluida` | curva `pop`, `slide_px` 40, abrir 200 ms a 80 %, fechar 200 ms crescendo a 140 %, mola 120/12 sem clamp (outros campos: ver `config.rs`) |
| `elastica` | curva `overshoot`, abrir 340 ms a 70 %, geometria 420 ms, workspace 420 ms |
| `rapida` | curva `snappy`, abrir 120 ms, fechar 90 ms, geometria 150 ms, workspace 180 ms |
| `hyprland` | curva `hypr`, abrir 420 ms (80 %), fechar 260 ms (85 %), geometria 380 ms, workspace 460 ms |

Aplicar um preset (`Settings::apply_motion_preset`) substitui **todo** `[motion]`; editar qualquer parâmetro depois torna o preset "personalizado" (`matches_preset`).

**Curvas** (`motion::CURVES`): `ease-out pop ios hypr hypr-overshot ease ease-in-out snappy overshoot bounce linear custom`; `custom` usa `motion.bezier` como `x1,y1,x2,y2` (validado por `parse_bezier`, x em 0..1). Estilos de abrir/fechar (`STYLES`): `zoom fade slide-up slide-down slide-left slide-right`. Estilos de deslize de workspace (`WS_STYLES`): `slide slidevert slidefade slidevertfade zoom fade`.

### 3.4 Deslize de workspaces (`serp/src/ws.rs`)

O picom não conhece "direção" de workspace no bspwm. O truque:

```
tecla Super+3 ─► sxhkd ─► serp ws goto 3
   1. trava de arquivo ($XDG_RUNTIME_DIR/serp-ws<DISPLAY>.lock): uma troca por vez
   2. plan_wait: espera o deslize anterior (intervalo = workspace_gap_ms, ou duração+60 ms);
      se a fila passou de 500 ms troca SEM animar
   3. descobre direção (direction): 1 = avançando, 2 = voltando (ordem dos desktops do monitor)
   4. marca as janelas dos dois desktops (exceto ocultas e sticky) com a propriedade X _PICOM_SLIDE=1|2 (xprop)
   5. pausa workspace_settle_ms (até 300) para o picom reavaliar as regras
   6. bspc desktop -f <destino>
   7. agenda limpeza da marca (setsid sh -c "sleep …; xprop -remove _PICOM_SLIDE") e `pkill -CONT -x mpv`
```

Só desliza quando origem e destino estão no **mesmo monitor**; com `--move` leva a janela em foco junto; com `--drop-late` (roda do mouse) descarta giros a menos de 140 ms (`WHEEL_GAP_MS`). Se o wallpaper de vídeo está rodando, `vidwall::freeze_for` o congela durante a animação. Variáveis de depuração: `SERP_WS_DEBUG=1`. A bolinha de workspace da barra tem animação própria (`bar.ws_anim_ms`, ver [07](07-barra-eww.md)).

### 3.5 Regras por aplicativo e autostart

- **Regras** (`[[rules]]` no `settings.toml`, struct `Rule`): `class`, `opacity` (padrão 100; aceito 10–100), `state` (`tiled|floating|fullscreen`), `desktop` (`""` ou 1–10). Edição em linha: `Classe | 85 | floating | 3` (`lists::parse_rule`; opacidade, estado e workspace opcionais). A classe só aceita letras, números e `_ . - * :` (máx. 60) — descubra com `xprop WM_CLASS`.
  - `render_bspc_rules` → linhas `bspc rule -r 'C'; bspc rule -a 'C' state=… desktop='^N'` em `generated/bspwm.sh`.
  - `render_picom_rules` → regra `opacity = 0.NN` no picom Stock (só quando `opacity < 100`); `render_picom_opacity_legacy` faz o mesmo para o fork.
- **Autostart** (`[[autostart]]`, struct `AutoEntry { cmd, enabled }`): `render_autostart` escreve em `generated/autostart.sh` uma linha `pgrep -f -- 'cmd' >/dev/null || { cmd & }` por entrada habilitada — não repete o app se já estiver rodando. O `bspwmrc` executa o script em segundo plano.

### 3.6 Monitores (`serp/src/display.rs`)

- Fonte: `xrandr --query` (`query`/`parse`). Saída "interna" = nome começando com `eDP`, `LVDS` ou `DSI` (`Output::internal`).
- Configuração: `[[monitors]]` (`MonitorCfg`): `name`, `enabled`, `primary`, `mode` (`auto` ou `1920x1080`), `rate` (0 = automática), `scale` (%, via `xrandr --scale`), `rotate` (`normal|left|right|inverted`), `position` (`auto`, `right-of:NOME`, `left-of:`, `above:`, `below:`, `same-as:NOME` = espelho, `abs:X,Y`). `[display]`: `on_connect` (`extend|mirror|nothing`, padrão `extend`), `hotplug` (padrão `true`), `workspaces` (`primary|split`, padrão `primary`).
- `parse` guarda a **rotação** de cada saída (`left/right/inverted`) e a taxa atual (a marcada com `*`): a geometria do xrandr é lógica, então `snapshot` grava o **modo físico** (girado de volta), a rotação, a taxa atual e a escala equivalente (100 = sem escala; o zoom inferido só é aproveitado se o modo físico bater).
- `plan(s, outs)` deriva tudo das saídas detectadas: modo **físico** pedido (precisa ser anunciado por aquela saída; senão vira problema e cai no preferido/atual/primeiro anunciado dela), taxa validada **para aquele modo e aquela saída** (a diferença 59,94 × 60 é preservada; pedido não anunciado vira problema e o modo segue sem `--rate`, nunca copiando Hz de outra tela), zoom de 50–400 % e posições em retângulos **lógicos** depois da rotação. Saída sem modos anunciados **não recebe nada** (nada de 1920×1080 inventado) e sai em `problems`.
- Relações (`right-of`, `left-of`, `above`, `below`, `same-as`) são resolvidas por **dependência**, não pela ordem da consulta: cada saída vem depois da que referencia; autorreferência, destino ausente/desligado e ciclo viram `problems` e a saída cai na posição automática. O mesmo vale com as saídas em qualquer ordem de enumeração.
- `plan` devolve `Plan { args, layout, problems }`; sem `[[monitors]]` ou sem saída conectada, `None`. `problems` não vazio = `apply`/presets/CLI recusam **antes** de chamar o xrandr. No espelho com resoluções diferentes, `--scale-from` cobre a área da referência.
- `apply`: pega a trava `state/display.lock` (duas operações ao mesmo tempo: a segunda recebe erro), aplica, **consulta de novo** e compara com `mismatches` (posição e tamanho lógico de cada saída planejada). Se o xrandr recusar ou o resultado não bater, devolve as telas ao estado anterior (`revert_to`) e diz se a reversão também falhou. Só no sucesso grava `display-last`. `SERP_DISPLAY_DRY=1` e `--dry-run` só imprimem: não chamam o xrandr nem pegam a trava.
- `commit(s, cfgs)`: operação **única** para CLI, TUI, menu e hotplug. Captura o estado real, exige ao menos uma saída conectada ligada, aplica/confere pelo `apply` e só então chama `Settings::save` (transação de `txn.rs`, com detecção de edição externa). Falha no apply: `[[monitors]]` do disco e da memória ficam como estavam. Falha ao gravar: as telas voltam ao estado anterior e o TOML fica intacto. Preferências de saídas ausentes são preservadas.
- **Confirmação de 15 s** (TUI): `display::start_confirm(ms)` grava o snapshot e um token em `state/display-confirm` e solta um vigia próprio (`serp display confirm-watch <token>`, oculto). Confirmar apaga o arquivo; um temporizador antigo vê token diferente e não toca nas telas; no prazo, o vigia replaneja o snapshot contra as saídas **conectadas naquele momento** (não ressuscita tela que sumiu) e reverte. Se a TUI morrer, ele continua. `SERP_NO_WATCHDOG=1` não o inicia (testes).
- **Presets**: `preset_extend`, `preset_mirror`, `preset_only`, `preset_internal`, `preset_external` (ajustam `[[monitors]]` e aplicam).
- **Hotplug**: `serp display watch` (iniciado por `display boot` e `serp apply` se `display.hotplug`) consulta o xrandr a cada **2 s**; ao mudar a assinatura, espera a topologia assentar (até 6 leituras, 700 ms entre elas, até duas consultas seguidas iguais — rajadas de dock viram um evento só), calcula os novos (`auto_configure`) e aplica via `commit`: **grava depois** de o xrandr aceitar e o resultado conferir; recusa vira notificação crítica, o TOML não muda e nenhuma janela é reorganizada. Na dúvida, fica no último estado válido. Depois espera 800 ms e chama `refresh_session` (`night::restart` + `bspc wm -r`). Se `hotplug` for desligado, o vigia sai sozinho.
- **`auto_configure`** nunca aponta uma saída para si mesma: a primeira tela de um desktop sem perfil fica em `position = "auto"` (e principal se for a única/o principal novo); as demais entram `right-of` a anterior (ou `same-as` o principal em `mirror`). Telas já ativas não são movidas.
- `display.workspaces = split` só vale após reiniciar o bspwm (o `bspwmrc` é quem divide): entre 2 e 10 telas distribui os 10 workspaces numerados; **acima de 10** (ou em `primary`) só a primeira recebe 1–10 e as demais um desktop com o nome do monitor (as teclas `Super+1…0` alcançam só os numerados).
- O X volta ao padrão a cada login, por isso `display boot` reaplica o layout salvo.

## 4. Arquivos, estado e cache

| Arquivo | Origem | Observação |
|---|---|---|
| `bspwm/bspwmrc` | manual | executável; ver §3.1 |
| `bspwm/fallback.sh`, `bspwm/fallback-sxhkdrc` | manual | modo de emergência |
| `serp/templates/bspwm.sh.tpl` → `generated/bspwm.sh` | gerado | gap, bordas, regras, cursor |
| `generated/bspwm-colors.sh` | presente em `generated/`; produtor não verificado | não é lido pelo `bspwmrc` |
| `sxhkd/sxhkdrc` | gerado (`keybinds::render_sxhkdrc`) | |
| `picom/picom.conf` | gerado (`picom.conf.tpl` ou `picom-ftlabs.conf.tpl`) | |
| `generated/autostart.sh` | gerado (`lists::render_autostart`) | |
| `settings.toml` | usuário/serp | `[keybinds]`, `[motion]`, `[[rules]]`, `[[autostart]]`, `[[monitors]]`, `[display]` |
| `~/.local/state/bspwm-serp/display-last` | `display::apply` | último comando xrandr |
| `$XDG_RUNTIME_DIR/serp-ws*.{lock,fired,wheel}`, `serp-ws-pending*` | `ws.rs` | controle do deslize (efêmeros) |

## 5. Configuração e personalização

Campos relevantes (padrões em `serp/src/config.rs`; faixas em `serp/src/schema.rs`):

| Campo | Padrão | Faixa/valores |
|---|---|---|
| `appearance.gap` | 10 | 0–60 px |
| `appearance.border_width` | 2 | 0–8 px |
| `appearance.corner_radius` | 16 | 0–30 px |
| `appearance.blur` / `blur_strength` | `true` / 6 | bool / 1–12 |
| `appearance.shadows` / `shadow_radius` | `true` / 24 | bool / 0–60 (passo 2) |
| `appearance.inactive_opacity` | 100 | 30–100 % |
| `appearance.focus_follows_mouse` | `true` | bool |
| `appearance.cursor_theme` / `cursor_size` | `default` (não altera) / 24 | 16–64 px |
| `appearance.animations` | `true` | bool (liga/desliga tudo) |
| `motion.preset` | `suave` | `nenhuma sutil suave fluida elastica rapida hyprland` |
| `motion.speed` | 100 | 25–300 % |
| `motion.workspace`, `workspace_ms` | `true`, 300 | 40–1500 ms |
| `motion.workspace_style` | `slide` | ver §3.3 |
| `motion.workspace_curve` | `follow` | `WS_CURVES` |
| `motion.workspace_gap_ms` | 0 (auto) | 0–1500 |
| `motion.workspace_settle_ms` | 60 | 0–300 (aumente se o deslize falhar às vezes) |
| `motion.spring_*` | 140 / 50 / 14 / `true` | só no fork picom-ftlabs |
| `display.on_connect` | `extend` | `extend mirror nothing` |
| `display.hotplug` | `true` | bool |
| `display.workspaces` | `primary` | `primary split` |
| `keybinds.<id>` | (padrão do `BINDS`) | sintaxe do sxhkd |

Padrões de `appearance.*`: `impl Default for Appearance` em `serp/src/config.rs`.

### Como adicionar um atalho novo

1. Em `serp/src/keybinds.rs`, acrescente em `BINDS` uma linha `b!("meu_id", "Grupo", "Descrição", "super + x", "comando")`. O `id` precisa ser único; use `{terminal}`, `{files}`, `{browser}` se quiser os apps configurados.
2. Para comandos do próprio projeto use o caminho absoluto `~/.config/bspwm-serp/…` como os demais.
3. `cd serp && cargo build --release` e `serp apply`: o `sxhkdrc` é regerado e o sxhkd recebe `SIGUSR1`.
4. Escolha uma combinação livre: `serp keys list | grep -i "super + x"`.
5. Se o atalho precisa de comportamento especial com o deslize de workspace, adicione um braço em `render_sxhkdrc` (`match (b.id, slide)`).

### Como alterar o picom

- Opções fixas (backend, vsync, sombras…): edite `serp/templates/picom.conf.tpl` (e `picom-ftlabs.conf.tpl` para o fork). Variáveis `{{nome}}` vêm de `render.rs::vars`; nome desconhecido faz o `serp apply` **falhar antes de gravar** (`render::fill`).
- Novo parâmetro configurável: campo em `config.rs`, entrada em `schema.rs`, `put("nome", …)` em `render.rs::vars` e `{{nome}}` no template.
- Nova animação/estilo: `serp/src/motion.rs` (`appear_script`, `geometry_script`, `slide_rule`…), cobertos por testes unitários no mesmo arquivo.
- Novo preset de movimento: braço em `Motion::from_preset` e nome em `MOTION_PRESETS`.

### Como alterar a sessão

- Passos no login: `bspwm/bspwmrc` (versionado; **não** é gerado). Valores configuráveis: `bspwm.sh.tpl`.
- Nova regra fixa de janela: linha `bspc rule -a …` no `bspwmrc` ou, para o usuário, `[[rules]]`.

## 6. Tabela de atalhos padrão

Extraída de `BINDS` em `serp/src/keybinds.rs` (70 entradas). `$SERP` = `~/.config/bspwm-serp`; `serp` = `$SERP/bin/serp`. Os comandos de `ws_*` mudam quando o deslize está ativo (§3.2).

| id | Grupo | Combinação | Descrição | Comando |
|---|---|---|---|---|
| `terminal` | Programas | `super + t` | Terminal | `{terminal}` |
| `files` | Programas | `super + e` | Gerenciador de arquivos | `{files}` |
| `browser` | Programas | `super + b` | Navegador | `{browser}` |
| `launcher` | Programas | `alt + space` | Launcher | `$SERP/scripts/launcher.sh` |
| `wallpaper` | Programas | `super + w` | Escolher wallpaper | `serp picker` |
| `power` | Programas | `super + shift + e` | Menu de energia | `serp power` |
| `perf_menu` | Sessão | `super + ctrl + p` | Perfil de desempenho (estiloso, rápido, bateria, apresentação) | `serp mode menu` |
| `control_center` | Programas | `super + c` | Central de controle | `serp center` |
| `clipboard` | Programas | `super + v` | Histórico do clipboard | `serp clip pick` |
| `anim_toggle` | Sessão | `super + ctrl + a` | Liga/desliga todas as animações | `serp motion toggle` |
| `theme_toggle` | Sessão | `super + ctrl + t` | Alternar tema claro/escuro (tudo) | `serp theme mode toggle` |
| `dev_resources` | Dev | `super + ctrl + m` | Recursos (CPU/RAM/processos) | `serp dev menu resources` |
| `dev_ports` | Dev | `super + ctrl + o` | Portas abertas | `serp dev menu ports` |
| `dev_containers` | Dev | `super + ctrl + d` | Containers | `serp dev menu containers` |
| `dev_disks` | Dev | `super + ctrl + u` | Discos removíveis | `serp dev menu disks` |
| `dev_vpn` | Dev | `super + ctrl + v` | VPN / proxy | `serp dev menu vpn` |
| `dev_git` | Dev | `super + ctrl + g` | Git do terminal em foco | `serp dev menu git` |
| `night` | Programas | `super + n` | Modo noturno liga/desliga | `serp night toggle` |
| `display` | Programas | `super + shift + p` | Menu de tela (projetor) | `serp display menu` |
| `lock` | Programas | `super + l` | Bloquear tela | `$SERP/scripts/lock.sh` |
| `close` | Janelas | `super + q` | Fechar janela | `bspc node -c` |
| `kill` | Janelas | `super + shift + q` | Matar janela | `bspc node -k` |
| `float` | Janelas | `super + g` | Alternar flutuante | `bspc node -t '~floating'` |
| `pseudo` | Janelas | `super + p` | Alternar pseudo-tiled | `bspc node -t '~pseudo_tiled'` |
| `fullscreen` | Janelas | `super + f` | Tela cheia | `bspc node -t '~fullscreen'` |
| `monocle` | Janelas | `super + m` | Alternar monocle | `bspc desktop -l next` |
| `switcher` | Janelas | `alt + Tab` | Alt+Tab com prévias das janelas | `serp switcher` |
| `switcher_rev` | Janelas | `alt + shift + Tab` | Alt+Tab ao contrário | `serp switcher --reverse` |
| `overview` | Janelas | `super + ctrl + Tab` | Visão geral dos workspaces | `serp overview` |
| `focus_next` | Janelas | `super + Tab` | Próxima janela | `bspc node -f next.local.!hidden.window` |
| `focus_prev` | Janelas | `super + shift + Tab` | Janela anterior | `bspc node -f prev.local.!hidden.window` |
| `focus_dir` | Janelas | `super + {Left,Down,Up,Right}` | Foco ←↓↑→ (só o modificador) | `bspc node -f {west,south,north,east}` |
| `swap_dir` | Janelas | `super + shift + {Left,Down,Up,Right}` | Mover janela ←↓↑→ | `bspc node -s {west,south,north,east}` |
| `resize_dir` | Janelas | `super + ctrl + {Left,Down,Up,Right}` | Redimensionar ←↓↑→ | `bspc node -z {left -40 0,bottom 0 40,top 0 -40,right 40 0}` |
| `presel_dir` | Janelas | `super + alt + {Left,Down,Up,Right}` | Pré-seleção ←↓↑→ | `bspc node -p {west,south,north,east}` |
| `presel_cancel` | Janelas | `super + ctrl + space` | Cancelar pré-seleção | `bspc node -p cancel` |
| `ws_goto` | Workspaces | `super + {1-9,0}` | Ir para workspace 1-10 | `bspc desktop -f '^{1-9,10}'` |
| `ws_send` | Workspaces | `super + shift + {1-9,0}` | Enviar janela p/ workspace | `bspc node -d '^{1-9,10}'` |
| `ws_prev` | Workspaces | `super + Prior` | Workspace anterior | `bspc desktop -f prev.local` |
| `ws_next` | Workspaces | `super + Next` | Próximo workspace | `bspc desktop -f next.local` |
| `settings_term` | Sessão | `super + comma` | Configurações (serp) em terminal flutuante | `$SERP/scripts/settings-term.sh` |
| `notif_history` | Sessão | `super + ctrl + n` | Histórico de notificações | `serp notif history` |
| `dnd_toggle` | Sessão | `super + shift + n` | Não incomodar (liga/desliga) | `serp dnd toggle` |
| `caffeine_toggle` | Sessão | `super + ctrl + c` | Caffeine: impedir bloqueio e suspensão | `serp caffeine toggle` |
| `dropdown` | Programas | `super + grave` | Terminal suspenso (desce do topo) | `$SERP/scripts/dropdown.sh` |
| `launch_win` | Programas | `super + o` | Buscar janelas abertas | `$SERP/scripts/launcher.sh janelas` |
| `launch_emoji` | Programas | `super + period` | Emoji | `$SERP/scripts/launcher.sh emoji` |
| `launch_web` | Programas | `super + slash` | Busca na web (g, yt, gh, aw…) | `$SERP/scripts/launcher.sh web` |
| `launch_files` | Programas | `super + shift + o` | Buscar arquivos | `$SERP/scripts/launcher.sh arquivos` |
| `launch_ssh` | Programas | `super + ctrl + s` | Servidores SSH | `$SERP/scripts/launcher.sh servidores` |
| `calc` | Programas | `super + equal` | Calculadora | `$SERP/scripts/launcher.sh calc` |
| `ws_wheel` | Workspaces | `super + button{4,5}` | Roda do mouse: workspace anterior/próximo | `bspc desktop -f {prev,next}.local` |
| `ws_send_wheel` | Workspaces | `super + shift + button{4,5}` | Roda do mouse: leva a janela p/ o workspace anterior/próximo | `bspc node -d {prev,next}.local --follow` |
| `reload` | Sessão | `super + shift + r` | Recarregar barra e atalhos | `$SERP/scripts/bar.sh; pkill -USR1 -x sxhkd` |
| `quit` | Sessão | `super + shift + ctrl + Escape` | Sair do bspwm | `bspc quit` |
| `vol_up` | Mídia | `XF86AudioRaiseVolume` | Volume + | `serp audio up 5` |
| `vol_down` | Mídia | `XF86AudioLowerVolume` | Volume − | `serp audio down 5` |
| `vol_mute` | Mídia | `XF86AudioMute` | Mudo | `serp audio toggle` |
| `play` | Mídia | `XF86AudioPlay` | Play/Pause | `playerctl play-pause` |
| `next` | Mídia | `XF86AudioNext` | Próxima faixa | `playerctl next` |
| `prev` | Mídia | `XF86AudioPrev` | Faixa anterior | `playerctl previous` |
| `bright_up` | Mídia | `XF86MonBrightnessUp` | Brilho + | `brightnessctl set 5%+` |
| `bright_down` | Mídia | `XF86MonBrightnessDown` | Brilho − | `brightnessctl set 5%-` |
| `shot_area` | Mídia | `super + shift + s` | Captura: selecionar área (foto/vídeo/editar/QR) | `$SERP/scripts/shot.sh area` |
| `shot_area2` | Mídia | `Print` | Captura: selecionar área (Print) | `$SERP/scripts/shot.sh area` |
| `shot_edit` | Mídia | `shift + Print` | Captura: área e já abrir o editor | `$SERP/scripts/shot.sh area --edit` |
| `shot_full` | Mídia | `super + Print` | Captura: tela inteira | `$SERP/scripts/shot.sh full` |
| `shot_full_edit` | Mídia | `super + shift + Print` | Captura: tela inteira no editor | `$SERP/scripts/shot.sh full --edit` |
| `shot_win` | Mídia | `super + alt + Print` | Captura: janela em foco | `$SERP/scripts/shot.sh window` |
| `shot_rec` | Mídia | `super + ctrl + Print` | Gravar a tela (área) / parar gravação | `$SERP/scripts/shot.sh area --video` |

## 7. Instalação e dependências

Componente `nucleo` (`bspwm sxhkd picom rofi dunst feh xrandr xprop xset setxkbmap xclip xdotool jq magick ffmpeg notify-send matugen`) e `bloqueio` (`xss-lock i3lock`):

```bash
./install.sh --component nucleo --deps
./install.sh --component bloqueio --deps
```

Pacotes por distribuição: ver [05-instalacao.md](05-instalacao.md) §5.2 (Debian/Fedora **não testados**). O `bspwmrc` também usa, sem que o instalador os confira: `polkit-gnome` (`/usr/lib/polkit-gnome/polkit-gnome-authentication-agent-1`, caminho específico do Arch) e `nm-applet`. O picom precisa ser **≥ 12** para animações (o instalador avisa).

## 8. Solução de problemas

| Sintoma | Causa provável | O que fazer |
|---|---|---|
| Entrei e só há terminal e notificação "modo de emergência" | `bin/serp` ausente | `./install.sh` (ou `ln -sf serp/target/release/serp bin/serp` após compilar) |
| Notificação "serp: falha no login (wallpaper boot / sxhkdrc ausente)" | `serp wallpaper boot` falhou ou sxhkdrc vazio | rode `serp doctor`; `serp apply` |
| Atalhos não respondem | sxhkd morto ou sxhkdrc inválido | `pgrep -x sxhkd`; `serp apply`; `Super+Shift+R` |
| Mudei atalho e nada mudou | arquivo gerado não recarregado | `serp apply` (envia `SIGUSR1` ao sxhkd) |
| Aviso "mesma combinação de: …" | duas ações com a mesma tecla | `serp keys set` em uma delas |
| Sem animações | picom antigo, `animations=false`, ou fork | `picom --version`; `Super+Ctrl+A`; veja §3.3 |
| Sem deslize de workspace com picom-ftlabs | o fork só anima "tags" | esperado; use o picom v13 |
| Deslize falha às vezes / vai ao contrário | o picom não reavaliou a regra a tempo | aumente `motion.workspace_settle_ms` (até 300) |
| Tela "escorrega" pelos workspaces com a roda | rajada de eventos | já mitigado (`--drop-late`, 140 ms); ajuste `motion.workspace_gap_ms` |
| picom não abre / tela preta | backend `glx` indisponível | em `picom.conf.tpl` troque `backend = "glx"` por `"egl"` e `serp apply` |
| Regra por app não pega | classe errada | `xprop WM_CLASS` (use a **2ª** string, a classe) |
| Monitor novo não é configurado | `display.hotplug=false` ou `on_connect=nothing` | habilite; ou `serp display extend` |
| Layout de monitores some no login | `[[monitors]]` vazio | configure e `serp display apply` |
| Teclado fora do layout BR | `setxkbmap` fixo no `bspwmrc` | edite a linha no `bspwmrc` |

Veja também o índice geral em [18-solucao-de-problemas.md](18-solucao-de-problemas.md).

## 9. Testes e desenvolvimento

- `cd serp && cargo test` cobre `motion.rs` (21 testes: bezier, presets, regras), `ws.rs` (direção, `plan_wait`, `merge_pending`), `display.rs` (6), `picomx.rs` (`classify`).
- Teste o sxhkdrc sem instalar: `SERP_NO_RELOAD=1 serp apply` e leia `sxhkd/sxhkdrc`.
- Simule o sabor do picom: `SERP_PICOM_FLAVOR=ftlabs serp apply` (volte com `stock`).
- Display sem alterar telas: `SERP_DISPLAY_DRY=1 serp display mirror` ou `serp display apply --dry-run`.
- Depuração do deslize: `SERP_WS_DEBUG=1 serp ws next`.
- Diagnóstico geral: `serp doctor`.

## Veja também

- [01-arquitetura.md](01-arquitetura.md) · [02-serp-cli.md](02-serp-cli.md) · [03-configuracao.md](03-configuracao.md)
- [05-instalacao.md](05-instalacao.md) — dependências do núcleo
- [07-barra-eww.md](07-barra-eww.md) — barra e `bar.sh`
- [12-visao-geral-e-alt-tab.md](12-visao-geral-e-alt-tab.md) — `Super+Ctrl+Tab`, `Alt+Tab`
- [13-perfis-horario-noturno.md](13-perfis-horario-noturno.md) — `Super+Ctrl+P`, `Super+N`
- [14-tela-de-bloqueio.md](14-tela-de-bloqueio.md) · [15-notificacoes-e-launcher.md](15-notificacoes-e-launcher.md) · [16-wallpaper-clipboard-capturas-fetch.md](16-wallpaper-clipboard-capturas-fetch.md)
- [17-referencia-de-arquivos.md](17-referencia-de-arquivos.md)
