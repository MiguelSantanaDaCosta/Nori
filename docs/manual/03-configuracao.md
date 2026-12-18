# Configuração: referência do `settings.toml`

> Referência completa de todas as opções do Nori: onde ficam, tipos, padrões e faixas (por aba do configurador), presets, perfis, backups automáticos, recuperação, ganchos e atalhos personalizados.

**Índice**

1. [Visão geral](#1-visão-geral)
2. [Como usar](#2-como-usar)
3. [Como funciona por dentro](#3-como-funciona-por-dentro)
4. [Arquivos, estado e cache](#4-arquivos-estado-e-cache)
5. [Referência dos campos, aba por aba](#5-referência-dos-campos-aba-por-aba)
6. [Campos fora do schema (listas e tabelas)](#6-campos-fora-do-schema-listas-e-tabelas)
7. [Presets de visual e perfis completos](#7-presets-de-visual-e-perfis-completos)
8. [Backups automáticos](#8-backups-automáticos)
9. [Recuperação de settings.toml quebrado](#9-recuperação-de-settingstoml-quebrado)
10. [Ganchos (hooks)](#10-ganchos-hooks)
11. [Atalhos de teclado personalizados](#11-atalhos-de-teclado-personalizados)
12. [Como modificar a configuração no código](#12-como-modificar-a-configuração-no-código)
13. [Solução de problemas](#13-solução-de-problemas)
14. [Testes](#14-testes)
15. [Veja também](#veja-também)

---

## 1. Visão geral

O **`settings.toml`** é a fonte única de verdade do Nori. O `serp` é dono de todas as opções: picom, dunst, rofi, eww, sxhkd, kitty/ghostty, GTK, Qt, nvim e VS Code são **gerados** a partir dele (`serp apply`). Editar à mão os arquivos gerados não adianta: eles são sobrescritos no próximo `apply`.

Princípios (verificados em `serp/src/config.rs`):

- Todas as structs usam `#[serde(default)]`: **qualquer chave ausente assume o padrão**, então um `settings.toml` pode ter só as linhas que você mudou (ou até ficar vazio).
- Não há `deny_unknown_fields`: chaves desconhecidas são ignoradas silenciosamente (e **removidas** na próxima gravação feita pelo `serp`, que reescreve o arquivo inteiro com `toml::to_string_pretty`).
- Valores fora da faixa **não** são rejeitados ao carregar o arquivo; a faixa do schema vale para a TUI e para `serp set`. Valores absurdos escritos à mão podem gerar arquivos estranhos.
- O arquivo é pessoal e está no `.gitignore` (`settings.toml`, `backups/`, `hooks/`, `settings.quebrado-*.toml`). O modelo versionado é `settings.example.toml` (veja a nota em §13).

## 2. Como usar

Três maneiras equivalentes de mudar uma opção:

```bash
# 1) pela TUI (ver 02b-serp-tui.md): abas = seções abaixo; `s` salva e aplica
serp

# 2) pela linha de comando
serp get bar.opacity
serp set bar.opacity 70
serp set bar.opacity 70 --no-apply     # só grava
serp apply                             # gera e recarrega

# 3) editando o arquivo (use as chaves das tabelas abaixo) e rodando
$EDITOR ~/.config/bspwm-serp/settings.toml && serp apply
```

Tipos de valor aceitos por `serp set` (a coerção segue o tipo do campo existente, `Settings::set`): `true`/`false` para booleanos, inteiro sem sinal para números, decimal para `f32` (só `monitors[].rate`), texto para strings. Para campos do tipo escolha o valor precisa estar na lista do schema, e para inteiros dentro de `min..max`.

Exemplo de arquivo mínimo:

```toml
[bar]
position = "top"
opacity = 70

[theme]
matugen = false
static_theme = "nord"

[motion]
preset = "rapida"
```

## 3. Como funciona por dentro

```text
 settings.toml ──load()──► Settings (serde + defaults)
                              │
                              ├─ perf::effective_settings()   camada do perfil de desempenho
                              ├─ schedule::overlay()           camada do tema por horário
                              ▼
                      palette::resolve()  ──► paleta (matugen ou tema embutido)
                              │
                      render::vars()  ──► mapa  chave→texto  ({{gap}}, {{bar_w}}, …)
                              │
                      render::fill() em cada template (serp/templates/*.tpl)
                              │   chave desconhecida = ERRO (nada é gravado)
                              ▼
                      render::write_all()  só grava arquivos que mudaram
                              │
                      apply::run_with()  recarrega sxhkd/picom/dunst/eww/…
```

- **Módulos**: `config.rs` (structs e padrões, `Settings::{load,save,get,set}`), `schema.rs` (`SECTIONS`: rótulos, tipos, faixas e dependências para a TUI e para `serp set`), `render.rs` (variáveis e templates), `apply.rs` (geração e reload), `presets.rs`, `backup.rs`, `hooks.rs`, `keybinds.rs`, `perf.rs`, `schedule.rs`.
- **Camadas sem efeito colateral**: o perfil de desempenho (`perf::overlay`) e o tema por horário (`schedule::overlay`) são aplicados sobre uma **cópia** das configurações em `apply::run_with`; o `settings.toml` nunca é alterado por elas.
- **Dependências ("Requer")**: a coluna *Requer* das tabelas vem de `Field.needs` em `schema.rs`: o campo só tem efeito quando a chave indicada tem o valor indicado. A TUI mostra o campo esmaecido; **o `serp set` não impede** que você o altere.
- **Perfis de desempenho** (`perf.mode`), conferidos em `perf.rs::overlay`:

| Perfil | Camada aplicada ao gerar os arquivos |
|---|---|
| `estiloso` | nenhuma (tudo como configurado) |
| `rapido` | `appearance.blur=false`; durações limitadas (abrir 160, fechar 120, geometria 140, foco 100, workspace 160, popup 120, tela cheia 300, `bar.ws_anim_ms` 80, `lock.fade_ms` 300 ms) |
| `bateria` | sem blur, sem sombras, `animations=false`, `bar.ws_anim_ms=0`, `lock.fade=false` + efeitos externos (taxa do painel, perfil de energia, vídeo parado) |
| `apresentacao` | `animations=false`, `bar.ws_anim_ms=0`, `lock.fade=false` + notificações pausadas e tela sempre ligada |
| `auto` | `bateria` (ou o de `perf.on_battery`) quando desconectado da tomada; senão `estiloso` |

  Veja [13-perfis-horario-noturno.md](13-perfis-horario-noturno.md).
- **Tema por horário** (`schedule.*`): com `schedule.enabled`, `theme.mode` vira `light` de dia e `dark` à noite; em tema fixo troca pelo par claro/escuro (`palette::pair`); se `schedule.night_light`, força `night.enabled=true` com `night.start = schedule.night_start` e `night.end = schedule.day_start`.

## 4. Arquivos, estado e cache

| Caminho | Conteúdo | Observação |
|---|---|---|
| `<raiz>/settings.toml` | todas as opções | `<raiz>` = `$SERP_DIR` ou `~/.config/bspwm-serp` (`paths.rs`) |
| `<raiz>/settings.example.toml` | modelo versionado | veja §13 |
| `<raiz>/backups/settings-<unix-ts>.toml` | versões anteriores | até 40 (`backup::KEEP`) |
| `<raiz>/presets/NOME.toml` | preset de visual | os 10 embutidos são gravados aqui na primeira listagem |
| `<raiz>/presets/NOME.full.toml` | perfil completo | todas as opções + wallpaper |
| `<raiz>/hooks/EVENTO` ou `EVENTO.d/*` | seus scripts | veja §10 |
| `<raiz>/settings.quebrado-<ts>.toml` | cópia do arquivo ruim | criada por `serp safe-boot` |
| `<raiz>/fastfetch.user.jsonc` | seu fastfetch | se existir, vale no lugar do modelo e nunca é sobrescrito |
| `~/.local/state/bspwm-serp/` | estado (wallpaper atual, perfil, equalizador…) | independe de `SERP_DIR` |
| `~/.cache/bspwm-serp/` | caches, logs, miniaturas | independe de `SERP_DIR` |

A lista completa de arquivos gerados está em [17-referencia-de-arquivos.md](17-referencia-de-arquivos.md).

## 5. Referência dos campos, aba por aba

Cada subseção abaixo corresponde a **uma aba da TUI**, na ordem em que `schema::SECTIONS` as declara hoje. Além delas, a TUI tem as abas especiais *Atalhos*, *Presets*, *Autostart*, *Regras de apps* e *Monitores* (`schema::tab_name`), cobertas nas seções 6, 7 e 11.

Como ler as tabelas:

- **Chave**: caminho TOML, usado em `serp get/set` (`seção.campo`).
- **Padrão**: obtido executando `serp get` com `SERP_DIR` apontando para uma pasta vazia, ou seja, é o `Default` real de `config.rs`.
- **Faixa / valores**: para inteiros, `mín–máx (passo N)` e a unidade; o *passo* é só o incremento da TUI (um valor intermediário escrito à mão ou por `serp set` é aceito). Para "escolha", os valores permitidos.
- **Requer**: dependência (`needs`).
- Linhas *(ação)* não são opções gravadas: são botões da TUI.
- A ordem e o agrupamento das abas pertencem à reescrita da TUI em andamento ([02b-serp-tui.md](02b-serp-tui.md)); **as chaves e os padrões não dependem disso**.

Observações:

- `theme.mode` aparece em duas abas (*Tema* e *Temas dos apps*): é o mesmo campo.
- Campos `icons.*` (exceto `levels` e `pack`) valem `""` por padrão, que significa "usar o ícone do pacote" (`icons::effective`).
- Os campos de `*.preset` (`bar`, `launcher`, `notifications`, `motion`) **sobrescrevem vários campos de uma vez** ao serem alterados; veja §7.

### 5.1 Aba «Aparência»

| Chave | Rótulo na aba | Tipo | Padrão | Faixa / valores | Requer | Descrição |
|---|---|---|---|---|---|---|
| `appearance.gap` | Espaço entre janelas | inteiro | `10` | 0–60 (passo 1) px |  | window_gap do bspwm |
| `appearance.border_width` | Largura da borda | inteiro | `2` | 0–8 (passo 1) px |  | Borda de foco das janelas |
| `appearance.corner_radius` | Cantos arredondados | inteiro | `16` | 0–30 (passo 1) px |  | Raio dos cantos (picom) |
| `appearance.blur` | Blur | bool | `true` | true/false |  | Desfoca o fundo atrás de janelas translúcidas |
| `appearance.blur_strength` | Força do blur | inteiro | `6` | 1–12 (passo 1) | `appearance.blur` = `true` | dual_kawase |
| `appearance.shadows` | Sombras | bool | `true` | true/false |  | Sombras nas janelas |
| `appearance.shadow_radius` | Raio da sombra | inteiro | `24` | 0–60 (passo 2) px | `appearance.shadows` = `true` |  |
| `appearance.inactive_opacity` | Opacidade (inativas) | inteiro | `100` | 30–100 (passo 5) % |  | Janelas sem foco ficam mais transparentes |
| `appearance.focus_follows_mouse` | Foco segue o mouse | bool | `true` | true/false |  |  |
| `appearance.cursor_theme` | Tema do cursor | tema de cursor | `default` | — |  | 'default' não altera o cursor do sistema |
| `appearance.cursor_size` | Tamanho do cursor | inteiro | `24` | 16–64 (passo 4) px |  |  |

### 5.2 Aba «Tema»

| Chave | Rótulo na aba | Tipo | Padrão | Faixa / valores | Requer | Descrição |
|---|---|---|---|---|---|---|
| `theme.matugen` | Cores do wallpaper (matugen) | bool | `true` | true/false |  | Ligado: paleta vem do wallpaper. Desligado: tema fixo |
| `theme.static_theme` | Tema fixo | tema | `catppuccin-mocha` | um dos temas embutidos | `theme.matugen` = `false` | Usado quando o matugen está desligado |
| `theme.mode` | Modo | escolha | `dark` | dark · light | `theme.matugen` = `true` | Escuro/claro (matugen) |
| `theme.scheme` | Esquema | escolha | `scheme-tonal-spot` | scheme-tonal-spot · scheme-content · scheme-expressive · scheme-fidelity · scheme-fruit-salad · scheme-monochrome · scheme-neutral · scheme-rainbow · scheme-vibrant · scheme-smart | `theme.matugen` = `true` | Variante de paleta do matugen |
| `theme.prefer` | Cor de origem | escolha | `saturation` | saturation · darkness · lightness · less-saturation · value · closest-to-fallback | `theme.matugen` = `true` | Como escolher a cor dominante do wallpaper |
| `theme.wallpaper_dir` | Pasta de wallpapers | texto | `~/Pictures/Wallpapers` | — |  | Usada pelo seletor (Super+W) |
| `theme.wallpaper_mode` | Wallpaper ao iniciar | escolha | `last` | last · random |  | last = o último escolhido; random = sorteia a cada login |
| `theme.slideshow` | Slideshow | bool | `false` | true/false |  | Troca o wallpaper (e as cores) automaticamente |
| `theme.slideshow_min` | Trocar a cada | inteiro | `30` | 1–720 (passo 5) min | `theme.slideshow` = `true` |  |
| `theme.wallpaper_fade` | Dissolver ao trocar | bool | `true` | true/false |  | O wallpaper antigo se dissolve no novo e as cores mudam junto, em vez de trocar de uma vez (só imagens; vídeos trocam direto) |
| `theme.wallpaper_fade_ms` | duração | inteiro | `1100` | 200–4000 (passo 100) ms | `theme.wallpaper_fade` = `true` |  |
| *(ação)* | Escolher wallpaper… | ação | — | — |  | Define o wallpaper e regera as cores |

### 5.3 Aba «Tema por horário»

| Chave | Rótulo na aba | Tipo | Padrão | Faixa / valores | Requer | Descrição |
|---|---|---|---|---|---|---|
| `schedule.enabled` | Tema por horário | bool | `false` | true/false |  | Claro de dia e escuro à noite (e o wallpaper de cada período). Não altera o seu tema salvo: é uma camada por cima. Super+Ctrl+T troca à mão até a próxima virada |
| `schedule.day_start` | o dia começa às | texto | `07:00` | — | `schedule.enabled` = `true` | HH:MM |
| `schedule.night_start` | a noite começa às | texto | `19:00` | — | `schedule.enabled` = `true` | HH:MM |
| `schedule.day_wallpaper` | wallpaper do dia | texto | `""` | — | `schedule.enabled` = `true` | Arquivo ou pasta (sorteia). Vazio = não troca |
| `schedule.night_wallpaper` | wallpaper da noite | texto | `""` | — | `schedule.enabled` = `true` | Arquivo ou pasta (sorteia). Vazio = não troca |
| `schedule.night_light` | luz noturna junto | bool | `true` | true/false | `schedule.enabled` = `true` | Acende ao anoitecer e apaga ao amanhecer, no mesmo horário |

### 5.4 Aba «Fontes»

| Chave | Rótulo na aba | Tipo | Padrão | Faixa / valores | Requer | Descrição |
|---|---|---|---|---|---|---|
| `fonts.ui` | Fonte da interface | fonte | `Iosevka Nerd Font` | — |  | Barra, launcher, notificações |
| `fonts.ui_size` | Tamanho (interface) | inteiro | `13` | 8–24 (passo 1) px |  |  |
| `fonts.mono` | Fonte de código | fonte mono | `Iosevka Nerd Font` | — |  | Terminal (kitty/ghostty) e VS Code. Só monoespaçadas; a lista marca as com ligaduras |
| `fonts.ligatures` | Ligaduras de código | bool | `true` | true/false |  | => != -> === viram símbolos únicos (a fonte precisa suportar: veja a marca ✔lig) |
| `fonts.mono_size` | Tamanho (terminal) | inteiro | `13` | 8–24 (passo 1) pt |  |  |
| *(ação)* | Instalar fontes extras… | ação | — | — |  | Copia as fontes do pacote (rice/fonts ou Serpantinum) para ~/.local/share/fonts |

### 5.5 Aba «Ícones»

| Chave | Rótulo na aba | Tipo | Padrão | Faixa / valores | Requer | Descrição |
|---|---|---|---|---|---|---|
| `icons.levels` | Ícones por nível | bool | `true` | true/false |  | Wifi (sinal), volume, bateria (10 níveis) e bluetooth (conectado) mudam de desenho conforme o estado. Só no pacote material e nos ícones que você não trocou |
| `icons.pack` | Pacote de ícones | escolha | `material` | material · fontawesome · minimal · ascii |  | material e fontawesome pedem uma Nerd Font; minimal e ascii funcionam com qualquer fonte |
| `icons.settings` | Configurações (engrenagem) | ícone | `""` | glifo (texto livre; vazio = o do pacote) |  | Botão ao lado do de energia: abre o serp num terminal flutuante |
| `icons.power` | Energia | ícone | `""` | glifo (texto livre; vazio = o do pacote) |  | Enter: escolher no catálogo ou digitar o seu · r: volta ao pacote |
| `icons.prev` | Faixa anterior | ícone | `""` | glifo (texto livre; vazio = o do pacote) |  | Enter: escolher no catálogo ou digitar o seu · r: volta ao pacote |
| `icons.play` | Play | ícone | `""` | glifo (texto livre; vazio = o do pacote) |  | Enter: escolher no catálogo ou digitar o seu · r: volta ao pacote |
| `icons.pause` | Pause | ícone | `""` | glifo (texto livre; vazio = o do pacote) |  | Enter: escolher no catálogo ou digitar o seu · r: volta ao pacote |
| `icons.next` | Próxima faixa | ícone | `""` | glifo (texto livre; vazio = o do pacote) |  | Enter: escolher no catálogo ou digitar o seu · r: volta ao pacote |
| `icons.wifi` | Rede (conectada) | ícone | `""` | glifo (texto livre; vazio = o do pacote) |  | Enter: escolher no catálogo ou digitar o seu · r: volta ao pacote |
| `icons.wifi_off` | Rede (desligada) | ícone | `""` | glifo (texto livre; vazio = o do pacote) |  | Enter: escolher no catálogo ou digitar o seu · r: volta ao pacote |
| `icons.bluetooth` | Bluetooth (ligado) | ícone | `""` | glifo (texto livre; vazio = o do pacote) |  | Enter: escolher no catálogo ou digitar o seu · r: volta ao pacote |
| `icons.bluetooth_off` | Bluetooth (desligado) | ícone | `""` | glifo (texto livre; vazio = o do pacote) |  | Enter: escolher no catálogo ou digitar o seu · r: volta ao pacote |
| `icons.volume` | Volume | ícone | `""` | glifo (texto livre; vazio = o do pacote) |  | Enter: escolher no catálogo ou digitar o seu · r: volta ao pacote |
| `icons.volume_muted` | Volume (mudo) | ícone | `""` | glifo (texto livre; vazio = o do pacote) |  | Enter: escolher no catálogo ou digitar o seu · r: volta ao pacote |
| `icons.battery` | Bateria | ícone | `""` | glifo (texto livre; vazio = o do pacote) |  | Enter: escolher no catálogo ou digitar o seu · r: volta ao pacote |
| `icons.battery_charging` | Bateria (carregando) | ícone | `""` | glifo (texto livre; vazio = o do pacote) |  | Enter: escolher no catálogo ou digitar o seu · r: volta ao pacote |

### 5.6 Aba «Temas dos apps»

| Chave | Rótulo na aba | Tipo | Padrão | Faixa / valores | Requer | Descrição |
|---|---|---|---|---|---|---|
| `theme.mode` | Modo (claro/escuro) | escolha | `dark` | dark · light |  | Super+Ctrl+T alterna em tudo: paleta, GTK/libadwaita, navegadores, Qt, nvim e VS Code |
| `apps_theme.gtk_sync` | GTK e navegadores | bool | `true` | true/false |  | Sincroniza claro/escuro do sistema (gsettings): Brave, Firefox, apps GTK4 |
| `apps_theme.qt` | Qt (qt5ct/qt6ct) | bool | `true` | true/false |  | Gera o esquema de cores e o seleciona no qt5ct/qt6ct (backup .serp-bak) |
| `apps_theme.nvim` | Neovim | bool | `true` | true/false |  | Cria colors/serp.lua; ative com :colorscheme serp (recarrega sozinho ao trocar a paleta) |
| `apps_theme.vscode` | VS Code (extensão Serp) | bool | `true` | true/false |  | Instala a extensão do tema em ~/.vscode e ~/.vscode-oss |
| `apps_theme.vscode_activate` | VS Code: usar o tema Serp | bool | `false` | true/false | `apps_theme.vscode` = `true` | Edita settings.json (só a chave do tema; backup .serp-bak) |
| `apps_theme.vscode_fonts` | VS Code: fonte e ligaduras | bool | `false` | true/false | `apps_theme.vscode` = `true` | Aplica a Fonte de código no editor e no terminal integrado |

### 5.7 Aba «Movimento»

| Chave | Rótulo na aba | Tipo | Padrão | Faixa / valores | Requer | Descrição |
|---|---|---|---|---|---|---|
| `appearance.animations` | Animações ligadas | bool | `true` | true/false |  | Liga/desliga TUDO. Super+Ctrl+A alterna na hora (saída de emergência) |
| `motion.preset` | Preset | escolha | `suave` | nenhuma · sutil · suave · fluida · elastica · rapida · hyprland | `appearance.animations` = `true` | Troca todos os parâmetros abaixo de uma vez. Mexer em qualquer um depois vira 'personalizado' |
| `motion.speed` | Velocidade global | inteiro | `100` | 25–300 (passo 5) % | `appearance.animations` = `true` | Multiplica todas as durações: 200% = duas vezes mais rápido |
| `motion.curve` | Curva | escolha | `ease-out` | ease-out · pop · ios · hypr · hypr-overshot · ease · ease-in-out · snappy · overshoot · bounce · linear · custom | `appearance.animations` = `true` | ease-out = freia no fim · hypr = a do Hyprland · overshoot = passa e volta · bounce = quica · linear = constante |
| `motion.bezier` | Curva personalizada | x1,y1,x2,y2 | `0.16,1,0.3,1` | x1,y1,x2,y2 | `motion.curve` = `custom` | x1,y1,x2,y2 (x entre 0 e 1; y pode passar de 1). Ex.: 0.34,1.56,0.64,1 |
| `motion.slide_px` | Distância do deslize | inteiro | `48` | 8–200 (passo 4) px | `appearance.animations` = `true` | Quanto a janela percorre nos estilos slide-* |
| `motion.open` | Abrir janelas | bool | `true` | true/false | `appearance.animations` = `true` | Animação ao abrir |
| `motion.open_style` | estilo | escolha | `zoom` | zoom · fade · slide-up · slide-down · slide-left · slide-right | `motion.open` = `true` | zoom · fade · slide-up/down/left/right (direção do movimento) |
| `motion.open_ms` | duração | inteiro | `220` | 40–1500 (passo 10) ms | `motion.open` = `true` |  |
| `motion.open_scale` | escala inicial | inteiro | `90` | 30–100 (passo 1) % | `motion.open` = `true` | Só no zoom: tamanho em que a janela começa |
| `motion.close` | Fechar janelas | bool | `true` | true/false | `appearance.animations` = `true` | Animação ao fechar |
| `motion.close_style` | estilo | escolha | `zoom` | zoom · fade · slide-up · slide-down · slide-left · slide-right | `motion.close` = `true` |  |
| `motion.close_ms` | duração | inteiro | `160` | 40–1500 (passo 10) ms | `motion.close` = `true` |  |
| `motion.close_scale` | escala final | inteiro | `92` | 30–100 (passo 1) % | `motion.close` = `true` | Só no zoom: tamanho em que a janela termina |
| `motion.geometry` | Mover/redimensionar suave | bool | `true` | true/false | `appearance.animations` = `true` | Quando o layout muda as janelas deslizam. Atenção: também anima ao arrastar com o mouse |
| `motion.geometry_ms` | duração | inteiro | `280` | 40–1500 (passo 10) ms | `motion.geometry` = `true` |  |
| `motion.focus` | Transição de foco | bool | `true` | true/false | `appearance.animations` = `true` | A janela sem foco escurece/clareia suavemente (precisa de 'Opacidade das inativas' < 100) |
| `motion.focus_ms` | duração | inteiro | `180` | 40–1500 (passo 10) ms | `motion.focus` = `true` |  |
| `motion.workspace` | Deslize entre workspaces | bool | `true` | true/false | `appearance.animations` = `true` | Troca de workspace desliza na direção certa (as teclas passam a usar `serp ws`) |
| `motion.workspace_ms` | duração | inteiro | `300` | 40–1500 (passo 10) ms | `motion.workspace` = `true` |  |
| `motion.workspace_style` | estilo do deslize | escolha | `slide` | slide · slidevert · slidefade · slidevertfade · zoom · fade | `motion.workspace` = `true` | slide = horizontal · slidevert = VERTICAL · slidefade/slidevertfade = deslize curto + fade · zoom = afasta/aproxima · fade = só some/aparece |
| `motion.workspace_curve` | curva do deslize | escolha | `follow` | follow · ease-out · pop · ios · hypr · hypr-overshot · ease · ease-in-out · snappy · overshoot · bounce · linear · custom | `motion.workspace` = `true` | follow = a curva global (sem overshoot). ios = a do iOS (0.32, 0.72, 0, 1), muito suave |
| `motion.workspace_gap_ms` | intervalo entre deslizes | inteiro | `0` | 0–1500 (passo 20) ms | `motion.workspace` = `true` | 0 = automático (duração + 60 ms). Trocas mais rápidas esperam o deslize anterior terminar |
| `motion.workspace_settle_ms` | margem da marca | inteiro | `60` | 0–300 (passo 10) ms | `motion.workspace` = `true` | Pausa entre marcar as janelas e trocar, para o picom reavaliar as regras. Aumente se o deslize falhar às vezes |
| `motion.popups` | Popups | bool | `true` | true/false | `appearance.animations` = `true` | Launcher, menus, diálogos e notificações têm animação própria |
| `motion.popup_style` | estilo | escolha | `zoom` | zoom · fade · slide-up · slide-down · slide-left · slide-right | `motion.popups` = `true` |  |
| `motion.popup_ms` | duração | inteiro | `180` | 40–1500 (passo 10) ms | `motion.popups` = `true` |  |
| `motion.menu_roll` | Menus de contexto: cortina (experimental) | bool | `false` | true/false | `appearance.animations` = `true` | Menus se desenrolam do ponto do clique. Só no picom v13 e, provavelmente, só com backend glx (não verificado) |
| `motion.menu_roll_ms` | duração | inteiro | `140` | 40–1500 (passo 10) ms | `motion.menu_roll` = `true` |  |
| `motion.lock` | Tela de bloqueio desce/sobe | bool | `true` | true/false | `appearance.animations` = `true` | i3lock entra deslizando do alto e sai subindo (picom v13) |
| `motion.lock_ms` | duração | inteiro | `200` | 40–1500 (passo 10) ms | `motion.lock` = `true` |  |
| `motion.spring_stiffness` | Mola: rigidez (fork picom-ftlabs) | inteiro | `140` | 20–600 (passo 10) | `appearance.animations` = `true` | Só vale com o picom-ftlabs/compfy (física de mola). Maior = mais rápido |
| `motion.spring_mass` | massa | inteiro | `50` | 10–300 (passo 5) % | `appearance.animations` = `true` | Maior = mais pesada e lenta |
| `motion.spring_damping` | amortecimento | inteiro | `14` | 1–60 (passo 1) | `appearance.animations` = `true` | Menor = balança mais antes de parar |
| `motion.spring_clamp` | cortar no tamanho final | bool | `true` | true/false | `appearance.animations` = `true` | Desligado = a janela passa do tamanho e volta (balanço) |
| `motion.popup_scale` | escala | inteiro | `92` | 30–100 (passo 1) % | `motion.popups` = `true` |  |

### 5.8 Aba «Tela cheia»

| Chave | Rótulo na aba | Tipo | Padrão | Faixa / valores | Requer | Descrição |
|---|---|---|---|---|---|---|
| `motion.fullscreen` | Animação de tela cheia | bool | `true` | true/false | `appearance.animations` = `true` | Super+F: a janela cresce do tamanho antigo até a tela toda, como o windowsMove do Hyprland (precisa de 'Animações ligadas') |
| `motion.fullscreen_ms` | Duração | inteiro | `800` | 100–2000 (passo 20) ms | `motion.fullscreen` = `true` | O windowsMove do Hyprland com speed 8 equivale a 800 ms |
| `motion.fullscreen_curve` | Curva | escolha | `hypr-overshot` | hypr-overshot · follow · ease-out · ios · hypr · ease · ease-in-out · snappy · overshoot · bounce · linear · custom | `motion.fullscreen` = `true` | hypr-overshot = a `overshot` do seu Hyprland (passa um pouco e volta) · follow = a curva global · custom = a de baixo |
| `motion.fullscreen_bezier` | Curva personalizada | x1,y1,x2,y2 | `0.13,0.99,0.29,1.05` | x1,y1,x2,y2 | `motion.fullscreen_curve` = `custom` | x1,y1,x2,y2 (x entre 0 e 1; y pode passar de 1). Ex. do Hyprland: 0.13,0.99,0.29,1.05 |
| `motion.fullscreen_fade` | Fade ao crescer | bool | `false` | true/false | `motion.fullscreen` = `true` | A janela clareia enquanto cresce (o Hyprland não faz isso) |
| `motion.fullscreen_fade_from` | opacidade inicial | inteiro | `85` | 0–100 (passo 5) % | `motion.fullscreen_fade` = `true` |  |

### 5.9 Aba «Barra»

| Chave | Rótulo na aba | Tipo | Padrão | Faixa / valores | Requer | Descrição |
|---|---|---|---|---|---|---|
| `bar.enabled` | Barra ligada | bool | `true` | true/false |  | Liga/desliga a barra inteira |
| `bar.preset` | Estilo pronto | escolha | `ilhas` | ilhas · minimalista · compacta · flutuante · vidro · cheia |  | ilhas (padrão) · minimalista (faixa fina e só o essencial) · compacta · flutuante · vidro · cheia. Troca espessura, margem, comprimento, opacidade e estilo de uma vez; a posição não muda |
| `bar.position` | Posição | escolha | `left` | left · right · top · bottom |  | Esquerda/direita = vertical; topo/base = horizontal |
| `bar.monitor` | Monitor | escolha | `primary` | primary · all · 0 · 1 · 2 |  | primary = só no principal; all = em todos; 0/1/2 = número do monitor |
| `bar.width` | Espessura | inteiro | `44` | 28–96 (passo 2) px |  | Largura (vertical) ou altura (horizontal); botões e ícones se ajustam a ela |
| `bar.length` | Comprimento | inteiro | `98` | 30–100 (passo 1) % |  | Quanto da borda da tela a barra ocupa |
| `bar.margin` | Margem da borda | inteiro | `8` | 0–40 (passo 1) px |  | Distância até a borda da tela |
| `bar.opacity` | Opacidade | inteiro | `88` | 0–100 (passo 2) % |  | Transparência do fundo da barra |
| `bar.radius` | Arredondamento | inteiro | `18` | 0–40 (passo 1) px |  |  |
| `bar.style` | Estilo da barra | escolha | `islands` | islands · solid |  | islands = uma pílula por módulo, com texto (rice2/Serpantinum). solid = faixa única só com ícones |
| `bar.island_opacity` | opacidade das pílulas | inteiro | `92` | 30–100 (passo 2) % | `bar.style` = `islands` | No estilo islands o fundo é de cada pílula; a 'Opacidade' da barra só vale no solid |
| `bar.battery_style` | Estilo da bateria | escolha | `circle` | circle · icon |  | circle = anel que enche com a carga, ícone dentro · icon = só o ícone por nível |
| `bar.workspace_style` | Estilo dos workspaces | escolha | `dots` | dots · numbers |  | Pílulas ou números |
| `bar.clock_24h` | Relógio 24h | bool | `true` | true/false |  | Desligado = 12h |
| `bar.show_seconds` | Mostrar segundos | bool | `true` | true/false |  |  |
| `bar.ws_anim_ms` | Animação dos workspaces na barra | inteiro | `140` | 0–600 (passo 20) ms |  | Só a bolinha da barra (a animação das janelas é outra, em Movimento). Menor = resposta mais rápida; 0 = instantâneo |
| `bar.modules.title` | Módulo: título da janela | bool | `true` | true/false |  | Nome da janela em foco (barra horizontal, estilo islands) |
| `bar.modules.sysmon` | Módulo: CPU / RAM / temp | bool | `true` | true/false |  | Uso do sistema ao lado do relógio de rede (barra horizontal) |
| `bar.modules.settings` | Módulo: engrenagem (serp) | bool | `true` | true/false |  | Abre/esconde um terminal flutuante com o serp. Atalho: Super+, |
| `bar.modules.power` | Módulo: energia | bool | `true` | true/false |  |  |
| `bar.modules.workspaces` | Módulo: workspaces | bool | `true` | true/false |  |  |
| `bar.modules.media` | Módulo: mídia | bool | `true` | true/false |  |  |
| `bar.modules.clock` | Módulo: relógio | bool | `true` | true/false |  |  |
| `bar.modules.weather` | Módulo: clima | bool | `true` | true/false |  | Precisa do clima ligado na aba Clima |
| `bar.modules.keyboard` | Módulo: teclado | bool | `true` | true/false |  |  |
| `bar.modules.network` | Módulo: rede | bool | `true` | true/false |  |  |
| `bar.modules.bluetooth` | Módulo: bluetooth | bool | `true` | true/false |  |  |
| `bar.modules.volume` | Módulo: volume | bool | `true` | true/false |  |  |
| `bar.modules.git` | Módulo: git | bool | `false` | true/false |  | Branch e alterações do repositório do terminal em foco |
| `bar.modules.containers` | Módulo: containers | bool | `false` | true/false |  | Docker/Podman rodando; clique abre o menu |
| `bar.modules.ports` | Módulo: portas abertas | bool | `false` | true/false |  | Processos seus escutando portas; clique para encerrar |
| `bar.modules.vpn` | Módulo: VPN / proxy | bool | `false` | true/false |  | Liga/desliga VPN (NetworkManager) e proxy do sistema |
| `bar.modules.disks` | Módulo: discos removíveis | bool | `false` | true/false |  | USB/SD: montar, desmontar e ejetar |
| `bar.modules.resources` | Módulo: recursos | bool | `false` | true/false |  | CPU/RAM/disco/rede e processos mais pesados |
| `bar.modules.battery` | Módulo: bateria | bool | `true` | true/false |  | Só aparece se houver bateria |

### 5.10 Aba «Canvas»

| Chave | Rótulo na aba | Tipo | Padrão | Faixa / valores | Requer | Descrição |
|---|---|---|---|---|---|---|
| `canvas.enabled` | Canvas ligado | bool | `false` | true/false |  | Widgets fixos na área de trabalho, ATRÁS das janelas — aparecem através de janelas translúcidas |
| `canvas.monitor` | Monitor | escolha | `primary` | primary · 0 · 1 · 2 | `canvas.enabled` = `true` | Em qual monitor aparece |
| `canvas.position` | Posição | escolha | `top-right` | top-right · top-left · bottom-right · bottom-left · center | `canvas.enabled` = `true` |  |
| `canvas.margin_x` | Margem horizontal | inteiro | `32` | 0–400 (passo 4) px | `canvas.enabled` = `true` | Já soma o espaço da barra se ela estiver nesse lado |
| `canvas.margin_y` | Margem vertical | inteiro | `32` | 0–400 (passo 4) px | `canvas.enabled` = `true` |  |
| `canvas.scale` | Tamanho | inteiro | `100` | 60–200 (passo 10) % | `canvas.enabled` = `true` | Escala de todos os widgets do canvas |
| `canvas.opacity` | Opacidade | inteiro | `100` | 10–100 (passo 5) % | `canvas.enabled` = `true` |  |
| `canvas.style` | Estilo das estatísticas | escolha | `rings` | rings · bars | `canvas.enabled` = `true` | Anéis ou barras |
| `canvas.see_through` | Ver através das janelas | bool | `true` | true/false | `canvas.enabled` = `true` | Desliga o blur das janelas para o canvas aparecer nítido por trás de terminais translúcidos |
| `canvas.clock` | Relógio | bool | `true` | true/false | `canvas.enabled` = `true` |  |
| `canvas.cpu` | CPU | bool | `true` | true/false | `canvas.enabled` = `true` |  |
| `canvas.ram` | Memória | bool | `true` | true/false | `canvas.enabled` = `true` |  |
| `canvas.disk` | Disco | bool | `true` | true/false | `canvas.enabled` = `true` |  |
| `canvas.temp` | Temperatura | bool | `false` | true/false | `canvas.enabled` = `true` |  |
| `canvas.weather` | Clima | bool | `true` | true/false | `canvas.enabled` = `true` | Precisa do clima ligado na aba Clima |
| `canvas.media` | Música tocando | bool | `false` | true/false | `canvas.enabled` = `true` | Artista e título do player |

### 5.11 Aba «Launcher»

| Chave | Rótulo na aba | Tipo | Padrão | Faixa / valores | Requer | Descrição |
|---|---|---|---|---|---|---|
| `launcher.preset` | Estilo pronto | escolha | `nori` | nori · minimalista · compacto · classico · spotlight · grade · vidro |  | nori (padrão) · minimalista · compacto · classico (estilo dmenu) · spotlight · grade · vidro. Troca todos os campos visuais de uma vez; depois você ajusta o que quiser |
| `launcher.position` | Posição | escolha | `center` | center · top · bottom |  |  |
| `launcher.width` | Largura | inteiro | `620` | 300–1400 (passo 20) px |  |  |
| `launcher.lines` | Linhas visíveis | inteiro | `8` | 3–15 (passo 1) |  |  |
| `launcher.radius` | Arredondamento | inteiro | `18` | 0–40 (passo 1) px |  |  |
| `launcher.opacity` | Opacidade | inteiro | `100` | 0–100 (passo 2) % |  | Transparência do fundo do launcher |
| `launcher.icons` | Mostrar ícones | bool | `true` | true/false |  |  |
| `launcher.icon_theme` | Tema de ícones | ícone | `Papirus-Dark` | glifo (texto livre; vazio = o do pacote) | `launcher.icons` = `true` |  |
| `launcher.layout` | Estilo da lista | escolha | `painel` | painel · lista · grade |  | painel: lista com a Nori e saudação ao lado · lista: só a lista · grade: ícones grandes em colunas |
| `launcher.columns` | colunas (grade) | inteiro | `3` | 2–6 (passo 1) | `launcher.layout` = `grade` |  |
| `launcher.greeting` | saudação do painel | texto | `Olá, {user}` | — | `launcher.layout` = `painel` | Texto ao lado da Nori; {user} vira o seu nome |
| `launcher.two_line` | Descrição do app ao lado do nome | bool | `true` | true/false |  | Texto menor e apagado depois do nome do app |
| `launcher.hints` | Dicas de teclas | bool | `true` | true/false |  | Linha discreta com Ctrl+Tab, Enter e Esc |
| `launcher.avatar` | Avatar da Nori na busca | bool | `true` | true/false |  | A cabeça da iguana ao lado do campo de busca |
| `launcher.search_icon` | Ícone de lupa | bool | `true` | true/false |  |  |
| `launcher.mode_bar` | Barra de modos | bool | `true` | true/false |  | Botões embaixo para trocar entre apps, calculadora, janelas, ssh, emoji, arquivos e web (precisa dos modos extras para mais de dois) |
| `launcher.input_position` | Campo de busca | escolha | `top` | top · bottom |  | Em cima ou embaixo da lista |
| `launcher.border` | Borda de destaque | inteiro | `2` | 0–6 (passo 1) px |  | 0 desliga a borda |
| `launcher.border_color` | cor da borda | escolha | `primary` | primary · secondary · tertiary · outline |  | Cores do tema do wallpaper |
| `launcher.selected` | Item selecionado | escolha | `preenchido` | preenchido · barra · contorno |  | preenchido · barra lateral · só contorno |
| `launcher.icon_size` | Tamanho dos ícones | inteiro | `32` | 16–96 (passo 4) px |  |  |
| `launcher.item_radius` | Arredondamento dos itens | inteiro | `12` | 0–30 (passo 1) px |  |  |
| `launcher.padding` | Espaçamento interno | inteiro | `14` | 4–40 (passo 2) px |  |  |
| `launcher.font_size` | Tamanho da fonte | inteiro | `0` | 0–28 (passo 1) pt |  | 0 usa o tamanho da fonte do sistema |
| `launcher.calculator` | Calculadora (Ctrl+Tab) | bool | `true` | true/false |  | Ctrl+Tab no launcher troca para a calculadora (qalc: unidades e moedas, ou avaliador próprio). Super+= abre direto nela |
| `launcher.extra_modes` | Modos extras (janelas, ssh, emoji, arquivos, web) | bool | `true` | true/false |  | Ctrl+Tab percorre: apps, calculadora, janelas, ssh, emoji, arquivos e web. Atalhos diretos: Super+O janelas · Super+. emoji · Super+/ web · Super+Shift+O arquivos · Super+Ctrl+S ssh |
| `launcher.web_engine` | buscador padrão (modo web) | escolha | `duckduckgo` | duckduckgo · google · brave · startpage | `launcher.extra_modes` = `true` | Usado quando você digita sem atalho (g, yt, gh, aw, w, maps, img, cr, tr) |
| `launcher.placeholder` | Texto de ajuda | texto | `O que a Nori procura hoje?` | — |  | Texto cinza do campo de busca |

### 5.12 Aba «Notificações»

| Chave | Rótulo na aba | Tipo | Padrão | Faixa / valores | Requer | Descrição |
|---|---|---|---|---|---|---|
| `notifications.preset` | Estilo pronto | escolha | `nori` | nori · minimalista · compacta · vidro · destaque |  | nori (padrão) · minimalista · compacta · vidro · destaque. Troca tamanho, cor, borda e ícone de uma vez; a posição não muda |
| `notifications.position` | Posição | escolha | `auto` | auto · top-left · top-center · top-right · left-center · center · right-center · bottom-left · bottom-center · bottom-right |  | Onde as notificações aparecem: cantos, centros das bordas ou o meio da tela. auto = lado oposto ao da barra |
| `notifications.offset_x` | distância horizontal da borda | inteiro | `16` | 0–400 (passo 4) px |  |  |
| `notifications.offset_y` | distância vertical da borda | inteiro | `16` | 0–400 (passo 4) px |  |  |
| `notifications.timeout` | Duração | inteiro | `6` | 0–60 (passo 1) s |  | 0 = fica até clicar |
| `notifications.width` | Largura | inteiro | `340` | 200–700 (passo 10) px |  |  |
| `notifications.icon_size` | Tamanho do ícone | inteiro | `48` | 16–96 (passo 4) px |  |  |
| `notifications.max_visible` | Máximo na tela | inteiro | `5` | 1–10 (passo 1) |  |  |
| `notifications.right_click` | Botão direito | escolha | `close_current` | close_current · close_all · context · do_action |  | close_current = fecha só essa · close_all = fecha todas · context = menu de ações · do_action = executa a ação padrão. O botão do meio fecha todas |
| `notifications.tint` | Cor do tema no fundo | inteiro | `16` | 0–60 (passo 2) % |  | Quanto das cores do wallpaper (matugen) tinge o fundo da notificação |
| `notifications.opacity` | Opacidade do fundo | inteiro | `94` | 30–100 (passo 2) % |  | Menos que 100 deixa o desfoque do picom aparecer atrás |
| `notifications.frame` | Borda | inteiro | `2` | 0–6 (passo 1) px |  |  |
| `notifications.show_app` | Mostrar o nome do app | bool | `true` | true/false |  | Linha pequena acima do título |
| `notifications.mascot` | Nori nas notificações | bool | `true` | true/false |  | Avatar da Nori como ícone padrão: dorme nas de baixa urgência e fica brava nas críticas |
| `notifications.progress_bar` | Barra de progresso | bool | `true` | true/false |  | Para volume, brilho etc. |

### 5.13 Aba «Painel de mídia»

| Chave | Rótulo na aba | Tipo | Padrão | Faixa / valores | Requer | Descrição |
|---|---|---|---|---|---|---|
| `media.width` | Largura | inteiro | `540` | 420–1000 (passo 10) px |  | Largura do painel que abre ao clicar no título da faixa (player + equalizador) |
| `media.height` | Altura | inteiro | `612` | 540–900 (passo 10) px |  | Altura total. A capa e os faders do equalizador crescem ou encolhem juntos para preencher |

### 5.13b Aba «Central de controle»

| Chave | Rótulo na aba | Tipo | Padrão | Faixa / valores | Requer | Descrição |
|---|---|---|---|---|---|---|
| `central.cards` | Cartões (ordem e visibilidade) | texto | `wifi,bluetooth,dnd,caffeine,night,power` | ids separados por vírgula |  | Ordem em que os cartões aparecem; o que não estiver na lista fica escondido. Id desconhecido ou repetido é erro de validação. **Não** é `sounds.control_center` (o som de abrir) |
| `central.compact` | Modo compacto | bool | `false` | true/false |  | Cartões, deslizadores e linhas de notificação mais baixos (cabe mais em 768p) |

### 5.14 Aba «Visão geral»

| Chave | Rótulo na aba | Tipo | Padrão | Faixa / valores | Requer | Descrição |
|---|---|---|---|---|---|---|
| `overview.columns` | Colunas da grade | inteiro | `5` | 1–10 (passo 1) |  | Quantos workspaces por linha na visão geral (Super+Ctrl+Tab ou botão direito nos workspaces da barra) |
| `overview.thumbnails` | Miniaturas dos workspaces escondidos | bool | `true` | true/false |  | Guarda a imagem de cada janela ao sair do workspace, para a visão geral e o Alt+Tab mostrarem as janelas de outros workspaces. Desligue se não quiser que imagens das janelas fiquem em ~/.cache/bspwm-serp/ws-thumbs |

### 5.15 Aba «Menu de energia»

| Chave | Rótulo na aba | Tipo | Padrão | Faixa / valores | Requer | Descrição |
|---|---|---|---|---|---|---|
| `power.confirm` | Pedir confirmação | bool | `true` | true/false |  | Encerrar sessão, reiniciar, desligar e hibernar pedem um segundo toque (Enter ou clique) para confirmar |
| `power.lock_before_suspend` | Bloquear antes de suspender | bool | `true` | true/false |  | A tela já aparece travada quando o computador acorda |

### 5.16 Aba «Terminal / Apps»

| Chave | Rótulo na aba | Tipo | Padrão | Faixa / valores | Requer | Descrição |
|---|---|---|---|---|---|---|
| `terminal.command` | Terminal padrão | programa | `ghostty` | sugere: ghostty · kitty · alacritty · wezterm · foot · xterm · konsole · gnome-terminal · st (texto livre) |  | Aberto pelo atalho do terminal |
| `terminal.opacity` | Opacidade do terminal | inteiro | `85` | 30–100 (passo 5) % |  | Precisa de picom + blur para ficar bonito |
| `terminal.blur` | Blur do terminal | bool | `true` | true/false |  |  |
| `terminal.padding` | Margem interna | inteiro | `12` | 0–40 (passo 1) px |  |  |
| `apps.file_manager` | Gerenciador de arquivos | programa | `nemo` | sugere: nemo · thunar · dolphin · nautilus · pcmanfm · caja · yazi (texto livre) |  |  |
| `apps.browser` | Navegador | programa | `brave` | sugere: brave · firefox · chromium · google-chrome-stable · zen-browser · qutebrowser · librewolf (texto livre) |  |  |
| `fetch.logo` | Logo do `nori fetch` | escolha | `nori` | nori · arch · linux · arquivo |  | O logo que gira (e o do fastfetch): nori = a iguana · arch · linux = pinguim · arquivo = a sua imagem (campo abaixo). Também: nori fetch --logo ~/logo.png |
| `fetch.style` | estilo do logo | escolha | `auto` | auto · ascii · cores · letras |  | ascii = a imagem em letras e algarismos nas cores do tema, girando como moeda (padrão) · cores = blocos coloridos (terminal 24 bits) · letras = nuvem 3D de letras e algarismos · auto = ascii para a Nori e imagens suas, letras 3D para Arch e pinguim |
| `fetch.logo_file` | imagem do seu logo | texto | `""` | livre | `fetch.logo` = `arquivo` | PNG com fundo transparente (ou de cor lisa), de qualquer distribuição ou projeto. Vale com o logo = arquivo |

### 5.17 Aba «Bloqueio»

| Chave | Rótulo na aba | Tipo | Padrão | Faixa / valores | Requer | Descrição |
|---|---|---|---|---|---|---|
| `lock.engine` | Tela de bloqueio | escolha | `serp` | serp · i3lock |  | serp = relógio grande, campo de senha com pontos e o dragão (visual do Serpantinum) · i3lock = i3lock-color com anel (mais simples) |
| `lock.mascot` | Mascote (iguana) | bool | `true` | true/false | `lock.engine` = `serp` | Passeia pela tela de bloqueio, faz pausas e vai espiar embaixo do campo de senha quando você digita |
| `lock.mascot_scale` | tamanho | inteiro | `125` | 50–300 (passo 5) % | `lock.mascot` = `true` | 125 = o tamanho do desenho original |
| `lock.mascot_colors` | cores | escolha | `albina` | albina · tema | `lock.mascot` = `true` | albina = pastel original (branca com rosa) · tema = pintada com as cores do matugen |
| `lock.fade` | Fade ao bloquear/desbloquear | bool | `true` | true/false | `lock.engine` = `serp` | Ao bloquear a interface surge suave sobre o papel de parede; ao desbloquear ela some e a tela revela a área de trabalho (o fade final precisa do picom) |
| `lock.fade_ms` | duração | inteiro | `900` | 100–2000 (passo 50) ms | `lock.fade` = `true` |  |
| `lock.moods` | Humor da Nori | bool | `true` | true/false | `lock.mascot` = `true` | Ela dorme (olhos fechados e Zzz) quando você fica parado e fica brava quando a senha está errada |
| `lock.sleep_after` | dorme após | inteiro | `25` | 5–300 (passo 5) s | `lock.moods` = `true` | Sem tocar em nada |
| `lock.media` | Mídia tocando na tela de bloqueio | bool | `true` | true/false | `lock.engine` = `serp` | Chip com artista e título (playerctl). Desligue se não quiser que apareça com a tela bloqueada |
| `lock.notif_count` | Quantidade de notificações | bool | `true` | true/false | `lock.engine` = `serp` | Chip só com o NÚMERO de notificações que chegaram enquanto bloqueado, nunca o conteúdo |
| `lock.screen_off` | Apagar o monitor após | inteiro | `60` | 0–600 (passo 10) s | `lock.engine` = `serp` | Sem tocar em nada (0 = nunca) |
| `lock.source` | Fundo | escolha | `wallpaper` | wallpaper · color |  | wallpaper = o seu wallpaper (ou um quadro do vídeo) desfocado · color = cor do tema |
| `lock.blur` | Desfoque | inteiro | `0` | 0–40 (passo 1) | `lock.source` = `wallpaper` | 0 = nítido |
| `lock.dim` | Escurecer o fundo | inteiro | `20` | 0–80 (passo 5) % | `lock.source` = `wallpaper` | O papel de parede aparece como é; um pouco de escuro ajuda o relógio a ficar legível |
| `lock.clock` | Relógio | bool | `true` | true/false |  |  |
| `lock.date` | Data | bool | `true` | true/false | `lock.clock` = `true` |  |
| `lock.time_size` | Tamanho do relógio | inteiro | `42` | 20–120 (passo 2) px | `lock.clock` = `true` |  |
| `lock.ring` | Anel de digitação | bool | `true` | true/false |  | Mostra cada tecla digitada e fica vermelho se a senha estiver errada |
| `lock.ring_radius` | Tamanho do anel | inteiro | `110` | 60–220 (passo 5) px | `lock.ring` = `true` |  |

### 5.18 Aba «Perfis»

| Chave | Rótulo na aba | Tipo | Padrão | Faixa / valores | Requer | Descrição |
|---|---|---|---|---|---|---|
| `perf.mode` | Perfil | escolha | `auto` | auto · estiloso · rapido · bateria · apresentacao |  | auto: bateria quando desconectado · estiloso: tudo como configurado · rapido: sem blur e animações curtas · bateria: economia total · apresentacao: sem animações, sem notificações, tela sempre ligada. Atalho: Super+Ctrl+P |
| `perf.on_battery` | no auto, na bateria usar | escolha | `bateria` | bateria · rapido · estiloso | `perf.mode` = `auto` | Perfil que o modo automático escolhe quando o carregador é desconectado |
| `perf.battery_hz` | taxa de atualização na bateria | inteiro | `48` | 0–144 (passo 6) Hz |  | 0 não mexe. O painel só aceita as taxas que oferece (veja `xrandr`); ao sair do perfil volta à maior |
| `perf.power_profile` | perfil de energia do sistema | bool | `true` | true/false |  | No perfil bateria troca para economia (power-profiles-daemon) e restaura depois |

### 5.19 Aba «Bateria»

| Chave | Rótulo na aba | Tipo | Padrão | Faixa / valores | Requer | Descrição |
|---|---|---|---|---|---|---|
| `battery.warn` | Avisar bateria baixa | bool | `true` | true/false |  | Notificação a cada nível, uma vez por descarga; some ao ligar o carregador |
| `battery.low` | 1º aviso | inteiro | `20` | 5–60 (passo 1) % | `battery.warn` = `true` |  |
| `battery.very_low` | 2º aviso (urgente) | inteiro | `10` | 3–40 (passo 1) % | `battery.warn` = `true` |  |
| `battery.critical` | Crítico | inteiro | `5` | 1–20 (passo 1) % | `battery.warn` = `true` |  |

### 5.20 Aba «Modo noturno»

| Chave | Rótulo na aba | Tipo | Padrão | Faixa / valores | Requer | Descrição |
|---|---|---|---|---|---|---|
| `night.enabled` | Modo noturno ligado | bool | `false` | true/false |  | Filtro de luz azul pelo horário. Super+N liga/desliga na hora (usa o redshift) |
| `night.start` | Começa às | HH:MM | `20:00` | HH:MM | `night.enabled` = `true` | Início da noite (HH:MM) |
| `night.end` | Termina às | HH:MM | `06:30` | HH:MM | `night.enabled` = `true` | Fim da noite (HH:MM) |
| `night.temperature` | Temperatura à noite | inteiro | `3500` | 1500–6500 (passo 100) K | `night.enabled` = `true` | Menor = mais alaranjado. 6500 = sem filtro |
| `night.brightness` | Brilho à noite | inteiro | `90` | 40–100 (passo 5) % | `night.enabled` = `true` |  |
| `night.day_temperature` | Temperatura de dia | inteiro | `6500` | 4000–6500 (passo 100) K | `night.enabled` = `true` | 6500 = cor natural da tela |
| `night.transition_min` | Transição | inteiro | `30` | 0–180 (passo 5) min | `night.enabled` = `true` | Quanto tempo leva para mudar de dia para noite |
| *(ação)* | Pré-visualizar agora (6 s)… | ação | — | — |  | Mostra o filtro com a intensidade configurada por 6 segundos e volta ao normal |

### 5.21 Aba «Clipboard»

| Chave | Rótulo na aba | Tipo | Padrão | Faixa / valores | Requer | Descrição |
|---|---|---|---|---|---|---|
| `clipboard.enabled` | Histórico ligado | bool | `true` | true/false |  | Super+V abre a lista. Atenção: o histórico pode guardar senhas copiadas — fica só no seu usuário (modo 600) |
| `clipboard.retention_days` | Guardar por | inteiro | `3` | 1–30 (passo 1) dias | `clipboard.enabled` = `true` | Itens mais antigos são apagados sozinhos |
| `clipboard.max_entries` | Máximo de itens | inteiro | `300` | 50–1000 (passo 50) | `clipboard.enabled` = `true` |  |
| `clipboard.max_item_kb` | Tamanho máximo por item | inteiro | `256` | 16–4096 (passo 64) KB | `clipboard.enabled` = `true` | Textos maiores não são guardados |
| `clipboard.images` | Guardar imagens | bool | `true` | true/false | `clipboard.enabled` = `true` | Prints e imagens copiadas (aparecem como miniatura na lista) |
| `clipboard.auto_paste` | Colar ao escolher | bool | `false` | true/false | `clipboard.enabled` = `true` | Envia Ctrl+V depois de escolher um item (não funciona em terminais que usam Ctrl+Shift+V) |
| `clipboard.primary` | Guardar seleção do mouse | bool | `false` | true/false | `clipboard.enabled` = `true` | Também registra o texto selecionado com o mouse |
| *(ação)* | No histórico agora | ação | — | — |  | Itens guardados, tamanho e idade do mais antigo |
| *(ação)* | Limpar histórico… | ação | — | — |  | Apaga todos os itens guardados |

### 5.22 Aba «Capturas»

| Chave | Rótulo na aba | Tipo | Padrão | Faixa / valores | Requer | Descrição |
|---|---|---|---|---|---|---|
| `screenshot.save` | Salvar arquivo | bool | `true` | true/false |  | PNG na pasta abaixo |
| `screenshot.dir` | Pasta | texto | `~/Pictures/Screenshots` | — | `screenshot.save` = `true` | Onde salvar (aceita ~/) |
| `screenshot.copy` | Copiar para a área de transferência | bool | `true` | true/false |  | Cola direto no Discord, navegador etc. |
| `screenshot.notify` | Notificação | bool | `true` | true/false |  | Mostra miniatura; clicar em 'Abrir' abre a imagem |
| `screenshot.on_release` | Capturar ao soltar o mouse | bool | `false` | true/false |  | Tira a captura assim que terminar de arrastar, sem clicar em Capturar |
| `screenshot.remember` | Lembrar a última seleção | bool | `false` | true/false |  | O overlay reabre com a região anterior (bom para repetir a mesma área) |
| `screenshot.cursor` | Incluir o cursor | bool | `false` | true/false |  |  |
| `screenshot.video_dir` | Pasta dos vídeos | texto | `~/Videos` | — |  | Gravações de tela (MP4) |
| `screenshot.video_fps` | FPS do vídeo | inteiro | `60` | 15–144 (passo 5) fps |  |  |
| `screenshot.video_desktop_audio` | Gravar áudio do sistema | bool | `true` | true/false |  | Lembra a última escolha feita no overlay |
| `screenshot.video_mic` | Gravar microfone | bool | `false` | true/false |  |  |
| `screenshot.delay` | Atraso | inteiro | `0` | 0–15 (passo 1) s |  | Espera antes de capturar (para abrir menus) |

### 5.23 Aba «Telas»

| Chave | Rótulo na aba | Tipo | Padrão | Faixa / valores | Requer | Descrição |
|---|---|---|---|---|---|---|
| `display.hotplug` | Vigiar conexão de monitores | bool | `true` | true/false |  | Detecta quando um monitor/projetor é ligado ou desligado |
| `display.on_connect` | Ao conectar um novo | escolha | `extend` | extend · mirror · nothing | `display.hotplug` = `true` | extend = estende; mirror = duplica (projetor); nothing = não faz nada |
| `display.workspaces` | Workspaces | escolha | `primary` | primary · split |  | primary = os 10 no principal; split = divide entre os monitores (vale após reiniciar o bspwm) |
| `display.panel_monitor` | Painéis abrem no monitor | escolha | `primary` | primary · pointer · focused |  | primary = o principal; pointer = onde está o mouse; focused = o da janela em foco (central de controle e demais painéis) |

### 5.24 Aba «Clima»

| Chave | Rótulo na aba | Tipo | Padrão | Faixa / valores | Requer | Descrição |
|---|---|---|---|---|---|---|
| `weather.enabled` | Clima ligado | bool | `false` | true/false |  | Faz requisições à open-meteo (e geolocalização por IP se 'auto') |
| `weather.location` | Localização | texto | `auto` | — | `weather.enabled` = `true` | 'auto' (por IP) ou o nome de uma cidade |
| `weather.unit` | Unidade | escolha | `metric` | metric · imperial | `weather.enabled` = `true` | metric = °C, imperial = °F |
| `weather.interval_min` | Atualizar a cada | inteiro | `15` | 5–180 (passo 5) min | `weather.enabled` = `true` |  |

### 5.25 Aba «Dev»

| Chave | Rótulo na aba | Tipo | Padrão | Faixa / valores | Requer | Descrição |
|---|---|---|---|---|---|---|
| `dev.interval` | Atualizar a cada | inteiro | `5` | 2–60 (passo 1) s |  | Intervalo das consultas dos módulos de programador na barra |
| `dev.engine` | Engine de containers | escolha | `auto` | auto · docker · podman |  | auto usa o primeiro que encontrar |
| `dev.proxy_host` | Proxy: host | texto | `127.0.0.1` | — |  | Usado pelo botão de proxy (ajuste do sistema, vale para GTK e navegadores) |
| `dev.proxy_port` | Proxy: porta | inteiro | `8080` | 1–65535 (passo 1) |  |  |
| `dev.icon_git` | Ícone: git | texto | `󰊢` | — |  |  |
| `dev.icon_containers` | Ícone: containers | texto | `󰡨` | — |  |  |
| `dev.icon_ports` | Ícone: portas | texto | `󰣳` | — |  |  |
| `dev.icon_vpn` | Ícone: VPN | texto | `󰖂` | — |  |  |
| `dev.icon_disks` | Ícone: discos | texto | `󰋊` | — |  |  |
| `dev.icon_resources` | Ícone: recursos | texto | `󰓅` | — |  |  |

### 5.26 Aba «Sons»

Sons de eventos (veja [21-sons.md](21-sons.md)). Tudo começa desligado (`sounds.enabled = false`). Os campos de evento guardam o **nome** de um som (embutido, seu ou do sistema), o **caminho** de um arquivo `.wav .ogg .oga .mp3 .flac .opus`, ou vazio (mudo). Na TUI: clique no ▶ ou `Espaço` toca o som atual; `Enter` abre a lista (↑↓ tocam, `Tab`/▶ Tocar toca o destacado).

| Chave | Rótulo na aba | Tipo | Padrão | Faixa / valores | Requer | Descrição |
|---|---|---|---|---|---|---|
| `sounds.enabled` | Sons de eventos | bool | `true` | true/false |  | Liga/desliga todos os sons abaixo. Começa desligado. Toca com pw-play/paplay, sem travar nada |
| `sounds.volume` | Volume dos sons | inteiro | `100` | 0–100 (passo 5) % | `sounds.enabled` = `true` | Independente do volume geral do sistema (multiplica por ele) |
| `sounds.mute_on_dnd` | Mudo no \"não perturbe\" | bool | `false` | true/false | `sounds.enabled` = `true` | Com as notificações pausadas (dunst) nenhum som toca |
| `sounds.notification` | Notificação | som | `nori-notify` | nome de um som, caminho de um arquivo de áudio, ou vazio (mudo) | `sounds.enabled` = `true` | ▶ (clique) ou Espaço toca o som atual · Enter abre a lista (↑↓ ouve, Tab ou o botão ▶ Tocar toca o destacado) · "(desligado)" deixa o evento mudo |
| `sounds.notification_critical` | Notificação crítica | som | `nori-alert` | nome de um som, caminho de um arquivo de áudio, ou vazio (mudo) | `sounds.enabled` = `true` | Urgência crítica do dunst |
| `sounds.lock` | Bloquear a tela | som | `nori-lock` | nome de um som, caminho de um arquivo de áudio, ou vazio (mudo) | `sounds.enabled` = `true` | Toca quando a tela de bloqueio assume |
| `sounds.unlock` | Desbloquear | som | `nori-unlock` | nome de um som, caminho de um arquivo de áudio, ou vazio (mudo) | `sounds.enabled` = `true` | Senha aceita |
| `sounds.wrong_password` | Senha errada | som | `nori-error` | nome de um som, caminho de um arquivo de áudio, ou vazio (mudo) | `sounds.enabled` = `true` | Na tela de bloqueio |
| `sounds.launcher` | Abrir o launcher | som | `message` | nome de um som, caminho de um arquivo de áudio, ou vazio (mudo) | `sounds.enabled` = `true` | Alt+Espaço e os modos extras |
| `sounds.power_menu` | Menu de energia | som | `bell` | nome de um som, caminho de um arquivo de áudio, ou vazio (mudo) | `sounds.enabled` = `true` | Super+Shift+E |
| `sounds.control_center` | Central de controle | som | `nori-pop` | nome de um som, caminho de um arquivo de áudio, ou vazio (mudo) | `sounds.enabled` = `true` | Super+C |
| `sounds.screenshot` | Captura de tela | som | `camera-shutter` | nome de um som, caminho de um arquivo de áudio, ou vazio (mudo) | `sounds.enabled` = `true` | Depois de uma captura |
| `sounds.battery_low` | Bateria baixa | som | `nori-alert` | nome de um som, caminho de um arquivo de áudio, ou vazio (mudo) | `sounds.enabled` = `true` | Os avisos de bateria (em vez do som de notificação) |
| `sounds.monitor` | Monitor conectado/alterado | som | `nori-chime` | nome de um som, caminho de um arquivo de áudio, ou vazio (mudo) | `sounds.enabled` = `true` | Quando a configuração de monitores muda |
| `sounds.session_start` | Início da sessão | som | `nori-chime` | nome de um som, caminho de um arquivo de áudio, ou vazio (mudo) | `sounds.enabled` = `true` | No login do bspwm |
| *(ação)* | Adicionar um som seu… | ação |  |  |  | Digite o caminho de um .wav/.ogg/.mp3/.flac: é copiado para ~/.config/bspwm-serp/sounds/ e aparece nos seletores |

### 5.27 Aba «Teclado»

O `bspwmrc` lê estes campos no login e roda o `setxkbmap`; `keyboard.manage = false` não mexe no teclado.

| Chave | Rótulo na aba | Tipo | Padrão | Faixa / valores | Requer | Descrição |
|---|---|---|---|---|---|---|
| `keyboard.manage` | O Nori configura o teclado | bool | `true` | true/false |  | Ligado: o bspwmrc roda o setxkbmap no login com o layout abaixo. Desligue se o seu layout já vem do sistema/Xorg |
| `keyboard.layout` | Layout | texto | `br` | livre | `keyboard.manage` = `true` | br, us, pt, de, fr… (setxkbmap -layout) |
| `keyboard.model` | Modelo | texto | `abnt2` | livre | `keyboard.manage` = `true` | abnt2, pc105… (vazio = padrão do sistema) |
| `keyboard.variant` | Variante | texto | `""` | livre | `keyboard.manage` = `true` | intl, dvorak, colemak… (vazio = nenhuma) |

### 5.28 Aba «Tmux»

Tema gerado, sessão por terminal e opções acrescentadas ao tmux (veja [19-tmux.md](19-tmux.md)). Só valem depois de `nori tmux install`.

| Chave | Rótulo na aba | Tipo | Padrão | Faixa / valores | Requer | Descrição |
|---|---|---|---|---|---|---|
| `tmux.enabled` | Tema do tmux | bool | `true` | true/false |  | Gera generated/tmux.conf com as cores do wallpaper (barra de status, bordas, seleção) e o recarrega nos tmux abertos. Só vale depois de `./install.sh tmux` (ou `nori tmux install`), que acrescenta UMA linha no fim do seu tmux.conf |
| `tmux.auto_session` | Uma sessão por terminal | bool | `false` | true/false |  | Cada terminal novo abre uma sessão nova do tmux, e ela some (com as janelas) quando o terminal fecha. Vale para o ghostty e o kitty (pelo arquivo de cores gerado); `nori tmux shell` faz o mesmo à mão |
| `tmux.style` | Estilo da barra de status | escolha | `pilulas` | pilulas · classico · minimalista | `tmux.enabled` = `true` |  |
| `tmux.status_position` | posição da barra | escolha | `bottom` | bottom · top | `tmux.enabled` = `true` |  |
| `tmux.titles` | Título do terminal com a sessão | bool | `true` | true/false | `tmux.enabled` = `true` | O título vira "[sessão] janela": a visão geral do tmux (Super+Alt+Tab) usa isso para achar o terminal de cada sessão |
| `tmux.mouse` | Mouse | bool | `false` | true/false | `tmux.enabled` = `true` | Clique para escolher painel/janela, arraste para redimensionar, roda para rolar |
| `tmux.vi_keys` | Teclas do vim no modo de cópia | bool | `false` | true/false | `tmux.enabled` = `true` | mode-keys vi |
| `tmux.clipboard` | Copiar para o clipboard do sistema | bool | `true` | true/false | `tmux.enabled` = `true` | set-clipboard on: o que você copia no tmux vai também para o clipboard (e para o histórico do Nori) |
| `tmux.passthrough` | Passar imagens e escapes | bool | `true` | true/false | `tmux.enabled` = `true` | allow-passthrough on: o `nori` e o `nori fetch` mostram a Nori em alta resolução dentro do tmux (ghostty/kitty) |
| `tmux.history` | Histórico (linhas) | inteiro | `0` | 0–200000 (passo 5000) | `tmux.enabled` = `true` | 0 = não mexe no valor do seu tmux.conf |

## 6. Campos fora do schema (listas e tabelas)

Estas partes do `Settings` não aparecem como campos simples em `schema::SECTIONS`; são editadas nas abas especiais da TUI ou à mão.

### 6.1 `[[autostart]]` — programas iniciados com o bspwm

Struct `AutoEntry` (`config.rs`): `cmd` (texto, padrão vazio) e `enabled` (bool, padrão `true`). O `apply` gera `generated/autostart.sh` com uma linha por entrada ativa (`lists::render_autostart`), que **não repete** o programa se `pgrep -f` já o encontrar.

```toml
[[autostart]]
cmd = "nm-applet"
enabled = true

[[autostart]]
cmd = "discord --start-minimized"
enabled = false
```

### 6.2 `[[rules]]` — regras por aplicativo

Struct `Rule`: `class` (WM_CLASS; descubra com `xprop WM_CLASS`), `opacity` (padrão `100`; válido 10–100 na edição), `state` (`tiled` · `floating` · `fullscreen`; padrão `tiled`) e `desktop` (`""` ou `1`–`10`). Geram `bspc rule -a` (`lists::render_bspc_rules`) e, quando `opacity < 100`, uma regra de opacidade do picom (`render_picom_rules`). Formato de edição na TUI: `Classe | 85 | floating | 3` (`lists::parse_rule`; classe só com letras, números e `_ . - * :`, até 60 caracteres).

```toml
[[rules]]
class = "Pavucontrol"
opacity = 90
state = "floating"
desktop = ""
```

### 6.3 `[[monitors]]` — layout de telas

Struct `MonitorCfg` (uma por saída do xrandr):

| Chave | Tipo | Padrão | Valores |
|---|---|---|---|
| `name` | texto | `""` | nome da saída (`serp display list`) |
| `enabled` | bool | `true` | |
| `primary` | bool | `false` | só um pode ser primário |
| `mode` | texto | `"auto"` | `auto` ou `1920x1080` |
| `rate` | decimal | `0.0` | `0` = automática |
| `scale` | inteiro (%) | `100` | zoom da interface (`xrandr --scale`) |
| `rotate` | texto | `"normal"` | `normal` · `left` · `right` · `inverted` |
| `position` | texto | `"auto"` | `auto` · `right-of:NOME` · `left-of:NOME` · `above:NOME` · `below:NOME` · `same-as:NOME` (espelha) · `abs:X,Y` |

Pela CLI: `serp display set HDMI-A-0 scale 150`, `serp display mirror`, etc. (veja [02-serp-cli.md](02-serp-cli.md)). Lista vazia (`monitors = []`) = "não mexer nos monitores".

**Validação:** `mode` precisa ser anunciado **pela saída** (qualquer proporção, inclusive ultrawide/retrato); `rate` só é usada se constar nas taxas anunciadas para aquele modo daquela saída (59,94 ≠ 60; `0` = automática do driver) e um valor não anunciado é recusado com a lista das taxas disponíveis. `position` aceita as relações da tabela, resolvidas por dependência e em qualquer ordem de enumeração; `same-as` cobre a área da saída referenciada (`--scale-from`) quando a resolução difere. Saída configurada que sumiu não é apagada daqui: só fica pendente até voltar (e não impede salvar as outras).

### 6.4 `[keybinds]` — veja §11.

### 6.5 Campo sem entrada no schema

`screenshot.freeze` (bool, padrão `true`: "congela a tela no instante do atalho antes de você selecionar a área") existe em `config.rs::Screenshot` e no `settings.example.toml`, mas **não tem `Field` em `schema.rs`**; edite-o à mão ou com `serp set screenshot.freeze false`.

### 6.6 `wallpaper` (raiz)

String que só existe **dentro de perfis completos**: o caminho do wallpaper a restaurar ao carregar o perfil. `Settings::save` sempre a zera no `settings.toml` (`clean.wallpaper.clear()`).

## 7. Presets de visual e perfis completos

Há quatro famílias de "presets": os **campos `preset`** de barra/launcher/notificações/movimento (estilos prontos) e os **presets de visual / perfis completos** de `serp preset`.

### 7.1 Estilos prontos por componente

Alterar `<seção>.preset` (TUI, `serp set` ou arquivo + `apply`) chama `with_preset` e **reescreve** os campos visuais. O que não está na tabela fica como estava. `matches_preset()` indica se os campos ainda batem (`serp motion status` mostra "(personalizado)" quando não).

**Barra** — `BAR_PRESETS` = `ilhas` (padrão), `minimalista`, `compacta`, `flutuante`, `vidro`, `cheia` (`Bar::with_preset`). A posição e o monitor nunca mudam; módulos de dev nunca são tocados:

| Preset | `style` | `width` | `margin` | `length` | `opacity` | `radius` | `island_opacity` | `workspace_style` | `show_seconds` | `battery_style` |
|---|---|---|---|---|---|---|---|---|---|---|
| `ilhas` | islands | 44 | 8 | 98 | 88 | 18 | 92 | dots | true | circle |
| `minimalista`* | solid | 32 | 0 | 100 | 55 | 0 | 30** | dots | false | icon |
| `compacta` | islands | 34 | 4 | 100 | 80 | 12 | 85 | dots | false | icon |
| `flutuante` | islands | 48 | 16 | 70 | 70 | 26 | 85 | dots | true | circle |
| `vidro` | solid | 40 | 10 | 96 | 45 | 20 | 60 | dots | false | circle |
| `cheia` | solid | 50 | 0 | 100 | 95 | 0 | 30** | numbers | true | circle |

\* `minimalista` também desliga os módulos `media`, `weather`, `keyboard`, `bluetooth`, `settings` e `sysmon`. \*\* o código aplica `island.max(30)` (o valor `0` da tabela interna vira 30, o mínimo do campo).

**Launcher** — `LAUNCHER_PRESETS` = `nori` (padrão), `minimalista`, `compacto`, `classico`, `spotlight`, `grade`, `vidro` (`Launcher::with_preset`). Preservam textos, buscador, modos extras e tema de ícones; `font_size` volta a `0`:

| Preset | layout | colunas | avatar | barra de modos | lupa | borda (cor) | selecionado | ícone | raio item | padding | dicas | largura | raio | opac. | linhas | ícones | posição |
|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|
| `nori` | painel | 3 | sim | sim | sim | 2 (primary) | preenchido | 32 | 12 | 14 | sim | 620 | 18 | 100 | 8 | sim | center |
| `minimalista` | lista | 3 | não | não | não | 0 (primary) | barra | 28 | 10 | 10 | não | 520 | 14 | 100 | 6 | sim | center |
| `compacto` | lista | 3 | não | não | sim | 1 (outline) | barra | 24 | 8 | 8 | não | 460 | 12 | 100 | 7 | sim | top |
| `classico` | lista | 3 | não | não | não | 0 (primary) | preenchido | 16 | 0 | 6 | não | 700 | 0 | 100 | 12 | não | top |
| `spotlight` | lista | 3 | não | não | sim | 0 (primary) | preenchido | 40 | 16 | 16 | não | 700 | 24 | 96 | 6 | sim | top |
| `grade` | grade | 4 | sim | sim | sim | 2 (primary) | contorno | 56 | 16 | 14 | sim | 760 | 26 | 100 | 3 | sim | center |
| `vidro` | painel | 3 | sim | sim | sim | 1 (outline) | preenchido | 32 | 16 | 16 | sim | 620 | 28 | 78 | 9 | sim | center |

(`two_line`: `sim` em `nori`, `spotlight` e `vidro`; `não` nos demais. `input_position` é `top` em todos.)

**Notificações** — `NOTIF_PRESETS` = `nori` (padrão), `minimalista`, `compacta`, `vidro`, `destaque`. A posição não muda:

| Preset | `width` | `icon_size` | `tint` | `opacity` | `frame` | `show_app` | `mascot` | `timeout` |
|---|---|---|---|---|---|---|---|---|
| `nori` | 340 | 48 | 16 | 94 | 2 | sim | sim | 6 |
| `minimalista` | 300 | 32 | 0 | 100 | 0 | não | não | 5 |
| `compacta` | 280 | 28 | 8 | 96 | 1 | não | sim | 4 |
| `vidro` | 340 | 48 | 22 | 70 | 1 | sim | sim | 6 |
| `destaque` | 400 | 64 | 30 | 96 | 3 | sim | sim | 8 |

**Movimento** — `MOTION_PRESETS` = `nenhuma`, `sutil`, `suave` (padrão), `fluida`, `elastica`, `rapida`, `hyprland` (`Motion::from_preset`, `Settings::apply_motion_preset`). Mudar `motion.preset` troca **todos** os parâmetros `motion.*` e liga/desliga `appearance.animations` (`nenhuma` desliga; os demais ligam). Diferenças em relação à base `suave` (curva `ease-out`, abrir 220 ms zoom 90 %, fechar 160 ms, geometria 280 ms, foco 180 ms, workspace 300 ms, popups 180 ms):

| Preset | Diferenças principais |
|---|---|
| `nenhuma` | `open`, `close`, `geometry`, `focus`, `workspace`, `popups`, `menu_roll`, `lock` = false |
| `sutil` | abrir/fechar/popup em `fade` (160/120/140 ms), geometria 200, foco 150, **sem** deslize de workspace; mola 180/18 |
| `fluida` | curva `pop`, abrir 200 ms a 80 %, fechar crescendo a 140 %, workspace 220 ms com curva `ios`, popups `slide-up` 100 ms; mola sem clamp |
| `elastica` | curva `overshoot`, abrir 340 ms a 70 %, geometria 420, workspace 420; mola 100/8 sem clamp |
| `rapida` | curva `snappy`, abrir 120 ms a 94 %, fechar 90, geometria 150, foco 100, workspace 180; mola 260/20 |
| `hyprland` | curva `hypr`, abrir 420 ms a 80 %, fechar 260 a 85 %, geometria 380, foco 260, workspace 460, popups 260 a 88 %; mola sem clamp |

Valores válidos de curvas e estilos: `motion::CURVES`, `WS_CURVES`, `FS_CURVES`, `STYLES`, `WS_STYLES` (já listados na aba *Movimento*/*Tela cheia*).

### 7.2 Presets de visual (`serp preset`)

Arquivos TOML parciais em `<raiz>/presets/NOME.toml`. Os 10 embutidos ficam em `serp/templates/presets/` e são **copiados para `presets/` se ainda não existirem** (`presets::ensure_builtin`, chamado por `list()`); editar a cópia em `presets/` vale, mas apagar/regravar um embutido não é permitido (`save` e `delete` recusam).

| Nome | O que faz (primeira linha do arquivo) |
|---|---|
| `serpantinum` | Visual padrão: arquivo só com comentário, ou seja, **todos os campos visuais voltam ao padrão** |
| `minimal` | sem blur/sombras/animações, barra fina no topo, Gruvbox |
| `glass` | muito blur, tudo translúcido e arredondado, cores do wallpaper |
| `compact-top` | barra no topo com números, Nord |
| `neon` | bordas grossas, barra à direita, Dracula |
| `retro` | Gruvbox, quadradão, bordas grossas, barra embaixo, sem efeitos |
| `light` | cores do wallpaper no modo claro |
| `cyber` | Tokyo Night, barra no topo com números, cantos retos, bordas finas |
| `pill-bottom` | barra curta e flutuante embaixo, cantos bem redondos |
| `hud` | tudo translúcido, sem blur, para ver o canvas através das janelas |

**O que um preset de visual altera** (`presets::merge`): `appearance`, `bar`, `launcher`, `fonts`, `icons`, `canvas`, `motion` (seções inteiras!), `theme.{matugen,static_theme,mode,scheme,prefer}` e `terminal.{opacity,blur,padding}`. **Não toca** atalhos, apps, autostart, regras, clima, monitores, pasta de wallpapers, notificações, bloqueio etc. Como as seções são substituídas por inteiro, o que o arquivo do preset não menciona **volta ao padrão** (o arquivo é lido com os defaults do serde).

```bash
serp preset list                       # embutidos, depois os seus, depois os perfis completos
serp preset load neon                  # mescla no settings.toml, salva e aplica
serp preset save meu-visual            # salva o visual atual (nome: letras, números, - e _, até 40)
serp preset delete meu-visual
```

### 7.3 Perfis completos (`--full` / `--all`)

Guardam **todas** as configurações (atalhos, autostart, regras, ícones…) mais o wallpaper atual (`presets::current_wallpaper`, lido de `~/.local/state/bspwm-serp/wallpaper`), em `presets/NOME.full.toml`. Carregar substitui o `Settings` inteiro e reaplica o wallpaper.

```bash
serp preset save trabalho --all
serp preset load trabalho --full
serp preset delete trabalho --full
```

Para levar presets e configuração a outra máquina: `serp export pacote.tar.gz` / `serp import pacote.tar.gz` (inclui `settings.toml`, `hooks/` e `presets/`; wallpapers não entram).

## 8. Backups automáticos

`Settings::save` chama `backup::snapshot_before(novo_texto)` **antes** de sobrescrever (`backup.rs`):

- guarda o conteúdo atual em `<raiz>/backups/settings-<unix-ts>.toml`;
- não cria backup se o texto novo é igual ao atual, se o atual está vazio, ou se o último backup já é idêntico;
- mantém no máximo **40** (`KEEP = 40`), apagando os mais antigos;
- `serp import` também registra um backup do estado anterior.

```bash
serp backup list          #  1  há 3m   (1 = mais recente)
serp backup restore 2     # restaura o 2º; o estado atual também é salvo antes (via Settings::save)
```

## 9. Recuperação de `settings.toml` quebrado

| Situação | O que acontece |
|---|---|
| TOML com erro e você roda um comando comum (`apply`, `get`, `set`…) | erro `parse de …/settings.toml: …` e nada é gravado |
| Início da sessão (`bspwm/bspwmrc` chama `serp safe-boot`) | se o arquivo não parseia: copia-o para `settings.quebrado-<ts>.toml`, restaura o backup **válido** mais recente (ou apaga o arquivo e volta ao padrão se não houver) e envia `notify-send -u critical` |
| Você mesmo | `serp safe-boot` (mesma lógica) ou `serp backup restore N` — ambos funcionam com o arquivo quebrado (`tolerant` em `main.rs`) |
| `serp doctor` | informa "settings.toml inválido: …" com a sugestão `serp safe-boot` |

Para consertar à mão, compare `settings.quebrado-*.toml` com um backup (`diff`) e corrija a linha apontada pela mensagem de parse.

## 10. Ganchos (hooks)

`serp/src/hooks.rs` executa scripts seus em eventos. Procura, por ordem: o arquivo `<raiz>/hooks/<evento>` e depois os arquivos de `<raiz>/hooks/<evento>.d/` em ordem alfabética. Cada script:

- precisa ter **permissão de execução** (senão é ignorado; `serp doctor` avisa);
- roda desacoplado via `timeout 15` (limite de 15 s), sem stdin/stdout/stderr;
- recebe `SERP_EVENT` (nome do evento) e `SERP_DIR` (raiz) no ambiente, mais variáveis do evento;
- nunca bloqueia nem faz o rice falhar.

| Evento (`hooks::EVENTS`) | Descrição | Quem dispara (verificado) |
|---|---|---|
| `session-start` | o bspwm iniciou | **nenhum gatilho encontrado** no código/scripts (só `serp hooks run session-start`) |
| `apply` | depois de gerar/aplicar | `main.rs::report` (após `apply`, `set`, `preset load`…); `SERP_PRIMARY` é enviada **vazia**, pois lê `appearance.accent`, que não existe (veja §13) |
| `wallpaper` | o wallpaper mudou (`SERP_WALLPAPER`) | **nenhum gatilho encontrado** |
| `monitors` | layout de monitores mudou | **nenhum gatilho encontrado** |
| `night` | modo noturno ligado/desligado à mão | **nenhum gatilho encontrado** |
| `screenshot` | captura feita | `scripts/shot.sh` (`serp hooks run screenshot`) |
| `recording-start` | gravação começou | `scripts/shot.sh` |
| `recording-stop` | gravação terminou | `scripts/shot.sh` |

```bash
mkdir -p ~/.config/bspwm-serp/hooks/apply.d
cat > ~/.config/bspwm-serp/hooks/apply.d/10-aviso <<'EOF'
#!/bin/sh
notify-send "Nori" "configuração aplicada ($SERP_EVENT)"
EOF
chmod +x ~/.config/bspwm-serp/hooks/apply.d/10-aviso
serp hooks list           # mostra pasta, eventos e scripts encontrados
serp hooks run apply      # dispara à mão para testar
```

Observação: `serp hooks run <evento>` não valida o nome do evento; qualquer nome procura `hooks/<nome>`. Eventos "sem gatilho" funcionam apenas se você os disparar manualmente.

## 11. Atalhos de teclado personalizados

O registro de atalhos é a constante **`BINDS`** em `serp/src/keybinds.rs` (struct `Bind { id, group, desc, key, cmd }`). O `serp apply` gera `sxhkd/sxhkdrc` a partir dele (`render_sxhkdrc`) e envia `SIGUSR1` ao sxhkd.

- `key` usa a sintaxe do sxhkd (`super + shift + e`, `XF86AudioMute`, `super + {1-9,0}`).
- No comando, `{terminal}`, `{files}` e `{browser}` são substituídos por `terminal.command`, `apps.file_manager`, `apps.browser`.
- Sobrescritas do usuário ficam em `[keybinds]` (`id = "combinação"`), **só as que você mudou**.
- Atalhos cujo `key` contém `{a,b}` (`is_pattern`) só permitem trocar o modificador.
- **Validação única** (`keybinds::validate_combo`), usada pelo diálogo da TUI, pela digitação manual, por `serp keys set`, por `serp set keybinds.ID …` e por `Settings::validate`: letra solta (sem Super/Ctrl/Alt) é recusada; valem sozinhas só `F1`–`F24`, teclas multimídia `XF86…`, `Print` e poucas de sistema; id desconhecido é erro; um padrão `{a,b}` exige as chaves.
- **Comparação**: modificadores são um **conjunto** (`ctrl + super + c` = `super + ctrl + c`, apelidos `mod4`/`mod1`/`control`), a tecla final é preservada, `{1-9,0}` é expandido (limite de 128 combinações por linha) e `super + 5` colide com `super + {1-9,0}`. Sintaxe que o Nori não analisa (acordes `a ; b`, `:`) é sinalizada em `:check` e fica fora da detecção de colisões.
- Com deslize de workspace ligado e picom oficial, `ws_goto/ws_prev/ws_next/ws_wheel/ws_send_wheel` passam a chamar `serp ws …` (`render_sxhkdrc`).

```bash
serp keys list                              # * = alterado por você
serp keys set terminal "super + Return"     # avisa se colidir com outro atalho
serp keys reset terminal
```

```toml
[keybinds]
terminal = "super + Return"
launcher = "super + space"
```

`serp keys set` com id inexistente falha: `atalho desconhecido: x (veja serp keys list)`. A detecção de conflito (`keybinds::conflicts`) só **avisa** (stderr), não impede.

Tabela completa de `BINDS` (70 atalhos; `~/…/` = `~/.config/bspwm-serp/`):

| id | Grupo | Descrição | Combinação padrão | Comando |
|---|---|---|---|---|
| `terminal` | Programas | Terminal | `super + t` | `{terminal}` |
| `files` | Programas | Gerenciador de arquivos | `super + e` | `{files}` |
| `browser` | Programas | Navegador | `super + b` | `{browser}` |
| `launcher` | Programas | Launcher | `alt + space` | `~/…/scripts/launcher.sh` |
| `wallpaper` | Programas | Escolher wallpaper | `super + w` | `~/…/bin/serp picker` |
| `power` | Programas | Menu de energia | `super + shift + e` | `~/…/bin/serp power` |
| `perf_menu` | Sessão | Perfil de desempenho (estiloso, rápido, bateria, apresentação) | `super + ctrl + p` | `~/…/bin/serp mode menu` |
| `control_center` | Programas | Central de controle | `super + c` | `~/…/bin/serp center` |
| `clipboard` | Programas | Histórico do clipboard | `super + v` | `~/…/bin/serp clip pick` |
| `anim_toggle` | Sessão | Liga/desliga todas as animações | `super + ctrl + a` | `~/…/bin/serp motion toggle` |
| `theme_toggle` | Sessão | Alternar tema claro/escuro (tudo) | `super + ctrl + t` | `~/…/bin/serp theme mode toggle` |
| `dev_resources` | Dev | Recursos (CPU/RAM/processos) | `super + ctrl + m` | `~/…/bin/serp dev menu resources` |
| `dev_ports` | Dev | Portas abertas | `super + ctrl + o` | `~/…/bin/serp dev menu ports` |
| `dev_containers` | Dev | Containers | `super + ctrl + d` | `~/…/bin/serp dev menu containers` |
| `dev_disks` | Dev | Discos removíveis | `super + ctrl + u` | `~/…/bin/serp dev menu disks` |
| `dev_vpn` | Dev | VPN / proxy | `super + ctrl + v` | `~/…/bin/serp dev menu vpn` |
| `dev_git` | Dev | Git do terminal em foco | `super + ctrl + g` | `~/…/bin/serp dev menu git` |
| `night` | Programas | Modo noturno liga/desliga | `super + n` | `~/…/bin/serp night toggle` |
| `display` | Programas | Menu de tela (projetor) | `super + shift + p` | `~/…/bin/serp display menu` |
| `lock` | Programas | Bloquear tela | `super + l` | `~/…/scripts/lock.sh` |
| `close` | Janelas | Fechar janela | `super + q` | `bspc node -c` |
| `kill` | Janelas | Matar janela | `super + shift + q` | `bspc node -k` |
| `float` | Janelas | Alternar flutuante | `super + g` | `bspc node -t '~floating'` |
| `pseudo` | Janelas | Alternar pseudo-tiled | `super + p` | `bspc node -t '~pseudo_tiled'` |
| `fullscreen` | Janelas | Tela cheia | `super + f` | `bspc node -t '~fullscreen'` |
| `monocle` | Janelas | Alternar monocle | `super + m` | `bspc desktop -l next` |
| `switcher` | Janelas | Alt+Tab com prévias das janelas | `alt + Tab` | `~/…/bin/serp switcher` |
| `switcher_rev` | Janelas | Alt+Tab ao contrário | `alt + shift + Tab` | `~/…/bin/serp switcher --reverse` |
| `overview` | Janelas | Visão geral dos workspaces | `super + ctrl + Tab` | `~/…/bin/serp overview` |
| `focus_next` | Janelas | Próxima janela | `super + Tab` | `bspc node -f next.local.!hidden.window` |
| `focus_prev` | Janelas | Janela anterior | `super + shift + Tab` | `bspc node -f prev.local.!hidden.window` |
| `focus_dir` | Janelas | Foco ←↓↑→ (só o modificador) | `super + {Left,Down,Up,Right}` | `bspc node -f {west,south,north,east}` |
| `swap_dir` | Janelas | Mover janela ←↓↑→ | `super + shift + {Left,Down,Up,Right}` | `bspc node -s {west,south,north,east}` |
| `resize_dir` | Janelas | Redimensionar ←↓↑→ | `super + ctrl + {Left,Down,Up,Right}` | `bspc node -z {left -40 0,bottom 0 40,top 0 -40,right 40 0}` |
| `presel_dir` | Janelas | Pré-seleção ←↓↑→ | `super + alt + {Left,Down,Up,Right}` | `bspc node -p {west,south,north,east}` |
| `presel_cancel` | Janelas | Cancelar pré-seleção | `super + ctrl + space` | `bspc node -p cancel` |
| `ws_goto` | Workspaces | Ir para workspace 1-10 | `super + {1-9,0}` | `bspc desktop -f '^{1-9,10}'` |
| `ws_send` | Workspaces | Enviar janela p/ workspace | `super + shift + {1-9,0}` | `bspc node -d '^{1-9,10}'` |
| `ws_prev` | Workspaces | Workspace anterior | `super + Prior` | `bspc desktop -f prev.local` |
| `ws_next` | Workspaces | Próximo workspace | `super + Next` | `bspc desktop -f next.local` |
| `settings_term` | Sessão | Configurações (serp) em terminal flutuante | `super + comma` | `~/…/scripts/settings-term.sh` |
| `notif_history` | Sessão | Histórico de notificações | `super + ctrl + n` | `~/…/bin/serp notif history` |
| `dnd_toggle` | Sessão | Não incomodar (liga/desliga) | `super + shift + n` | `~/…/bin/serp dnd toggle` |
| `caffeine_toggle` | Sessão | Caffeine: impedir bloqueio e suspensão | `super + ctrl + c` | `~/…/bin/serp caffeine toggle` |
| `dropdown` | Programas | Terminal suspenso (desce do topo) | `super + grave` | `~/…/scripts/dropdown.sh` |
| `launch_win` | Programas | Buscar janelas abertas | `super + o` | `~/…/scripts/launcher.sh janelas` |
| `launch_emoji` | Programas | Emoji | `super + period` | `~/…/scripts/launcher.sh emoji` |
| `launch_web` | Programas | Busca na web (g, yt, gh, aw…) | `super + slash` | `~/…/scripts/launcher.sh web` |
| `launch_files` | Programas | Buscar arquivos | `super + shift + o` | `~/…/scripts/launcher.sh arquivos` |
| `launch_ssh` | Programas | Servidores SSH | `super + ctrl + s` | `~/…/scripts/launcher.sh servidores` |
| `calc` | Programas | Calculadora | `super + equal` | `~/…/scripts/launcher.sh calc` |
| `ws_wheel` | Workspaces | Roda do mouse: workspace anterior/próximo | `super + button{4,5}` | `bspc desktop -f {prev,next}.local` |
| `ws_send_wheel` | Workspaces | Roda do mouse: leva a janela p/ o workspace anterior/próximo | `super + shift + button{4,5}` | `bspc node -d {prev,next}.local --follow` |
| `reload` | Sessão | Recarregar barra e atalhos | `super + shift + r` | `~/…/scripts/bar.sh; pkill -USR1 -x sxhkd` |
| `quit` | Sessão | Sair do bspwm | `super + shift + ctrl + Escape` | `bspc quit` |
| `vol_up` | Mídia | Volume + | `XF86AudioRaiseVolume` | `~/…/bin/serp audio up 5` |
| `vol_down` | Mídia | Volume − | `XF86AudioLowerVolume` | `~/…/bin/serp audio down 5` |
| `vol_mute` | Mídia | Mudo | `XF86AudioMute` | `~/…/bin/serp audio toggle` |
| `play` | Mídia | Play/Pause | `XF86AudioPlay` | `playerctl play-pause` |
| `next` | Mídia | Próxima faixa | `XF86AudioNext` | `playerctl next` |
| `prev` | Mídia | Faixa anterior | `XF86AudioPrev` | `playerctl previous` |
| `bright_up` | Mídia | Brilho + | `XF86MonBrightnessUp` | `brightnessctl set 5%+` |
| `bright_down` | Mídia | Brilho − | `XF86MonBrightnessDown` | `brightnessctl set 5%-` |
| `shot_area` | Mídia | Captura: selecionar área (foto/vídeo/editar/QR) | `super + shift + s` | `~/…/scripts/shot.sh area` |
| `shot_area2` | Mídia | Captura: selecionar área (Print) | `Print` | `~/…/scripts/shot.sh area` |
| `shot_edit` | Mídia | Captura: área e já abrir o editor | `shift + Print` | `~/…/scripts/shot.sh area --edit` |
| `shot_full` | Mídia | Captura: tela inteira | `super + Print` | `~/…/scripts/shot.sh full` |
| `shot_full_edit` | Mídia | Captura: tela inteira no editor | `super + shift + Print` | `~/…/scripts/shot.sh full --edit` |
| `shot_win` | Mídia | Captura: janela em foco | `super + alt + Print` | `~/…/scripts/shot.sh window` |
| `shot_rec` | Mídia | Gravar a tela (área) / parar gravação | `super + ctrl + Print` | `~/…/scripts/shot.sh area --video` |

## 12. Como modificar a configuração no código

Resumo (a receita passo a passo, com exemplo, está em [04-desenvolvimento.md](04-desenvolvimento.md#receita-a--adicionar-uma-configuração-nova)):

| Quero… | Arquivo(s) |
|---|---|
| mudar um **padrão** | `serp/src/config.rs` → `impl Default for <Struct>` (e `settings.example.toml`, que não é gerado) |
| mudar a **faixa/rótulo/ajuda** de um campo | `serp/src/schema.rs` → o `f!(...)` do campo em `SECTIONS` |
| usar o campo num arquivo gerado | `serp/src/render.rs` → `vars()` + `{{chave}}` no template em `serp/templates/` |
| criar/alterar um **preset de visual** | novo `serp/templates/presets/NOME.toml` + linha em `presets::BUILTIN` |
| criar/alterar um **estilo pronto** (barra, launcher, notificações) | `Bar::with_preset`, `Launcher::with_preset`, `Notifications::with_preset` e a constante `*_PRESETS` em `config.rs` |
| criar/alterar um **atalho** | `serp/src/keybinds.rs` → `BINDS` |
| criar um **evento de gancho** | `serp/src/hooks.rs` → `EVENTS` + chamada `hooks::run("evento", …)` ou `serp hooks run evento` num script |

Depois de qualquer mudança: `cd serp && cargo build --release && cargo test --release`, e `serp apply`.

## 13. Solução de problemas

| Sintoma | Causa | O que fazer |
|---|---|---|
| Mudei `settings.toml` e nada mudou | falta `serp apply`, ou não há sessão bspwm / `SERP_NO_RELOAD` definida | `serp apply`; confira `serp doctor` |
| Uma chave que escrevi sumiu | o `serp` reescreve o arquivo; chave desconhecida (typo) é descartada | confira a grafia na tabela da §5; recupere por `serp backup list` |
| `variável desconhecida 'x'` ao aplicar | template usa `{{x}}` sem entrada em `render::vars` | adicione a variável (receita A, passo 4) |
| Campo esmaecido na TUI / sem efeito | dependência (`Requer`) não satisfeita | ligue a chave indicada |
| `serp set` aceita valor que a TUI recusaria | o `set` só valida campos com `Field` no schema, e não valida `Time`/`Bezier`/texto | confira o formato (HH:MM; `x1,y1,x2,y2`) |
| Preset "esqueceu" minhas mudanças | presets de visual substituem seções inteiras | salve o seu estado antes (`serp preset save`), ou use `backup restore` |
| Gancho não roda | sem permissão de execução, ou evento sem gatilho | `chmod +x`; veja a tabela da §10; `serp hooks list` |
| `SERP_PRIMARY` vazia nos ganchos `apply` | ver abaixo | use `serp get` no script |

**Inconsistências conhecidas no código atual** (para quem for corrigir):

1. `main.rs::report` envia `SERP_PRIMARY` lendo `appearance.accent`, que **não existe** em `Settings`; o valor chega vazio aos ganchos.
2. Os eventos `session-start`, `wallpaper`, `monitors` e `night` constam em `hooks::EVENTS` e na descrição do `serp hooks list`, mas nenhum código/script os dispara (só `apply`, `screenshot`, `recording-start/stop`).
3. `settings.example.toml` está **desatualizado**: não contém, por exemplo, `launcher.preset`, `bar.preset`, `bar.style`, `lock.*`, `perf.*`, `schedule.*`, `power.*`, `overview.*`, `media.*`, `battery.*`, vários `motion.*` (workspace/tela cheia/mola) e `notifications.preset`. Como todas as chaves têm padrão, o arquivo continua válido; use a §5 como referência.
4. `schema.rs` está sendo reorganizado (a ordem das abas mudou durante a redação deste manual); a ordem aqui reflete o arquivo no momento da escrita.

## 14. Testes

Testes relacionados à configuração (`cargo test --release` em `serp/`):

| Módulo | O que cobre |
|---|---|
| `config.rs` (`launcher_preset_tests`, `bar_notif_preset_tests`) | presets do launcher/barra/notificações preservam o resto, `matches_preset`, e o padrão **é** o preset `nori`/`ilhas` |
| `backup.rs` | formato da idade do backup |
| `hooks.rs` | eventos únicos e conhecidos |
| `motion.rs` (21 testes) | curvas e regras de animação geradas |
| `perf.rs`, `schedule.rs` | camadas de perfil e de horário |

Não há teste automatizado que valide o `settings.example.toml`, nem que cada `Field` do schema tenha campo correspondente no `Settings`; ao adicionar um campo, confira com `serp get <chave>`.

## Veja também

- [01-arquitetura.md](01-arquitetura.md) — visão geral
- [02-serp-cli.md](02-serp-cli.md) — comandos `get`, `set`, `apply`, `preset`, `keys`, `backup`, `hooks`
- [02b-serp-tui.md](02b-serp-tui.md) — configurador interativo
- [04-desenvolvimento.md](04-desenvolvimento.md) — receitas para adicionar opções
- [13-perfis-horario-noturno.md](13-perfis-horario-noturno.md) — perfis de desempenho, tema por horário e modo noturno
- [15-notificacoes-e-launcher.md](15-notificacoes-e-launcher.md) · [07-barra-eww.md](07-barra-eww.md) · [14-tela-de-bloqueio.md](14-tela-de-bloqueio.md)
- [17-referencia-de-arquivos.md](17-referencia-de-arquivos.md) · [18-solucao-de-problemas.md](18-solucao-de-problemas.md)
