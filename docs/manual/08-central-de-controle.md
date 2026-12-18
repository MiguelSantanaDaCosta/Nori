# Central de controle (Super+C)

A central de controle é um painel gráfico próprio do Nori, escrito em Rust (x11rb + cairo/pango), que reúne em uma única janela a mídia em reprodução, seis atalhos (Wi-Fi, Bluetooth, não perturbe, caffeine, luz noturna e perfil de energia), os controles de volume e brilho, o volume por aplicativo e o histórico de notificações. Todo o código fica em `serp/src/controlcenter.rs` (970 linhas, incluindo testes).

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

![Central de controle](../screenshots/control-center.jpg)

---

## 1. Visão geral

```
┌──────────────────────────────────────┐  ← canto superior direito do monitor primário
│ (Nori)  Bom dia, usuário             │    cabeçalho: avatar com humor, saudação, data
│         terça-feira, 16 de dezembro  │
│ ┌──────────────────────────────────┐ │
│ │ [capa]  Título da faixa          │ │    cartão de mídia (playerctl)
│ │         Artista                  │ │
│ │         ⏮  ⏯  ⏭                  │ │
│ └──────────────────────────────────┘ │
│ ┌─────────────┐ ┌─────────────┐      │
│ │ Wi-Fi     › │ │ Bluetooth › │      │    6 cartões (grade 2 × 3)
│ ├─────────────┤ ├─────────────┤      │
│ │ Não perturbe│ │ Caffeine    │      │
│ ├─────────────┤ ├─────────────┤      │
│ │ Luz noturna │ │ Energia     │      │
│ └─────────────┘ └─────────────┘      │
│ 󰕾 ───────●──────────────  62%        │    volume geral (clique no ícone = mudo)
│ 󰃠 ─────────●────────────  50%        │    brilho (só se brightnessctl responder)
│ Aplicativos                          │
│ 󰎆 Brave  ──────●──────────  40%      │    até 5 apps (sink-inputs do PipeWire/Pulse)
│ Notificações · 3            Limpar   │
│ ▌App · Resumo                        │    histórico do dunst (até 4 linhas visíveis)
│ ▌corpo da notificação                │
└──────────────────────────────────────┘
```

Pontos principais:

- **Abre e fecha com a mesma tecla.** `serp center` (atalho `super + c`, definido em `serp/src/keybinds.rs`, identificador `control_center`) fecha a instância já aberta em vez de abrir uma segunda.
- **Não tem configurações próprias.** Não existe seção `[control_center]` no `settings.toml`; o painel usa apenas a paleta do tema (`palette::resolve`) e a fonte `fonts.ui`. Tamanho (400 px de largura) e posição são constantes no código.
- **Não trava.** Depois da leitura inicial, todo o estado é relido em uma thread de segundo plano e todo comando de ação roda em threads curtas.
- **A Nori reage ao estado:** dorme com "não perturbe", fica brava se há notificação crítica no histórico.

## 2. Como usar

Abrir/fechar: `Super+C`, ou `~/.config/bspwm-serp/bin/serp center` (também `nori center`, alias).

| Ação | Resultado |
|------|-----------|
| Clique esquerdo no cartão **Wi-Fi** / **Bluetooth** | liga/desliga o rádio (`nmcli radio wifi on\|off` / `bluetoothctl power on\|off`) |
| Clique esquerdo no **›** (últimos 38 px do cartão) ou **clique direito** em Wi-Fi/Bluetooth | fecha a central e abre o seletor (`serp net wifi` / `serp net bt`; ver [10-wifi-bluetooth.md](10-wifi-bluetooth.md)) |
| Clique no cartão **Não perturbe** | `dunstctl set-paused toggle` |
| Clique no cartão **Caffeine** | `serp caffeine toggle` (impede bloqueio, tela apagar e suspensão) |
| Clique esquerdo em **Luz noturna** | `serp night toggle`: liga/desliga **agora**, mesmo contra a agenda (modo manual; o cartão mostra "· manual") |
| Clique direito em **Luz noturna** | `serp night auto`: volta a seguir a agenda das configurações |
| Clique no cartão **Energia** | gira entre `power-saver` → `balanced` → `performance` (`powerprofilesctl set`) |
| Clique na área da mídia (fora dos botões) | fecha a central e abre o painel de mídia (`serp media`; ver [09-audio-equalizador.md](09-audio-equalizador.md)) |
| ⏮ ⏯ ⏭ | `playerctl previous` / `play-pause` / `next` |
| Clique/arraste num deslizador | ajusta volume, brilho ou volume do aplicativo |
| Roda do mouse sobre um deslizador | ±5 % por passo |
| Clique no ícone de volume (à esquerda do deslizador mestre) | mudo (`wpctl set-mute @DEFAULT_AUDIO_SINK@ toggle`) |
| Clique numa notificação | remove do histórico (`dunstctl history-rm ID`) |
| Clique em **Limpar** | `dunstctl history-clear` |
| `Esc` ou clique fora da janela | fecha |

