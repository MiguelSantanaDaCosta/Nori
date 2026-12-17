# Áudio, painel de mídia e equalizador

Este manual cobre as três peças de som do Nori: o **módulo de áudio** (`serp audio`, volume/mudo/status para a barra e os atalhos), o **painel de mídia** (player MPRIS com capa, progresso e o equalizador embutido) e o **equalizador de 10 bandas** de verdade, construído sobre um `filter-chain` do PipeWire, com espectro ao vivo.

Arquivos: `serp/src/audio.rs`, `serp/src/mediapanel.rs`, `serp/src/eq.rs`, `serp/src/audiopanel.rs`.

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

![Painel do player com o equalizador](../screenshots/media-eq.jpg)
![Painel de áudio](../screenshots/audio-panel.jpg)

---

## 1. Visão geral

| Peça | Comando | Arquivo | O que é |
|------|---------|---------|---------|
| Módulo de áudio | `serp audio toggle\|up [N]\|down [N]\|status\|watch [--json]` | `audio.rs` | volume geral e mudo; alimenta o ícone de volume da barra |
| Painel de mídia | `serp media` | `mediapanel.rs` | capa, título, progresso/seek, controles, volume do player, chips de players e o EQ embutido |
| Equalizador | `serp audio eq on\|off\|toggle\|status\|restore\|preset X\|set N dB` | `eq.rs` | liga/desliga o `filter-chain`, ganhos, predefinições, estado em `eq.json` |
| Painel de áudio | `serp audio panel` | `audiopanel.rs` | anel de volume + EQ de 10 bandas; também fornece o espectro (FFT) usado pelo painel de mídia |

Como o equalizador age sobre **o som de todo o sistema** (é uma saída virtual), ele aparece como a saída padrão enquanto está ligado.

### Roteamento de áudio

```
EQ DESLIGADO
  aplicativos ──► [saída padrão = dispositivo real, ex. alsa_output.pci-…] ──► alto-falantes

EQ LIGADO  (processo `pipewire -c generated/nori-eq.conf`, filter-chain)
  aplicativos ──► [nori_eq_sink  (sink virtual, "Nori Equalizer", volume 100 %)]
                         │  capture.props: media.class = Audio/Sink
                         ▼
        eq_band_1 ─► eq_band_2 ─► … ─► eq_band_10      (10 × bq_peaking em série, Q = 1.0)
                         │  playback.props: node = nori_eq_out, target.object = <prev_sink>
                         ▼
                [dispositivo real = prev_sink] ──► alto-falantes

  barra/atalhos (wpctl @DEFAULT_AUDIO_SINK@) ──► agem no nori_eq_sink (o padrão), não no dispositivo
  espectro: pw-cat grava o *monitor* da saída padrão (stream.capture.sink=true)
```

## 2. Como usar

### 2.1 Barra e atalhos (módulo de áudio)

Na barra (`eww/eww.yuck`, gerado de `serp/templates/eww.yuck.tpl`), o ícone de volume faz:

| Gesto | Comando |
|-------|---------|
| clique | `serp audio toggle` |
| rolar | `serp audio up 5` / `serp audio down 5` |
| botão direito | `setsid -f serp media` (painel de mídia) |
| clique no título da faixa (ilha de mídia) | `setsid -f serp media` |

```
serp audio toggle            alterna mudo
serp audio up [N]            +N % (padrão 5), nunca passa de 100 %, tira o mudo
serp audio down [N]          −N %, nunca abaixo de 0 %
serp audio status [--json]   uma linha: "󰕾 70%" / "󰖀 20%" / "󰝟 mudo"  ou  {"v":70,"l":2,"m":false}
serp audio watch [--json]    imprime uma linha a cada mudança (a barra escuta este processo)
serp audio panel             painel de áudio (anel de volume + EQ)
serp audio eq …              equalizador (seção 2.3)
```

### 2.2 Painel de mídia (`serp media`)

