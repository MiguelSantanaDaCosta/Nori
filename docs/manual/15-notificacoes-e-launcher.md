# 15 — Notificações e launcher

> **Resumo.** As notificações são do **dunst** e o launcher é o **rofi**; os dois são configurados *só* pelo `serp`: o `settings.toml` vira `dunst/dunstrc` e `rofi/launcher.rasi` por templates. A Nori aparece como avatar nas notificações (dorme nas de baixa urgência, fica brava nas críticas) e no painel do launcher. O launcher tem 7 estilos prontos, 10 posições de notificação e modos extras (calculadora, janelas, SSH, emoji, arquivos, web) implementados no próprio `serp` pelo protocolo "script mode" do rofi.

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

![Notificações](../screenshots/notifications.jpg)
![Launcher (estilo nori)](../screenshots/launcher-nori.jpg)
![Launcher minimalista](../screenshots/launcher-minimalista.jpg)
![Launcher em grade](../screenshots/launcher-grade.jpg)
![Launcher vidro](../screenshots/launcher-vidro.jpg)

---

## 1. Visão geral

```
settings.toml ──► serp apply ──► render.rs ──► dunst/dunstrc        (templates/dunstrc.tpl)
                                      │    ├─► rofi/launcher.rasi   (templates/launcher.rasi.tpl)
                                      │    └─► (variáveis n_*, dunst_*, launcher_*)
                                      └─ apply.rs ──► generated/nori*.png (lockui/mascot.rs)
alt+space ──► scripts/launcher.sh ──► rofi -modi "drun,calc:…,janelas:…" -theme rofi/launcher.rasi
                                             └── modos extras = `serp launch …` / `serp calc rofi`
```

Os arquivos `dunst/dunstrc` e `rofi/launcher.rasi` são **gerados** (cabeçalho "GERADO pelo serp"): não os edite à mão, a próxima `serp apply` os sobrescreve.

## 2. Como usar

### Notificações

| Ação | Atalho / comando |
|---|---|
| Histórico de notificações (rofi) | `Super+Ctrl+N` → `serp notif history` |
| Não incomodar (liga/desliga) | `Super+Shift+N` → `serp dnd toggle` (`on`, `off`, `toggle`, `status`) |
| Fechar uma | clique esquerdo (`close_current`) |
| Fechar todas | clique do meio (`close_all`) |
| Botão direito | configurável: `notifications.right_click` |

(atalhos de `serp/src/keybinds.rs`; as ações de DND estão em `serp/src/notif.rs`.)

### Launcher

- `Alt+Space` abre nos apps (`scripts/launcher.sh`); abrir de novo com o launcher aberto o fecha (`pkill -x rofi && exit 0`).
- `Ctrl+Tab` percorre os modos; os atalhos diretos (de `keybinds.rs`):

| Modo | Atalho | Comando por trás |
|---|---|---|
| Apps (`drun`) | `Alt+Space` | rofi nativo |
| Calculadora | `Super+=` | `serp calc rofi` |
| Janelas | `Super+O` | `serp launch win` |
| Emoji | `Super+.` | `serp launch emoji` |
| Web | `Super+/` | `serp launch web` |
| Arquivos | `Super+Shift+O` | `serp launch files` |
| SSH | `Super+Ctrl+S` | `serp launch ssh` |

- **Web:** `yt lofi`, `gh serp`, `aw bspwm`... Atalhos (`launch.rs::ENGINES`): `ddg`, `g`, `yt`, `gh`, `aw` (Arch Wiki), `w` (Wikipédia), `maps`, `img`, `cr` (crates.io), `tr` (tradutor → pt). Sem atalho, usa `launcher.web_engine` (`duckduckgo` | `google` | `brave` | `startpage`); texto que parece domínio (`exemplo.com`) ou começa com `http(s)://` abre direto.
- **Calculadora:** digite `10 km to mi`, `2^10`, `sqrt(2)`; Enter calcula e guarda no histórico (40 itens); escolher uma linha do histórico **copia só o resultado**.
- **Emoji:** busque pelo nome em inglês; Enter copia (e cola com `Ctrl+V` se `clipboard.auto_paste` estiver ligado).
- **SSH:** hosts de `~/.ssh/config` (sem curingas) e do `known_hosts` (sem hash); Enter abre o terminal configurado com `ssh HOST`. Digitar um host novo e Enter também funciona.