Rótulos de energia (`profile_label`): `power-saver` = Economia, `balanced` = Equilibrado, `performance` = Desempenho. Se o `powerprofilesctl list` não listar um perfil, ele é pulado no ciclo.

## 3. Como funciona por dentro

### 3.1 Estruturas principais

| Item | Função |
|------|--------|
| `St` | instantâneo do estado do sistema: `wifi`, `ssid`, `bt`, `bt_dev`, `dnd`, `caf`, `night`, `night_manual: Option<bool>`, `prof`, `profs`, `vol`, `mute`, `bright: Option<f64>`, `apps: Vec<AppVol>`, `media: Option<Media>`, `notifs: Vec<Notif>` |
| `AppVol`, `Notif`, `Media` | linhas de apps, notificações e faixa atual |
| `Sl` | qual deslizador: `Master`, `Bright`, `App(id do fluxo)` (identidade estável, não posição) |
| `Tile` | cartão por **id**: `Wifi`, `Bt`, `Dnd`, `Caf`, `Night`, `Power` (`Opts` = ordem/visibilidade/compacto vindos de `[central]`) |
| `Hit` | o que existe sob o mouse/foco: `Tile(Tile)`, `Slider(Sl)`, `Mute`, `Prev`, `Play`, `Next`, `NotifRm(i)`, `NotifClear`, `MediaOpen` |
| `Lay` | geometria calculada por `lay(st, slots, nslots, &Opts)`: `notif_head`, `notif_rows`, `notif_h`, `tiles: Vec<(Tile, rect)>`, `sliders`, `apps_header`, `h`. A mesma geometria serve ao desenho, ao foco, ao clique e à rolagem |
| `App` | janela X11, superfície cairo (`frame`), paleta (`Pal`), `Model` (estado + saúde de cada provedor), `Hub`, `Executor`, `rx`/`tx`, `drag`, `hover`, `focus`, `toast`, `dirty`, `quit` |

### 3.2 Layout (`struct Lay`, função `lay`)

Constantes: `W = 400`, `PAD = 18`, `HEAD_H = 74`, `MEDIA_H = 104`, `TILE_H = 62`, `GAP = 10`, `NOTIF_H = 54`. A altura é calculada de cima para baixo:

```
y = PAD + HEAD_H + MEDIA_H + 12            → início dos cartões
6 cartões (2 colunas, tw = (W - 2·PAD - GAP)/2)
y += 3·TILE_H + 2·GAP + 16                 → deslizador mestre (altura 40, passo 44)
+ brilho            se st.bright.is_some() (passo 44)
+ "Aplicativos"      se houver apps: cabeçalho 28 + 52 por app (máx. `slots`)
+ "Notificações"     cabeçalho 30 + (NOTIF_H + 6) por linha (`nslots`, sempre ≥ 1)
h = y + PAD - 12
```

`run_inner` fixa a janela com `slots = apps.len().clamp(2, 5)` e `nslots = notifs.len().clamp(1, 4)` **medidos na abertura**. Consequências (verificadas no código; não há redimensionamento depois):

- a janela **não muda de altura** enquanto está aberta; apps que aparecem além de `slots` não são desenhados;
- se um app some, `lay` recalcula as posições (as linhas de notificação sobem), sobrando área vazia no fim;
- no máximo 4 notificações são visíveis, mas `parse_history` guarda até 20 e o cabeçalho mostra o total (`Notificações · N`).

### 3.3 Estado, provedores e ações (`ccstate.rs`, sem X11)

A janela **não consulta nada antes de aparecer**: o primeiro quadro é a estrutura com "Carregando…" nos cartões (`Health::Loading`) e só depois
cada provedor responde por conta própria. A lógica fica em `ccstate.rs`, que não depende de X11 e por isso é testada com backends simulados.