Abre perto da barra, no monitor onde está o mouse. Fecha com o mesmo comando, `Esc` ou clique fora.

| Entrada | Efeito |
|---------|--------|
| clique/arraste na barra de progresso | vai para o ponto (`playerctl position SEG`); só ao soltar o comando é enviado |
| roda sobre o progresso | ±5 s (`position 5+` / `5-`) |
| ⇄ ⏮ ⏯ ⏭ ↻ | `shuffle toggle`, `previous`, `play-pause`, `next`, `loop` (gira `None → Playlist → Track → None`) |
| clique/arraste/roda no volume | volume **do player** (`playerctl volume 0.NN`, roda ±0,05) |
| chips (se houver mais de um player) | escolhe o player; até 4 chips, nome = texto antes do primeiro `.` |
| botão **EQ ligado/desligado** | `eq::start` / `eq::stop` |
| predefinições | Flat, Graves, Vocal, Noite, V |
| arrastar fader / roda sobre o fader / escolher predefinição | **só muda o rascunho na tela** (ganho em passos de 0,5 dB, −12 a +12). O som não muda ainda; o botão **Aplicar** acende e aparece "● alterações não aplicadas" |
| botão **Aplicar** (ou `Enter`) | manda os ganhos ao PipeWire (numa thread, a janela não espera); se o EQ está desligado, só grava (vale quando você ligar) |
| botão **Desfazer** (ou `Z`) | volta o rascunho ao que está aplicado |
| teclado | `E` liga/desliga EQ · `Enter` aplica · `Z` desfaz · `Espaço` play/pausa · `←`/`→` −/+5 s · `↑`/`↓` volume do player ±5 % · `N`/`P` próxima/anterior · `Esc` fecha (fechar com alterações pendentes as descarta) |

Os botões Desfazer/Aplicar ficam na linha do título do equalizador, à esquerda do interruptor (a altura do painel é configurável e não sobra linha livre abaixo do quadro). Aplicar/Desfazer ficam apagados quando não há nada pendente.

### 2.3 Equalizador pela linha de comando

```
serp audio eq on|off|toggle|restore
serp audio eq status
serp audio eq preset flat|bass|vocal|night|vshape
serp audio eq set 3 +4.5          # banda 1 a 10, em dB (limitado a ±12 ao gerar/aplicar)
```

`status` imprime, por exemplo:

```
eq: ligado · predefinição: flat · saída padrão: nori_eq_sink
ganhos (dB): +0.0 +0.0 +0.0 +0.0 +0.0 +0.0 +0.0 +0.0 +0.0 +0.0
```

Bandas e predefinições (`FREQS`, `LABELS`, `PRESETS` em `eq.rs`):

| # | 1 | 2 | 3 | 4 | 5 | 6 | 7 | 8 | 9 | 10 |
|---|---|---|---|---|---|---|---|---|---|----|
| Hz | 31 | 62 | 125 | 250 | 500 | 1000 | 2000 | 4000 | 8000 | 16000 |

| id | Nome | Ganhos (dB) |
|----|------|-------------|
| `flat` | Flat | 0 0 0 0 0 0 0 0 0 0 |
| `bass` | Graves | 7,5 6 3,5 1 −0,5 0 1 2 3 3,5 |
| `vocal` | Vocal | −3 −2 0 2 4,5 5,5 4 2 0 −1 |
| `night` | Noite | −4 −2,5 0 1,5 2 1,5 0 −2 −4 −5 |
| `vshape` | V | 6 4,5 1,5 −1,5 −3 −2 1 3,5 5,5 6,5 |

### 2.4 Painel de áudio (`serp audio panel`)