## 3. Como funciona por dentro

### 3.1 Notificações: do TOML ao dunstrc

`render.rs` (em torno das linhas 360–410) calcula as variáveis usadas por `serp/templates/dunstrc.tpl`:

| Variável | Origem | Uso |
|---|---|---|
| `dunst_origin` | `notifications.position`; `auto` = lado oposto ao da barra (`bar.position`: `right`→`top-left`, `top`→`bottom-right`, resto→`top-right`) | `origin =` |
| `dunst_offset` | `"(offset_x, offset_y)"` | `offset =` — distância da borda |
| `dunst_width`, `dunst_icon`, `dunst_max`, `dunst_timeout` | `width`, `icon_size`, `max_visible`, `timeout` | largura, `max_icon_size`, `notification_limit`, `timeout` |
| `n_frame` | `frame` | `frame_width` |
| `n_bg_normal` | mistura `bg` com `primary_container` em `tint`% + alfa de `opacity` | fundo urgência normal |
| `n_bg_low` | mistura `bg` com `surface` (`0,7 × (1 − tint/2)`) + alfa | fundo urgência baixa |
| `n_bg_crit` | mistura `bg` com `error_container` (`0,55 + tint`, máx. 1) + alfa | fundo crítico |
| `n_fg_normal` | `text` misturado 35 % com `on_primary_container` | texto normal |
| `n_format` | com `show_app`: `<span size='small' alpha='60%%'>%a</span>\n<b>%s</b>\n%b`; senão `<b>%s</b>\n%b` | `format =` |
| `n_icon_low/norm/crit` | `generated/nori-sono.png` / `nori.png` / `nori-brava.png` se `mascot`; senão `nori.png` nos três | `default_icon` por urgência |
| `n_icon_radius` | `icon_size / 4` | `icon_corner_radius` |
| `dunst_progress`, `dunst_right` | `progress_bar`, `right_click` (valor inválido → `close_current`) | barra de progresso, botão direito |

O alfa é calculado por `alpha(pct)` (`render.rs`): `(pct*255+50)/100` em hexadecimal, anexado à cor (`#rrggbbaa`). O desfoque por trás vem do **picom**, não do dunst.

Pontos de projeto:

- `layer = overlay`, `follow = mouse` e `monitor = 0` são fixos no template.
- Urgência **crítica** tem `timeout = 0` (fica até clicar) e cores de erro.
- Em um `serp apply` com `soft` (troca de wallpaper), o dunst recarrega com `dunstctl reload`; senão é reiniciado (`pkill -x dunst` + `dunst -conf …/dunst/dunstrc`) — `apply.rs` ~linhas 125–131.

### 3.2 Avatar da Nori por urgência

A cada `apply`, `apply.rs` (~linhas 48–56) refaz, com as cores do tema (`Colors::tema`), quatro PNGs em `generated/`:

| Arquivo | Função | Tamanho | Humor |
|---|---|---|---|
| `nori.png` | `Iguana::render_icon(.., 128, "idle")` | 128 px | normal |
| `nori-sono.png` | `render_icon(.., "sleep")` | 128 px | dormindo (baixa urgência) |
| `nori-brava.png` | `render_icon(.., "angry")` | 128 px | brava (crítica) |
| `nori-grande.png` | `Iguana::render_portrait(.., 320)` | 320 px | corpo inteiro (painel do launcher) |

`render_icon` simula 60 passos de 50 ms numa iguana de semente fixa (3) e enquadra a cabeça sobre um círculo escuro translúcido, para o avatar aparecer sobre qualquer cor de fundo. Erros de geração são ignorados (`let _ =`): sem os PNGs, as notificações ficam sem ícone padrão. Aplicativos que mandam o próprio ícone continuam com o deles — o avatar é só o `default_icon`.

### 3.3 Presets de notificação

`Notifications::with_preset` (`config.rs` ~1016) troca *(largura, ícone, tinta, opacidade, borda, nome do app, mascote, duração)*; **a posição e a distância da borda não mudam**:

| Preset | Largura | Ícone | Tinta % | Opac. % | Borda | Nome do app | Mascote | Duração s |
|---|---|---|---|---|---|---|---|---|
| `nori` (padrão) | 340 | 48 | 16 | 94 | 2 | sim | sim | 6 |
| `minimalista` | 300 | 32 | 0 | 100 | 0 | não | não | 5 |
| `compacta` | 280 | 28 | 8 | 96 | 1 | não | sim | 4 |
| `vidro` | 340 | 48 | 22 | 70 | 1 | sim | sim | 6 |
| `destaque` | 400 | 64 | 30 | 96 | 3 | sim | sim | 8 |

O preset só é aplicado quando o campo `notifications.preset` é *alterado* (`config.rs` ~1177, ao definir o caminho). Editar outro campo depois deixa o conjunto "personalizado" (`matches_preset()` falso; a TUI mostra a marca).

### 3.4 Posição (10 opções) e distância

`NPOS` (`schema.rs`): `auto`, `top-left`, `top-center`, `top-right`, `left-center`, `center`, `right-center`, `bottom-left`, `bottom-center`, `bottom-right`. O valor vai direto para `origin =` do dunst. `offset_x` e `offset_y` (0–400 px, padrão 16) são a distância até a borda; nas posições centrais o dunst usa o deslocamento a partir do centro/eixo correspondente (comportamento do próprio dunst; não verificado para todos os casos).

### 3.5 Launcher: do TOML ao `launcher.rasi`

`serp/templates/launcher.rasi.tpl` contém as cores (variáveis `@bg`, `@primary`, ... vindas da paleta do matugen) e as estruturas. Como **o rofi não tem condicionais**, `render.rs::launcher_theme(l, base_pt)` devolve trechos prontos:

| Variável | Calculada de | Efeito |
|---|---|---|
| `launcher_side` | layout `painel` → `[ side-panel, content ]`, senão `[ content ]` | painel lateral com a Nori |
| `launcher_main` | `input_position` (`top`/`bottom`) + `mode_bar` | ordem: `inputbar, message, listview[, mode-switcher]` |
| `launcher_input_children` | `avatar` (e layout ≠ painel), `search_icon`, `entry` | itens da barra de busca |
| `launcher_columns`, `launcher_orient`, `launcher_text_align` | layout `grade` → colunas (2–6), vertical, texto centralizado | grade |
| `launcher_sel` | `selected`: `preenchido` / `barra` / `contorno` | estilo do item selecionado |
| `launcher_border`, `launcher_border_color` | `border` px; `primary/secondary/tertiary/outline` | borda |
| `launcher_icon_size` | grade usa no mínimo 40 | ícones |
| `launcher_font_pt` | `font_size` ou `fonts.ui_size − 1` (mín. 6) | fonte |
| `launcher_drun_fmt` | `two_line` e não-grade → `{name}  <span size='small' alpha='62%'>{comment}</span>` | descrição ao lado do nome |
| `launcher_greet` | `greeting` com `{user}` → `$USER`; `"` vira `'` | texto do painel |
| `launcher_hints_show` | `hints` | mostra a linha de dicas (`message`) |
| `launcher_width_total` | largura + 230 no layout `painel` | janela |

Além disso, `render.rs` (~linha 255) define `launcher_loc`/`launcher_yoff` (`top` → `north` com 60 px, `bottom` → `south` com 60 px, `center` → 0), `launcher_alpha` (opacidade), `launcher_icon_theme` e `launcher_placeholder`.

### 3.6 Presets do launcher (`Launcher::with_preset`)

Colunas: layout / ícone px / item px / padding / borda / seleção / largura / raio / opacidade / linhas / posição.

| Preset | Layout | Avatar | Barra de modos | Ícone | Raio item | Pad | Borda | Seleção | Larg. | Raio | Opac. | Linhas | Pos. |
|---|---|---|---|---|---|---|---|---|---|---|---|---|---|
| `nori` (padrão) | painel | sim | sim | 32 | 12 | 14 | 2 primary | preenchido | 620 | 18 | 100 | 8 | center |
| `minimalista` | lista | não | não | 28 | 10 | 10 | 0 | barra | 520 | 14 | 100 | 6 | center |
| `compacto` | lista | não | não | 24 | 8 | 8 | 1 outline | barra | 460 | 12 | 100 | 7 | top |
| `classico` | lista | não | não | 16 (sem ícones) | 0 | 6 | 0 | preenchido | 700 | 0 | 100 | 12 | top |
| `spotlight` | lista | não | não | 40 | 16 | 16 | 0 | preenchido | 700 | 24 | 96 | 6 | top |
| `grade` | grade (4 col.) | sim | sim | 56 | 16 | 14 | 2 primary | contorno | 760 | 26 | 100 | 3 | center |
| `vidro` | painel | sim | sim | 32 | 16 | 16 | 1 outline | preenchido | 620 | 28 | 78 | 9 | center |