| Peça | Função |
|---|---|
| `Backend` / `run_bounded` | todo comando externo roda com **prazo** (consulta 2,5 s, ação 4 s) e **limite de saída** (256 KB). Estourou o prazo: o processo é morto **e recolhido**. Status ≠ 0 vira erro; programa ausente vira `Missing` |
| `Prov` | os provedores, separados: Wi-Fi, Bluetooth, áudio, brilho, energia, mídia, notificações, luz noturna, caffeine. Um serviço lento ou ausente **só afeta o seu cartão** |
| `Data` / `ProvErr` | resposta tipada de um provedor (ou `Missing(ferramenta)` / `Failed(motivo)`) |
| `Health` | `Loading`, `Ready`, `Unavailable("«x» não está instalado")`, `Error(motivo)`; aparece no cartão ("Carregando…", "Indisponível", "… · sem resposta") |
| `Hub` | dispara a consulta de cada provedor numa thread e devolve `Update { prov, generation, res }`. O ciclo de 2,5 s **pula** quem ainda está respondendo (serviço travado não acumula threads). Depois de uma ação, `refresh_after` consulta só o provedor afetado |
| `Model` | aplica as respostas: **descarta a que chegou atrasada** (geração menor que a já aplicada), mantém o último valor bom quando há erro e **segura o controle em uso** |
| `Executor` | até 3 ações ao mesmo tempo; valores de deslizador são **coalescidos por alvo** (vale o último); ações discretas (mudo, alternar Wi-Fi…) vão **em ordem** e nunca são descartadas; fila limitada a 64 (cheia = recusa e avisa); ao fechar, o valor final pendente ainda é entregue |

Controle em uso: ao arrastar (ou depois de clicar num cartão, até o comando terminar) o valor local vale e as respostas dos provedores não o
sobrescrevem; **os demais controles continuam recebendo atualizações**. Se o comando falha, a indicação otimista volta ao último valor
confirmado e um aviso aparece no rodapé da janela. Quando o comando termina com sucesso, o controle é solto e só o provedor afetado é reconsultado.

Fontes (mesmos comandos de antes): `nmcli radio wifi` e `nmcli -t -f active,ssid dev wifi`; `bluetoothctl show` e `devices Connected`;
`wpctl get-volume @DEFAULT_AUDIO_SINK@` + `pactl -f json list sink-inputs` (áudio e fluxos); `brightnessctl -m`; `powerprofilesctl get`/`list`;
`playerctl metadata`; `dunstctl is-paused`/`history`; `night::is_on`/`manual`; `notif::caffeine_on`. Com `NORI_DEMO=1` todos devolvem dados de exemplo.

**Aplicativos no mixer.** Cada fluxo (sink-input) é um controle próprio, identificado pelo `id` do fluxo — **não** pela posição nem pelo nome. Dois
fluxos do mesmo aplicativo aparecem separados e numerados ("Firefox (1)", "Firefox (2)"). Se um fluxo some (ou o mesmo id vira outro aplicativo),
a ação pendente dele é cancelada sem atingir nenhum outro.

**Capa.** `Media.cover` só vale se o arquivo já existe (`file://…` ou cache `~/.cache/bspwm-serp/cover-<hash>`); a capa remota (`cover_url`) é baixada em
segundo plano (`fetch_cover`: arquivo temporário, `--max-filesize` 5 MB, validada como imagem, `rename` para o cache) e só entra se ainda for a capa
da música atual. O painel de mídia continua usando `cover_path` (bloqueante, em thread própria).

### 3.4 Histórico de notificações (`parse_history`)

`dunstctl history` devolve JSON no formato `{"type":"aa{sv}","data":[[ {id:{data:N}, appname:{data:..}, summary:.., body:.., urgency:..}, ... ]]}`. `parse_history`:

1. lê `v["data"][0]` como lista; para cada item extrai `id`, `appname`, `summary`, `body` e `urgency` (cada um em `["data"]`);
2. troca `\n` por espaço no texto;
3. marca `critical` se `urgency` for `CRITICAL` (sem distinguir maiúsculas);
4. ordena por `id` decrescente (id maior = mais nova) e corta em 20.

JSON inválido devolve lista vazia (sem pânico). Cada linha é desenhada com barra de cor à esquerda: `error` da paleta se crítica, `primary` nas demais; corpo vazio mostra "(sem texto)"; lista vazia mostra "Tudo em dia ✨".

### 3.5 Humor da Nori (`load_nori`)