Janela de 780 × 468 px: à esquerda, a saída atual (descrição do dispositivo **real**, mesmo com o EQ ligado), anel de volume (arraste; role; botões −5, mudo, +5); à direita, interruptor do EQ, predefinições e 10 faders sobre o espectro, com os botões **Desfazer** e **Aplicar** abaixo do quadro. Como no painel de mídia, arrastar os faders ou escolher uma predefinição só muda o rascunho; o som muda no **Aplicar**. Teclas: `M` muda · `↑`/`↓` volume ±5 · `E` liga/desliga o EQ · `Enter` aplica · `Z` desfaz · `Esc` fecha.

> **Observação (inconsistência):** o comentário de `audiopanel.rs` diz "botão direito no volume da barra", mas o `eww.yuck` (e o template) ligam o botão direito do volume a `serp media`, e nenhum atalho/template chama `serp audio panel`. Hoje esse painel só abre pela linha de comando.

## 3. Como funciona por dentro

### 3.1 Módulo de áudio (`audio.rs`)

Reescrito do zero (ver `NOTICE.md`); a interface é a mesma de antes.

- **Backend** (`detect`): `wpctl` se estiver no `PATH`; senão `pactl`; senão erro "nem wpctl nem pactl encontrados".
- **Leitura** (`get_state`): `wpctl get-volume @DEFAULT_AUDIO_SINK@` → `parse_wpctl` ("Volume: 0.45 [MUTED]" → 45 %, mudo); com `pactl`, `get-sink-volume` e `get-sink-mute` de `@DEFAULT_SINK@` (primeiro `NN%`; mudo = `yes`/`sim`). Acima de 100 % é limitado a 100.
- **Escrita**: `change_volume` soma o passo ao volume atual (`target_volume`, limitado a 0–100), define o volume absoluto e, **se aumentou e estava mudo, tira o mudo**. `toggle` alterna o mudo.
- **JSON da barra** (`format_json`): `{"v":VOL,"l":NIVEL,"m":MUDO}` com `l = min(v / 34, 2)` (qual dos 3 ícones usar). O `eww` consome via `deflisten vol … serp audio watch --json`.
- **`watch`**: imprime o estado inicial e depois reemite a cada mudança real, acordando com `pactl subscribe` (linhas com `sink` ou `server`); sem `pactl`, ou se ele terminar, consulta a cada 300 ms. Termina quando a saída é fechada.
- `panel` e `eq` são despachados antes de `detect`, então funcionam sem backend de volume.
- Testes: unitários (parsers, limites, formatos) e `tests/audio_cli.sh` (backends falsos: up/down/toggle/status/watch, limites, "subir tira o mudo", sem backend).

### 3.2 Equalizador (`eq.rs`)

**Estado** (`EqState`, serializado em `~/.local/state/bspwm-serp/eq.json`): `enabled`, `gains: [f32; 10]`, `preset` (`""` = personalizado), `prev_sink` (saída padrão de antes de ligar). `Default`: desligado, ganhos 0, preset `flat`.

**Configuração do PipeWire** (`gen_conf(target, gains)` → `generated/nori-eq.conf`, função pura e testada). Para cada banda gera:

```
{ type = builtin name = eq_band_N label = bq_peaking control = { Freq = F Q = 1.0 Gain = G } }
```

com `Q = 1.0` fixo, `G` limitado a ±`MAX_DB` (12) e links `eq_band_i:Out → eq_band_{i+1}:In` (9 links). O módulo `libpipewire-module-filter-chain` expõe:

- `capture.props = { node.name = "nori_eq_sink" media.class = Audio/Sink }` — a saída virtual (constante `SINK`);
- `playback.props = { node.name = "nori_eq_out" node.passive = true target.object = "<dispositivo>" }`;
- `audio.channels = 2`, `audio.position = [ FL FR ]`, `node.description = "Nori Equalizer"`;
- `context.properties = { log.level = 0 }` e `libpipewire-module-rt` com `nice.level = -11` (`ifexists nofail`).

**Ligar (`start`)**:

1. carrega o estado; `target = pactl get-default-sink`; se já for `nori_eq_sink` (reinício), usa `prev_sink`; se vazio, erro "não encontrei a saída de áudio padrão";
2. se já há `pipewire -c nori-eq.conf` (`chain_pid` varre `/proc` procurando `comm == pipewire` e `cmdline` com `nori-eq.conf`), faz `kill` e espera 300 ms;
3. grava `generated/nori-eq.conf` e sobe `setsid -f pipewire -c <conf>` (processo independente do serp);
4. espera até **5 s** (passo 150 ms) o nó `nori_eq_sink` aparecer em `pw-dump` (`parse_node_id`); senão erro "o sink do equalizador não apareceu (o módulo filter-chain está instalado?)";
5. `push_gains`; grava `prev_sink = target`, `enabled = true`;
6. `wpctl set-volume <id> 1.0` (o sink virtual entra em **100 %**; o volume do dispositivo real não muda);
7. `pactl set-default-sink nori_eq_sink`.

**Desligar (`stop`)**: `pactl set-default-sink <prev_sink>`, espera 250 ms, `kill` do processo do filter-chain, `enabled = false`.

**Ganhos ao vivo** (`set_gains` → `push_gains`): `pw-cli set-param <id> Props "{ params = [ "eq_band_1:Gain" 1.00 … ] }"`. Se o EQ não está rodando, só grava o estado (aplicado no próximo `on`). Os ganhos são sempre limitados a ±12 dB. **Os painéis só chamam `set_gains` no botão Aplicar**, numa thread: ele grava `eq.json`, procura o processo em `/proc`, roda `pw-dump` (o grafo inteiro do PipeWire) e `pw-cli`. Fazer isso a cada movimento do mouse, na thread da janela, era o que travava o arraste dos faders.

**Está ligado?** (`is_on`) = processo existe **e** a saída padrão é `nori_eq_sink`. Os painéis usam a mesma condição.

**Restauração no login:** `apply.rs` (função de aplicação) verifica `eq::load().enabled && eq::chain_pid().is_none()` e dispara `setsid -f serp audio eq restore` em segundo plano (a espera pelo PipeWire não trava o `apply`). `restore` chama `start()` se `enabled` e não há processo.

### 3.3 Espectro (`audiopanel.rs::spawn_spectrum`)

Usado pelos dois painéis (o de mídia chama `crate::audiopanel::spawn_spectrum`).

1. Captura: `pw-cat --record --raw --rate=48000 --channels=1 --format=s16 -P "{ stream.capture.sink=true }" -` (grava o *monitor* da saída padrão). **Somente se o `pw-cat` não puder ser executado**, tenta `parec --raw --rate=48000 --channels=1 --format=s16le --device=@DEFAULT_MONITOR@`. Se ambos falham, a thread termina e o painel mostra a "respiração" ociosa.
2. Janela deslizante: `N = 4096` amostras com `HOP = 1024` (≈21 ms a 48 kHz), janela de Hann.
3. **FFT radix-2 própria** (`fft`, in-place, `N` potência de 2, sem dependências).
4. **Bandas** (`band_bins`): limites no meio geométrico entre frequências centrais (`sqrt(f[i-1]·f[i])`); a 1ª começa em 22 Hz e a última vai até `min(rate/2, 20 kHz)`. Cada banda usa o **pico** da magnitude dos bins.
5. **Nível** (`level`): `amp = pico / (N/4)` (a janela de Hann reduz a amplitude de um seno a `N/4`); `((20·log10(amp + 1e-7) + 70) / 70)` limitado a 0–1, ou seja, escala de −70 dB a 0 dB.
6. Suavização: `g = g·0,4 + novo·0,6`; o painel anima ~30 quadros/s com `bars += (alvo − bars)·0,35`. Sem captura, as barras fazem uma oscilação suave (mostra que o painel está vivo).
7. Ao fechar, `stop` é sinalizado e o filho recebe `kill`.