Todos zeram `font_size` (usa a fonte do sistema). Ícones do tema, textos, modos extras e buscador **não** mudam. `Launcher::default() == with_preset("nori")` (teste `launcher_preset_tests`).

### 3.7 `scripts/launcher.sh` e o protocolo de modo-script do rofi

O script monta `-modi` a partir de `serp get`: `drun`; `calc:$S calc rofi` se `launcher.calculator`; e, com `launcher.extra_modes`, `janelas:$S launch win`, `servidores:… ssh`, `emoji:…`, `arquivos:… files`, `web:… web`. O argumento do script escolhe o modo inicial (se não existir, volta a `drun`); a mensagem de dicas só é passada com `launcher.hints`. Depois `exec rofi -modi … -show … -theme rofi/launcher.rasi`.

`serp/src/launch.rs` implementa o *script mode*:

- sem argumento → imprime a lista (função `emit`): linhas de cabeçalho `\0prompt\x1f…`, `\0message\x1f…`, `\0use-hot-keys\x1ffalse`, e cada item como `texto\0icon\x1f…\x1finfo\x1f…[\x1fnonselectable\x1ftrue]`;
- com argumento → recebe a linha escolhida (`ROFI_RETV=1`, valor em `ROFI_INFO`) ou o texto digitado (`ROFI_RETV=2`); executa a ação e, **sem imprimir nada, o rofi fecha**.

| Modo | Lista | Ação |
|---|---|---|
| `win`/`janelas` | `bspc query -N -n .window` + `xdotool getwindowname`; ignora classes `serp-*`, `Serp*`, `Eww` | `focus_window`: vai ao desktop, desfaz `hidden`, foca |
| `ssh`/`servidores` | `ssh_hosts()` | abre o terminal (`terminal.command`; `foot` sem `-e`) com `ssh host` |
| `emoji` | `data/emoji.tsv` (embutido, >1500 emojis, sem variações de tom de pele) | `xclip` e, se `clipboard.auto_paste`, `xdotool key ctrl+v` |
| `files`/`arquivos` | `fd --type f --max-depth 6` em `~`, excluindo `.cache`, `.git`, `node_modules`, `target`, `.local/share`, `.cargo`, `.rustup`, `snap`, `.var`; até 20 000 itens | `xdg-open` |
| `web` | linhas de ajuda não selecionáveis | `web_target()` → `xdg-open URL` (só com texto digitado, `RETV=2`) |

`serp/src/calc.rs` (`serp calc rofi`, `serp calc eval EXPR…`): `eval()` rejeita entradas sem dígito (e sem `pi`/`e`) com "isso não parece uma conta" — o `qalc` entenderia "banana" como unidade; tenta `qalc -t` e aceita a saída só se for uma linha, diferente da entrada e sem "error"; senão cai no avaliador próprio `eval_builtin` (`+ - * / ^ % ( )`, `**`, `pi`, `e`, `sqrt`, `sin`, `cos`, `tan`, `ln`, `log`, `abs`). O histórico fica em `~/.local/share/bspwm-serp/calc-history` (modo 600, 40 itens).

### 3.8 Limitações do rofi descobertas

Registradas aqui por terem moldado o código (levantadas durante o desenvolvimento; os efeitos estão nos arquivos citados):