```
dnd ativo                       → generated/nori-sono.png
alguma notificação crítica      → generated/nori-brava.png
caso contrário                  → generated/nori.png
```

As imagens (128 px) são **geradas pelo `serp apply`** em `serp/src/apply.rs` (`Iguana::render_icon` com humores `idle`, `sleep`, `angry`), a cada apply, para acompanhar o tema. A central só as lê e as recorta num círculo de 60 px. Se o arquivo não existir (ex.: nunca rodou `apply`), `self.nori` fica `None` e o avatar simplesmente não é desenhado (sem erro). A saudação depende da hora local: `< 5` "Boa madrugada", `< 12` "Bom dia", `< 18` "Boa tarde", senão "Boa noite".

### 3.6 Luz noturna manual × automática

O cartão usa `night::is_on` e `night::manual` (`serp/src/night.rs`):

- `manual()` lê `~/.local/state/bspwm-serp/night-manual` (`on`/`off`; ausente = segue a agenda).
- Clique esquerdo → `serp night toggle` → `night::toggle`: se está ligada, `stop()` e grava `off`; senão renderiza a configuração, `force_on` (redshift fixo) e grava `on`.
- Clique direito → `serp night auto` → `night::auto`: apaga o arquivo de troca manual, roda `redshift -x` e, se `night.enabled`, reinicia o redshift com a agenda.
- Texto do cartão: `Ligada`/`Desligada` (automático) ou `Ligada · manual`/`Desligada · manual`.

Detalhes do modo noturno em [13-perfis-horario-noturno.md](13-perfis-horario-noturno.md).

### 3.7 Janela, entrada e threads

- Janela `override_redirect` (sem decoração, o bspwm não a gerencia), `WM_CLASS = serp-cc / SerpCC`, no monitor de `display.panel_monitor`
  (padrão: primário), encostada à direita e **nunca antes da borda esquerda** do monitor. A altura **acompanha o conteúdo**: cresce/encolhe quando chegam ou
  saem apps e notificações (`resize_if_needed`), até a área útil menos o que a barra reserva; o que não couber rola.
- Captura teclado (`grab_keyboard`, até 100 tentativas de 20 ms) e ponteiro. Clique fora fecha.
- **Teclado** (pelo mapa XKB do usuário, não por códigos fixos): `Tab`/`Shift+Tab` e `↑`/`↓` movem o **foco** (anel visível; nos cartões `↑↓` andam por linha da grade);
  `←`/`→` ajustam o deslizador em foco em 5 % (ou movem o foco); `Enter`/`Espaço` ativam; `j`/`k`/`PageUp`/`PageDown`/`Home`/`End` rolam; `Esc` fecha.
  O foco rola a região para ficar visível, e a última ação é alcançável por teclado e por mouse.
- Mouse: botão 1 (`click`), 3 (direito: luz noturna → auto; Wi-Fi/Bluetooth → seletor), 4/5 (roda: ±5 % no deslizador sob o cursor, senão rola).
- `hit(x, y)` testa: botões/área de mídia → "Limpar" → linhas de notificação → cartões (por **id**) → deslizadores (ícone de mudo no mestre).
- **Threads** (todas com o nome `nori-cc`): a principal (eventos X11 + desenho, laço de 10 ms); uma por consulta de provedor (curtas, com prazo); até 3 do executor;
  a da capa. Fechar o painel desenha a janela sumir primeiro, para de aceitar trabalho, entrega o valor final pendente (até 1,5 s) e encerra.
- Instância única: `$XDG_RUNTIME_DIR/serp-controlcenter.pid`.
- Desenho: cairo em `ImageSurface` RGB24; `present()` envia por `put_image` em faixas.

## 4. Arquivos, estado e cache

| Caminho | Quem escreve | Uso |
|---------|--------------|-----|
| `$XDG_RUNTIME_DIR/serp-controlcenter.pid` | `controlcenter::run` | instância única (apagado ao sair) |
| `~/.config/bspwm-serp/generated/nori.png`, `nori-sono.png`, `nori-brava.png` | `serp apply` (`apply.rs`) | avatares com humor |
| `~/.local/state/bspwm-serp/night-manual` | `night::set_manual` | troca manual da luz noturna |
| `~/.local/state/bspwm-serp/caffeine` | `notif.rs` | PID do `systemd-inhibit`/`sleep` do caffeine |
| `~/.cache/bspwm-serp/cover-<hash>` | `cover_path` | capas HTTP baixadas |
| `settings.toml` | — | só leitura: `fonts.ui` e tema |