> **Dedução do código (não medida):** com o EQ ligado a saída padrão é `nori_eq_sink`; o monitor dela traz o sinal que *entra* no filtro, isto é, antes da equalização. As barras de espectro tendem a refletir o som de origem, não o resultado dos faders.

### 3.4 Painel de mídia (`mediapanel.rs`)

**Layout dinâmico (`struct Lay`, `Lay::new(width, height)`).** Largura e altura vêm de `media.width` e `media.height` (limites `MIN_W = 420`, `MAX_W = 1000`, `MIN_H = 540`, `MAX_H = 900`, valores fora disso são corrigidos). Regra:

```
free     = h − 350                       (o que sobra depois das linhas fixas)
cover    = clamp(free × 0,44, 70, 230)   lado da capa (quadrada)
eq_box_h = max(free − cover, 110)        altura da caixa dos faders
prog_y   = 16 + cover + 104
ctrl_y   = prog_y + 42      vol_y = ctrl_y + 52
eq_head_y = vol_y + 30      eq_pre_y = eq_head_y + 28      eq_box_y = eq_pre_y + 34
fad_top  = eq_box_y + 18    fad_bot  = eq_box_y + eq_box_h − 34
chip_y   = eq_box_y + eq_box_h + 8
```

Com o padrão 540 × 612: `cover ≈ 115,3 px`. O `Lay` fica em um `OnceLock` global (`LAY`), gravado em `run()` (`LAY.set(Lay::new(...))`); `lay()` cai em 540 × 612 se nunca foi definido (testes).

**Leitura do player** (`read`): `playerctl -l` lista os players; sem escolha do usuário, usa o primeiro com `status == Playing` (consulta `-p P status`), senão o primeiro. Então um único `playerctl -p P metadata --format "…"` com campos separados por `\x1f` na ordem: `status, artist, title, album, mpris:artUrl, mpris:length, position, volume, loop, shuffle, playerName`. `parse_info` exige ≥ 11 campos e `Playing`/`Paused`; posição e duração chegam em microssegundos (÷ 1e6); `volume` é limitado a 0–1.

**Threads:** leitor a cada **900 ms** (respeita o player escolhido em `chosen: Arc<Mutex<Option<String>>>`); uma thread por ação `pc()` que roda `playerctl -p PLAYER …`, espera 180 ms e relê; thread de espectro; thread do EQ ao ligar/desligar (`Ev::Eq`). A barra de progresso **anda sozinha** entre as leituras (`cur_pos` soma o tempo decorrido desde `read_at` quando `Playing`), redesenhando a cada 250 ms.

**Seek:** durante o arraste, `seek_to` só atualiza o desenho; ao soltar, `playerctl position T` (segundos com 1 casa). Sem duração (`len ≤ 0`, transmissão ao vivo) o seek é ignorado e o texto mostra "ao vivo".

**Posição da janela:** `off = bar.width + bar.margin + 10`; com `bar.position` `left`/`right` abre ao lado da barra, centralizada no ponto do clique (eixo Y); com `top`/`bottom`, centralizada no X do clique, colada à barra; sempre limitada ao monitor sob o mouse.

**Capa:** `controlcenter::cover_path` (arquivo local ou download com `curl`), miniatura de 420 px via crate `image`, conversão por `clippick::bgra`.

**Estado do EQ no painel:** `eq_on` é calculado ao abrir (`chain_pid().is_some() && default_sink() == SINK`) e só muda pela resposta de `Ev::Eq`; não é relido periodicamente (o painel de áudio relê a cada 350 ms).

### 3.5 Painel de áudio (`audiopanel.rs`)