1. **Strings do tema não aceitam `\n`.** Qualquer texto vindo de configuração (`placeholder`, `greeting`) precisa ser uma linha; por isso `launcher_greet` e `launcher_placeholder` trocam `"` por `'` e a mensagem do script mode é de uma linha só. (O `\n` do dunst em `n_format` é outra coisa: sintaxe do dunstrc.)
2. **Widgets customizados com texto precisam do prefixo `textbox-`** (`textbox-lupa`, `textbox-greet`, `textbox-sub` em `launcher.rasi.tpl`). Os elementos de imagem `avatar` e `nori-img` não têm prefixo e funcionam como caixas com `background-image`; essa diferença vem do template atual — não testei variações.
3. **`display-*` é sobrescrito pelo `\0prompt` dos scripts.** O `display-calc`, `display-janelas`… do bloco `configuration` valem para o botão da barra de modos, mas o prompt dentro do campo vem de `emit("󰖲 Janelas", …)` / `calc.rs`. Para mudar o rótulo é preciso alterar os dois lugares.

## 4. Arquivos, estado e cache

| Caminho | Quem escreve | Conteúdo |
|---|---|---|
| `serp/templates/dunstrc.tpl`, `launcher.rasi.tpl` | repositório | Modelos |
| `~/.config/bspwm-serp/dunst/dunstrc` | `serp apply` | Configuração do dunst gerada |
| `~/.config/bspwm-serp/rofi/launcher.rasi` | `serp apply` | Tema do launcher gerado |
| `~/.config/bspwm-serp/generated/nori*.png` | `serp apply` | Avatares (4 arquivos) |
| `~/.local/share/bspwm-serp/calc-history` | `calc.rs` | Histórico (600) |
| `serp/data/emoji.tsv` | repositório (embutido no binário) | Lista de emojis |
| `settings.toml` (`[notifications]`, `[launcher]`) | você / TUI | Opções |

## 5. Configuração e personalização

### `[notifications]` (struct `Notifications`; padrões de `Default`)

| Campo | Padrão | Faixa |
|---|---|---|
| `preset` | `nori` | `nori`, `minimalista`, `compacta`, `vidro`, `destaque` |
| `position` | `auto` | 10 valores (3.4) |
| `offset_x`, `offset_y` | 16 | 0–400 px |
| `timeout` | 6 | 0–60 s (0 = até clicar) |
| `width` | 340 | 200–700 px |
| `icon_size` | 48 | 16–96 px |
| `max_visible` | 5 | 1–10 |
| `right_click` | `close_current` | `close_current`, `close_all`, `context`, `do_action` |
| `tint` | 16 | 0–60 % |
| `opacity` | 94 | 30–100 % |
| `frame` | 2 | 0–6 px |
| `show_app` | `true` | bool |
| `mascot` | `true` | bool |
| `progress_bar` | `true` | bool |

### `[launcher]` (struct `Launcher`)

| Campo | Padrão | Faixa |
|---|---|---|
| `preset` | `nori` | 7 estilos |
| `position` | `center` | `center`, `top`, `bottom` |
| `width` | 620 | 300–1400 px |
| `lines` | 8 | 3–15 |
| `radius` | 18 | 0–40 |
| `opacity` | 100 | 0–100 % |
| `icons` / `icon_theme` | `true` / `Papirus-Dark` | — |
| `layout` | `painel` | `painel`, `lista`, `grade` |
| `columns` | 3 | 2–6 (grade) |
| `greeting` | `Olá, {user}` | `{user}` vira o seu nome |
| `two_line`, `hints`, `avatar`, `search_icon`, `mode_bar` | ver preset `nori` | bool |
| `input_position` | `top` | `top`, `bottom` |
| `border` / `border_color` | 2 / `primary` | 0–6 px; `primary`, `secondary`, `tertiary`, `outline` |
| `selected` | `preenchido` | `preenchido`, `barra`, `contorno` |
| `icon_size` | 32 | 16–96 |
| `item_radius` | 12 | 0–30 |
| `padding` | 14 | 4–40 |
| `font_size` | 0 | 0–28 pt (0 = fonte do sistema) |
| `calculator` | `true` | bool |
| `extra_modes` | `true` | bool |
| `web_engine` | `duckduckgo` | `duckduckgo`, `google`, `brave`, `startpage` |
| `placeholder` | "O que a Nori procura hoje?" | texto |

### Como modificar