## 5. Configuração e personalização

Seção opcional **`[central]`** (aba *Central de controle* do configurador). Não confundir com `sounds.control_center` (o som de abrir):

| Campo | Padrão | Efeito |
|---|---|---|
| `central.cards` | `wifi,bluetooth,dnd,caffeine,night,power` | ids dos cartões, **na ordem em que aparecem**; o que não estiver na lista fica **escondido**. Id desconhecido ou repetido é erro de validação |
| `central.compact` | `false` | cartões, deslizadores e linhas de notificação mais baixos (cabe mais em 768p) |

O cartão é identificado pelo **id**, não pela posição: depois de mover o Wi-Fi, ele continua controlando o Wi-Fi (`Tile`, `Hit::Tile(Tile)`).
A aparência padrão não muda. Outros fatores:

| Configuração | Efeito |
|--------------|--------|
| `fonts.ui` | fonte dos textos |
| tema/paleta (`palette::resolve`) | cores `bg`, `surface`, `surface_hi`, `text`, `subtext`, `primary`, `on_primary`, `error` |
| `display.panel_monitor` | em qual monitor a central abre |
| `night.*`, `schedule.night_light` | comportamento da luz noturna |
| atalho `control_center` | em `keybinds.rs` (editável pelo serp) |

Ícones usam a fonte `Symbols Nerd Font Mono` (constante `ICONS`); sem ela, aparecem quadrados.

### 5.1 Como adicionar um cartão

1. **Identidade:** acrescente uma variante em `Tile` (`id`, `from_id`, `prov`, `control`) e o id em `config::CENTRAL_CARDS`.
2. **Estado:** um provedor em `ccstate::Prov` + `Data` + a consulta em `query` (com prazo, via `Backend`); aplique em `Model::merge`.
3. **Cartão:** o ícone/nome/subtítulo em `App::tile_info`; a ação em `App::activate_tile` (use `self.m.set_local_b(...)` para a resposta imediata e
   `self.discrete(...)` para o comando: ele reverte sozinho se falhar).
4. A grade tem 2 colunas e se ajusta ao número de cartões (`lay`). Se o cartão abre algo com o botão direito, estenda o `match` do botão 3 em `run_inner`.
5. `cargo test` (há testes de ordem/visibilidade em `controlcenter::tests` e de modelo/executor em `ccstate::tests`).

### 5.2 Como adicionar um deslizador

1. Variante em `Sl`, em `Target`/`Control` (`ccstate.rs`, com o comando em `Target::command`) e o valor em `slider_value`/`Model::get`/`put`.
2. Em `lay`, empurre `(Sl::Nova, y, altura)` em `sliders`.
3. Em `draw`, um braço no `match *s` chamando o *closure* `slider(...)`.
4. O arraste, a coalescência e o valor final já são do `Executor`; não crie threads por conta própria.

### 5.3 Como mudar tamanho e posição

- Largura: constante `W` (afeta `TRACK_X1`, que depende de `W`).
- Posição: `let (px, py) = (mx + mw - W as i32 - 14, my + 58)` em `run_inner`.
- Máximo de apps/notificações visíveis: `min(5)` e `clamp(1, 4)` em `App::lay`.
- Intervalo de atualização: `Duration::from_millis(2500)` no laço de `run_inner` (`hub.tick()`).

## 6. Instalação e dependências

Componente do instalador: **`central`** (veja `./install.sh --components`; entrada em `COMPONENTS` de `install.sh`). Comandos verificados: `nmcli bluetoothctl brightnessctl powerprofilesctl playerctl wpctl pactl dunstctl`.

```
./install.sh --component central --deps     # instala o que falta
./install.sh --component central --check    # só confere
```

| Comando | Arch | Debian/Ubuntu | Fedora |
|---------|------|---------------|--------|
| `nmcli` | `networkmanager` | `network-manager` | `NetworkManager` |
| `bluetoothctl` | `bluez-utils` | `bluez` | `bluez` |
| `brightnessctl` | `brightnessctl` | `brightnessctl` | `brightnessctl` |
| `powerprofilesctl` | `power-profiles-daemon` | `power-profiles-daemon` | `power-profiles-daemon` |
| `playerctl` | `playerctl` | `playerctl` | `playerctl` |
| `wpctl` | `wireplumber` | `wireplumber` | `wireplumber` |
| `pactl` | `libpulse` | `pulseaudio-utils` | `pulseaudio-utils` |
| `dunstctl` | `dunst` | `dunst` | `dunst` |