`W = 780`, `H = 468`. Estado do EQ: `gains`/`preset` (rascunho na tela) e `applied`/`applied_preset` (o que o PipeWire usa); `pending()` compara os dois. `apply_eq` dispara uma thread que chama `eq::set_gains` e responde `Ev::Applied`; `undo_eq` copia `applied` de volta. O volume vai por um trabalhador único (`vol_tx`) que descarta valores antigos da fila e aplica só o último. `present(y0, y1)` envia só as linhas pedidas: com só o espectro animando (`anim`), vai apenas o quadro do EQ; mudanças de interface (`dirty`) reenviam a janela inteira. Thread de leitura `read_audio` a cada 350 ms (`Ev::Audio { vol, muted, device, eq_on }`); a descrição do dispositivo vem de `pactl -f json list sinks` (campo `description` do sink cujo `name` é o dispositivo real: `prev_sink` se a saída padrão é o sink virtual). O anel converte o ângulo do mouse em % (`dial_to`, com "grude" nos extremos), o volume usa `audio::set_volume`. `hit`: anel entre `DIAL_R − 24` e `DIAL_R + 18` do centro. Instância única por `serp-audiopanel.pid`.

## 4. Arquivos, estado e cache

| Caminho | Quem | Conteúdo |
|---------|------|----------|
| `~/.local/state/bspwm-serp/eq.json` | `eq::save` | `enabled`, `gains`, `preset`, `prev_sink` |
| `~/.config/bspwm-serp/generated/nori-eq.conf` | `eq::start` | configuração do `filter-chain` (regenerada a cada `on`) |
| `$XDG_RUNTIME_DIR/serp-mediapanel.pid` | `mediapanel::run` | instância única |
| `$XDG_RUNTIME_DIR/serp-audiopanel.pid` | `audiopanel::run` | instância única |
| `~/.cache/bspwm-serp/cover-<hash>` | `cover_path` | capas HTTP |
| `settings.toml` → `[media]` | usuário/serp | `width`, `height` do painel de mídia |

## 5. Configuração e personalização

### 5.1 `settings.toml`

| Campo | Padrão | Faixa (`schema.rs`) | Efeito |
|-------|--------|---------------------|--------|
| `media.width` | 540 | 420–1000, passo 10 | largura do painel de mídia |
| `media.height` | 612 | 540–900, passo 10 | altura total; capa e faders crescem juntos |

(Padrões em `config.rs`, struct `MediaPanel`.) O equalizador e o módulo de áudio não têm campos em `settings.toml`: o estado do EQ vive em `eq.json`. Posição do painel depende de `bar.position` (padrão `left`), `bar.width` (44) e `bar.margin` (8).

### 5.2 Como modificar o equalizador

Edite `serp/src/eq.rs` e recompile (`cargo build --release` em `serp/`).

- **Mudar frequências/rótulos:** altere `FREQS` e `LABELS` (mesmo tamanho). `band_bins` e os painéis as usam automaticamente.
- **Mudar o Q:** em `gen_conf`, troque `Q = 1.0` (hoje igual para todas as bandas). Para Q por banda, crie uma constante `QS: [f32; 10]` e use `zip`. O `Q` só vale ao regenerar o arquivo: exige `eq off` / `eq on` (o `set-param` ao vivo só muda `Gain`).
- **Nova predefinição:** acrescente uma tupla `("id", "Nome", [f32; 10])` em `PRESETS`. Os dois painéis desenham os botões a partir dessa lista e o teste `predefinicoes` exige `|ganho| ≤ MAX_DB`. Com muitas predefinições, os botões ficam estreitos (largura = espaço / n).
- **Mudar o tipo de filtro:** troque `label = bq_peaking` em `gen_conf` (por exemplo `bq_lowshelf` na 1ª banda e `bq_highshelf` na última); o nome do parâmetro `Gain` continua o mesmo para os filtros biquad do PipeWire. Verifique com `pw-dump` os nomes de controle antes de assumir. O teste `configuracao_do_filter_chain` conta `bq_peaking` e precisa ser ajustado.
- **Mais ou menos bandas:** `10` está espalhado (`[f32; 10]`, `0..10`, `1..10` dos links, `EqState`, `band_bins`, painéis). Mudar exige alterar todos esses pontos e o formato de `eq.json`.
- **Limite de ganho:** `MAX_DB` (12); os faders dos painéis têm `−12/+12` fixos em `y_gain`/`gain_y` e nas linhas de referência.