- **Novo campo visual do launcher:** (1) campo em `config.rs::Launcher` + `Default`; (2) se entra nos presets, ampliar a tupla de `with_preset`; (3) linha `f!("launcher.CAMPO", …)` em `schema.rs`; (4) trecho/variável em `render.rs::launcher_theme` ou `put(...)`; (5) usar `{{variavel}}` em `launcher.rasi.tpl`; (6) `serp apply`.
- **Novo preset:** acrescente o nome em `LAUNCHER_PRESETS` (ou `NOTIF_PRESETS`) e um braço no `match` de `with_preset`.
- **Novo modo extra:** função de linhas + ação em `launch.rs::run`, entrada em `-modi` em `scripts/launcher.sh`, `display-NOME` em `launcher.rasi.tpl` e (opcional) atalho em `keybinds.rs`.
- **Nova variável do dunst:** `put("n_...")` em `render.rs` e `{{n_...}}` em `dunstrc.tpl`.

## 6. Instalação e dependências

```sh
./install.sh --component notificacoes --deps   # dunst dunstctl notify-send
./install.sh --component launcher --deps       # rofi fd qalc xdotool
```

| Comando | Arch | Debian/Ubuntu | Fedora |
|---|---|---|---|
| `dunst`, `dunstctl` | `dunst` | `dunst` | `dunst` |
| `notify-send` | `libnotify` | `libnotify-bin` | `libnotify` |
| `rofi` | `rofi` | `rofi` | `rofi` |
| `fd` | `fd` | `fd-find` | `fd-find` |
| `qalc` | `libqalculate` | `qalc` | `libqalculate` |
| `xdotool` | `xdotool` | `xdotool` | `xdotool` |

`fd` e `qalc` são opcionais: sem `fd` o modo Arquivos mostra "instale o `fd` para buscar arquivos"; sem `qalc` vale o avaliador próprio (sem unidades nem moedas).

## 7. Solução de problemas

| Sintoma | Causa | O que fazer |
|---|---|---|
| Notificações sem o avatar da Nori | PNGs não gerados (`let _ =` esconde o erro) | `serp apply`; confira `generated/nori*.png` |
| Notificação no canto errado | `position = auto` depende da posição da barra | Defina a posição explicitamente |
| Notificações não aparecem | DND ligado ou dunst parado | `serp dnd status`; `dunstctl is-paused` |
| Mudou o `settings.toml` e nada mudou | falta `serp apply` | Rode `serp apply` |
| Preset parece "ignorado" | campos editados depois do preset | Reescolha o preset (a TUI mostra "personalizado") |
| Modo Arquivos vazio | `fd` ausente | Instale `fd` |
| Calculadora responde "isso não parece uma conta" | entrada sem dígito | Digite algo com número |
| `Ctrl+Tab` não troca de modo | `calculator` e `extra_modes` desligados | Ligue em `[launcher]` |
| Modo janelas sem a janela do rice | as classes `serp-*`, `Serp*`, `Eww` são filtradas de propósito | — |
| Domínio como `arquivo.txt` abre no navegador | heurística do `web_target` (limitação conhecida no teste) | Use um atalho (`ddg arquivo.txt`) |

## 8. Testes e desenvolvimento

`cd serp && cargo test launch calc launcher_preset bar_notif_preset`:

- `launch.rs`: emojis (>1500, nome e grupo, sem tom de pele), hosts SSH, `url_encode`, `web_target`.
- `calc.rs`: contas, precedência, potência associativa à direita, `qalc` não vira unidade.
- `config.rs`: `launcher_preset_tests` (o padrão é o preset `nori`), `bar_notif_preset_tests`.

À mão: `serp launch win | head` (imprime o protocolo), `serp calc eval 2+2`, `ROFI_RETV=2 serp launch web "yt lofi"` (**abre o navegador**). `scripts/launcher.sh calc` abre o rofi.

Armadilhas: `pkill -x rofi && exit 0` no início do script alterna abrir/fechar; `emit` ignora erro de escrita (quando o rofi fecha a leitura); os modos usam `Settings::load()` a cada execução — um `settings.toml` inválido muda o comportamento (ex.: terminal volta a `ghostty`).

## Veja também

- [03 — Configuração](03-configuracao.md)
- [12 — Visão geral e Alt-Tab](12-visao-geral-e-alt-tab.md)
- [14 — Tela de bloqueio](14-tela-de-bloqueio.md) (mesma iguana)
- [16 — Wallpaper, clipboard, capturas e fetch](16-wallpaper-clipboard-capturas-fetch.md)
- [17 — Referência de arquivos](17-referencia-de-arquivos.md)