Todos são opcionais (`0` em `DEPS_TABLE`): o que faltar apenas deixa a respectiva informação vazia. `curl` é usado para capas HTTP. Sem `brightnessctl` (ou em máquina sem backlight), o deslizador de brilho some.

## 7. Solução de problemas

| Sintoma | Causa provável | O que fazer |
|---------|----------------|-------------|
| Nada acontece em `Super+C` | `serp` fora do caminho do atalho, ou sxhkd não recarregou | rode `bin/serp center` no terminal e leia o erro; confira o atalho com o gerenciador de atalhos do serp |
| Erro "não consegui capturar o teclado" | outro programa mantém o teclado capturado (menu, outro painel) | feche o outro painel e tente de novo |
| Abre e fecha sozinha | havia instância "presa": o PID antigo ainda era um `serp ... center` | `rm $XDG_RUNTIME_DIR/serp-controlcenter.pid` e reabra |
| Abertura lenta (>1 s) | a leitura inicial é síncrona; algum comando demora (rede, `curl` da capa) | execute cada comando da tabela 3.3 à mão e veja qual demora |
| Sem deslizador de brilho | `brightnessctl -m` sem saída (sem backlight/permissão) | instale `brightnessctl` e adicione o usuário ao grupo `video`, se necessário |
| "Aplicativos" vazio | nada tocando, ou `pactl` ausente | `pactl -f json list sink-inputs` |
| Energia mostra "—" | `power-profiles-daemon` parado | inicie o serviço do daemon |
| Avatar da Nori ausente | `generated/nori*.png` não existem | rode `serp apply` |
| Notificações não aparecem | o dunst não está rodando ou o histórico está vazio | `dunstctl history`; o histórico é do dunst, não do serp |
| Luz noturna "Ligada · manual" não muda à noite | há troca manual em vigor | clique direito no cartão (`night auto`) |
| Ícones viram quadrados | falta `Symbols Nerd Font Mono` | instale a fonte (o `install.sh` baixa a Symbols Nerd Font) |

## 8. Testes e desenvolvimento

Testes unitários (`cargo test controlcenter` em `serp/`): `le_volume_e_brilho` (`parse_wpctl`, `parse_brightness`), `le_volume_por_aplicativo` (`parse_sink_inputs`, deduplicação), `le_o_historico_do_dunst` (`parse_history`: ordem, `critical`, quebra de linha), `perfil_de_energia_gira` (`next_profile`) e `layout_cresce_com_apps_e_acha_cartoes` (`lay`: altura cresce >90 px com 2 apps, 6 cartões dentro da janela).

Teste manual (sem alterar o sistema): abra com `Super+C`, passe o mouse sobre os controles (o destaque confirma o `hit`), arraste um deslizador. Para depurar o parsing sem abrir a janela, execute à mão `dunstctl history | head`, `brightnessctl -m`, `pactl -f json list sink-inputs`.

Armadilhas:

- Os cartões 0 e 1 (Wi-Fi/Bluetooth) têm tratamento especial (`i < 2`, `›`); ao reordenar cartões, ajuste `click`, o desenho do `󰅂` e o botão 3.
- O índice `4` (luz noturna) está fixo no botão direito (`Hit::Tile(4)`).
- As ações mudam o estado local antes de o comando terminar; a releitura após 450 ms corrige se o comando falhou.
- Conectar de verdade, alternar rádios e trocar perfis de energia não foram exercitados de ponta a ponta durante a escrita deste manual (só a leitura do código).

## Veja também

- [09-audio-equalizador.md](09-audio-equalizador.md) — painel de mídia aberto pelo cartão de mídia
- [10-wifi-bluetooth.md](10-wifi-bluetooth.md) — seletores abertos pelo ›
- [13-perfis-horario-noturno.md](13-perfis-horario-noturno.md) — luz noturna e agenda
- [15-notificacoes-e-launcher.md](15-notificacoes-e-launcher.md) — dunst, histórico e caffeine
- [03-configuracao.md](03-configuracao.md), [05-instalacao.md](05-instalacao.md), [04-desenvolvimento.md](04-desenvolvimento.md), [18-solucao-de-problemas.md](18-solucao-de-problemas.md)