### 5.3 Riscos e comportamentos a conhecer

- **O sink virtual entra em 100 %.** `start` faz `wpctl set-volume <id> 1.0` e define o sink virtual como padrão; como a barra e `serp audio up/down` agem na saída *padrão*, durante o EQ eles controlam o `nori_eq_sink`, e o volume do dispositivo real fica onde estava. Ao desligar, o volume exibido volta ao do dispositivo. Confirmado nesta máquina: com o EQ ligado, `serp audio status --json` mostra `"v":100`. Se o dispositivo estava com volume alto, o EQ não o reduz.
- **Trocar de dispositivo exige religar o EQ.** O alvo (`target.object`) é fixado no arquivo gerado. Se você mudar a saída padrão para outro dispositivo, `is_on` passa a dar falso (o processo existe, mas a padrão não é `nori_eq_sink`) e o EQ continua enviando o som ao dispositivo antigo. Use `serp audio eq on` de novo: `start` mata o processo, regenera a configuração com a nova saída e restabelece tudo.
- **Ganhos altos podem saturar.** Vários filtros em série com +12 dB somam; não há compensação de ganho (pré-amplificação) nem limitador no código.
- **O que acontece com streams já abertos** ao trocar a saída padrão depende do WirePlumber (move streams que seguem a padrão); não foi investigado.
- **Dispositivo removido** (fone desconectado) enquanto o EQ está ligado: comportamento não testado.

### Resultado de teste informado pelo autor

Tom de 220 Hz, nível medido:

| Situação | Nível |
|----------|-------|
| EQ plano (todos 0 dB) | −42,7 dBFS |
| +12 dB nas bandas 125 e 250 Hz | −26,5 dBFS (+16,2 dB) |
| −12 dB nas mesmas bandas | −58,8 dBFS (−16,1 dB) |

A variação é maior que ±12 dB porque 220 Hz fica entre as duas bandas (Q = 1) e os dois filtros em série se somam (interpretação, não medição separada). O método de medição não está registrado neste repositório.

## 6. Instalação e dependências

Componente do instalador: **`audio`** ("módulo de áudio, painel de mídia e equalizador de 10 bandas"). Comandos exigidos: `wpctl pactl pw-cli pw-dump pw-cat playerctl`.

```
./install.sh --components
./install.sh --component audio --deps
./install.sh --component audio --check
```

| Comando | Arch | Debian/Ubuntu | Fedora |
|---------|------|---------------|--------|
| `wpctl` | `wireplumber` | `wireplumber` | `wireplumber` |
| `pactl` | `libpulse` | `pulseaudio-utils` | `pulseaudio-utils` |
| `pw-cli`, `pw-dump`, `pw-cat` | `pipewire` | `pipewire-bin` | `pipewire-utils` |
| `playerctl` | `playerctl` | `playerctl` | `playerctl` |

Também necessários (fora da tabela): o próprio daemon/binário `pipewire` com o módulo `libpipewire-module-filter-chain` (`start` roda `pipewire -c`; **o binário `pipewire` não consta no `DEPS_TABLE`/componente `audio`** — inconsistência a observar), `pipewire-pulse` (para `pactl`/`pactl subscribe`), `setsid` e `kill` (util-linux/coreutils) e `curl` (capas). Em Debian/Fedora o pacote exato que traz o módulo `filter-chain` não foi conferido aqui.

## 7. Solução de problemas

| Sintoma | Causa | O que fazer |
|---------|-------|-------------|
| Ao ligar o EQ: "o sink do equalizador não apareceu…" | `pipewire -c` falhou (módulo ausente, config inválida) | rode `pipewire -c ~/.config/bspwm-serp/generated/nori-eq.conf` num terminal e leia o erro; confira `pw-dump \| grep nori_eq_sink` |
| EQ "ligado" no painel mas sem efeito audível | aplicativo preso ao dispositivo antigo, ou padrão trocada | `pactl get-default-sink`; `serp audio eq on` |
| `eq status` diz "desligado" mas o processo existe | saída padrão mudou | `serp audio eq on` (religa) ou `off` |
| Volume da barra em 100 % ao ligar o EQ | sink virtual entra em 100 % por projeto | ajuste a barra para o nível desejado (age no sink virtual) |
| Sem som ao desligar o EQ | `prev_sink` perdido/dispositivo mudou | `pactl set-default-sink <nome>` (veja `pactl list short sinks`) |
| Espectro parado ("respiração") | nenhum áudio, `pw-cat` ausente, ou captura falhou | instale `pipewire` (`pw-cat`) ou `parec`; toque algo |
| Ícone de volume da barra não atualiza | `serp audio watch --json` morreu | reinicie a barra (`serp apply` / reiniciar eww) |
| "nem wpctl nem pactl encontrados" | sem backend | instale `wireplumber` ou `libpulse` |
| Painel de mídia vazio ("Nada tocando") | nenhum player MPRIS com status Playing/Paused | `playerctl -l` e `playerctl status` |
| Seek não funciona | transmissão ao vivo (`len = 0`) ou player sem suporte a `position` | nada a fazer |
| Painel de mídia com tamanho errado | `media.width/height` fora da faixa | ajuste em Configurações (são limitados a 420–1000 × 540–900) |
| EQ não volta após o login | `apply` não rodou, ou PipeWire demorou | `serp audio eq restore` |

## 8. Testes e desenvolvimento

Testes unitários (`cargo test` em `serp/`):

- `audio.rs`: `wpctl_normal`, `wpctl_muted`, `pactl_volume_and_mute`, `status_e_json`, `passo_e_limites`.
- `eq.rs`: `configuracao_do_filter_chain` (10 `bq_peaking`, 9 links, corte em +12 dB, `target.object`), `payload_e_id_do_no` (`params_payload`, `parse_node_id`), `predefinicoes`.
- `audiopanel.rs`: `fft_acha_a_frequencia_de_um_seno`, `bandas_cobrem_o_espectro_sem_buracos_nem_inversao`, `nivel_em_db`, `geometria_dos_faders`.
- `mediapanel.rs`: `tempos` (`mmss`), `le_a_linha_do_playerctl` (`parse_info`), `layout_acompanha_largura_e_altura` (`Lay::new`: ordem vertical e limites), `controles_alinhados`.

Teste manual **sem alterar o sistema**: `serp audio status --json`, `serp audio eq status`, `playerctl -l`, `pw-dump | grep nori_eq_sink`. Para gerar a configuração sem subir o processo, use o teste `configuracao_do_filter_chain` como referência do formato. Ligar o EQ (`eq on`) muda a saída padrão e sobe um processo; faça-o conscientemente.

Armadilhas: `cargo test` não exercita `start`/`stop` (precisam de PipeWire real); o `Lay` de `mediapanel` é global (`OnceLock`), então só um tamanho vale por processo; `eq::set_gains` regrava `eq.json` e roda `pw-dump`/`pw-cli` a cada chamada, por isso só o botão Aplicar o chama (numa thread). Fechar o painel com alterações pendentes as descarta (o rascunho não é gravado).

## Veja também

- [08-central-de-controle.md](08-central-de-controle.md) — volume geral e por aplicativo; abre o painel de mídia
- [07-barra-eww.md](07-barra-eww.md) — ilha de mídia e ícone de volume
- [03-configuracao.md](03-configuracao.md) — `media.width` / `media.height`
- [05-instalacao.md](05-instalacao.md), [17-referencia-de-arquivos.md](17-referencia-de-arquivos.md), [18-solucao-de-problemas.md](18-solucao-de-problemas.md)
