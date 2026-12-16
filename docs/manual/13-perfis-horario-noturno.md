# Perfis de desempenho, tema por horário e modo noturno

Três recursos do Nori mudam a aparência e o consumo do sistema **sem tocar no `settings.toml`**: os **perfis de desempenho** (`serp mode`, `perf.rs`), o **tema por horário** (`serp schedule`, `schedule.rs`) e o **modo noturno** com filtro de luz azul (`serp night`, `night.rs`). Os dois primeiros são *camadas* aplicadas por cima das configurações no momento de gerar os arquivos; o terceiro usa o `redshift` como motor e se integra à agenda do tema por horário.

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

---

## 1. Visão geral

| Recurso | Comando | Atalho (`keybinds.rs`) | Arquivo | Motor |
|---|---|---|---|---|
| Perfis | `serp mode [auto\|estiloso\|rapido\|bateria\|apresentacao\|menu\|cycle\|status\|sync]` | `Super+Ctrl+P` (menu rofi) | `serp/src/perf.rs` | overlay + efeitos colaterais |
| Tema por horário | `serp schedule [watch\|now\|status]` | `Super+Ctrl+T` alterna claro/escuro (`serp theme mode toggle`) | `serp/src/schedule.rs` | overlay + vigia |
| Modo noturno | `serp night [status\|toggle\|auto\|start\|stop\|preview]` | `Super+N` (`serp night toggle`) | `serp/src/night.rs` | `redshift` |
| Vigia de bateria | `serp battery watch` | — | `serp/src/battery.rs` | lê `/sys/class/power_supply` |

### O ponto de integração comum: `apply.rs::run_with`

Tudo converge em um único ponto, no início de `run_with` em `serp/src/apply.rs`:

```rust
let mut eff = crate::perf::effective_settings(s);   // camada 2: perfil
crate::schedule::overlay(&mut eff);                 // camada 3: período do dia
let s = &eff;                                       // daqui em diante só se usa `eff`
```

Ordem das camadas (de baixo para cima; a de cima vence):

```
┌──────────────────────────────────────────────┐
│ 3. schedule::overlay   tema claro/escuro,    │  ← vence em theme.mode / theme.static_theme
│                        night.* (luz noturna) │
├──────────────────────────────────────────────┤
│ 2. perf::effective_settings (overlay do perfil) │  ← blur, sombras, animações, durações
├──────────────────────────────────────────────┤
│ 1. settings.toml (Settings::load)            │  ← a sua configuração; NUNCA é alterada pelas camadas
└──────────────────────────────────────────────┘
          │
          ▼  render::render_all(&eff, &paleta)  →  arquivos gerados
```

**O `settings.toml` nunca é modificado pelas camadas.** `overlay` trabalha numa **cópia** (`s.clone()` em `effective_settings`) e é uma função pura sobre essa cópia; a cópia só existe durante o `run_with`. Voltar ao perfil "Estiloso" ou desligar o tema por horário devolve tudo exatamente ao que está no arquivo. O que *é* gravado em `settings.toml` é apenas a **escolha** do usuário: `serp mode X` grava `perf.mode` (`set_mode` → `s.save()`), exatamente como a TUI faria.

As duas camadas mexem em campos praticamente disjuntos (perfil: `appearance.*`, `motion.*`, `bar.ws_anim_ms`, `lock.fade*`; horário: `theme.*`, `night.*`), então a ordem só importa de fato para o que ambas leem. O modo noturno consulta a agenda: `night::scheduled_night` aplica `schedule::overlay` sobre uma cópia para saber se "é noite agora".

## 2. Como usar

### 2.1 Perfis de desempenho

```bash
serp mode menu         # menu rofi (Super+Ctrl+P)
serp mode cycle        # próximo da lista: auto → estiloso → rapido → bateria → apresentacao → auto
serp mode bateria      # escolhe direto
serp mode status       # "perfil: auto · efetivo: estiloso · na tomada"
serp mode sync         # ressincroniza efeitos (usado pelo vigia de bateria)
```

| Perfil | O que faz (`perf::describe` e `overlay`) |
|---|---|
| `estiloso` | tudo como configurado; `overlay` não muda nada |
| `rapido` | desliga o blur e **limita** (nunca aumenta) as durações: `open` 160, `close` 120, `geometry` 140, `focus` 100, `workspace` 160, `popup` 120, `fullscreen` 300, `bar.ws_anim_ms` 80, `lock.fade_ms` 300 (valores em ms) |
| `bateria` | sem blur, sem sombras, sem animações (`appearance.animations = false`), `bar.ws_anim_ms = 0`, `lock.fade = false`; mais efeitos colaterais (abaixo) |
| `apresentacao` | sem animações, `bar.ws_anim_ms = 0`, `lock.fade = false`; mais efeitos colaterais |
| `auto` | não é um perfil real: vira `perf.on_battery` (padrão `bateria`) quando o carregador está desconectado, senão `estiloso` |

**Efeitos colaterais** (função `side_effects`, só executada na *transição* entre perfis efetivos):

| Perfil | Efeito | Reversão |
|---|---|---|
| `bateria` | taxa de atualização do painel interno para `perf.battery_hz` via `xrandr --output SAÍDA --rate HZ` (se `> 0`); marca `perf-hz` | ao sair, volta à **maior** taxa que o painel oferece |
| `bateria` | `powerprofilesctl set power-saver` (se `perf.power_profile`); guarda o perfil anterior em `perf-prof` | ao sair, restaura o guardado |
| `apresentacao` | `dunstctl set-paused true` (não perturbe) e `caffeine` ligado; guarda se já estavam ligados em `perf-pres` | ao sair, desfaz **somente o que ela mesma ligou** |
| `bateria` e `apresentacao` | wallpaper em vídeo fica parado: `apply::restore_wallpaper` reaplica só o quadro estático (`vidwall::stop`) | ao sair, volta o vídeo |

Só o **painel interno** (saída que começa com `eDP` ou `LVDS`) tem a taxa alterada; monitores externos não são tocados.

**Vigia de bateria.** `serp battery watch` (`battery.rs`) é um processo em segundo plano, iniciado por `apply::run_with` quando `battery.warn` está ligado e há uma bateria (`BAT*`). A cada 5 s verifica se o carregador foi conectado/desconectado; se mudou, roda `serp mode sync`, e assim o perfil `auto` alterna sozinho entre `bateria` e `estiloso`. A cada 30 s (um tick em cada seis) relê as configurações e emite os avisos de bateria baixa por nível (20 %, 10 %, 5 % por padrão).

> Limitação: o vigia de bateria só é iniciado se `battery.warn = true`. Com o aviso desligado, o perfil `auto` **não** reage à troca de fonte de energia até o próximo `serp mode sync`/`apply`.

### 2.2 Tema por horário

```bash
serp schedule status   # "tema por horário: ligado · agora: dia (automático) · dia 07:00 · noite 19:00"
serp schedule now      # força a reavaliação (troca wallpaper do período, reaplica, notifica)
serp schedule watch    # o vigia (normalmente iniciado pelo apply)
```

Ative em `[schedule]` (TUI ou `settings.toml`). O período **dia** vai de `day_start` até `night_start`; o resto é **noite**. No dia o tema é claro (`theme.mode = "light"`), à noite escuro. Com `Super+Ctrl+T` você alterna à mão: vale **até a próxima virada** de período.

### 2.3 Modo noturno

```bash
serp night toggle      # liga/desliga agora, MESMO contra a agenda (Super+N)
serp night auto        # volta a seguir a agenda das configurações
serp night start|stop  # inicia/para o redshift agendado
serp night preview 6 --temp 3000 --brightness 80   # mostra 6 s e volta
serp night status      # período/temperatura/brilho segundo o redshift
```

## 3. Como funciona por dentro

### 3.1 Perfis (`perf.rs`)

- **Constantes:** `MODES = ["auto","estiloso","rapido","bateria","apresentacao"]` e `REAL` (sem `auto`).
- **`effective_name(s, on_battery)`:** se `perf.mode` é `auto` **ou desconhecido**, devolve `perf.on_battery` quando na bateria e válido, senão `estiloso`; caso contrário devolve o modo manual. Um perfil manual **ignora** a bateria.
- **`on_battery()`:** `battery::read()` → segunda posição (`Discharging`). Sem bateria (desktop), é `false`.
- **`overlay(&mut Settings, mode)`:** função pura, testada. Usa `cap` para só **reduzir** valores.
- **`effective_settings(s)`:** clona, calcula o modo efetivo e aplica `overlay`; é o que `apply.rs` chama.
- **`sync(s, reload)`:** calcula o modo efetivo, lê `perf-last` (o anterior; vazio = `estiloso`), grava `perf-last`, chama `side_effects(before, now)` e roda `apply::run(s, reload)`.
- **`set_mode(mode)`:** valida contra `MODES`, grava `perf.mode` no `settings.toml`, `sync`, e notifica (`notify-send -a Nori`).
- **`menu()`:** rofi com `rofi/launcher.rasi`, 5 linhas; marca o atual com `●`.

```
serp mode bateria
   │ Settings::load → perf.mode = "bateria" → save()      (única escrita no settings.toml)
   ▼
perf::sync ─► side_effects(estiloso → bateria): xrandr, powerprofilesctl, ... , restore_wallpaper
          └─► apply::run → run_with → effective_settings(overlay "bateria") → arquivos gerados
```

### 3.2 Tema por horário (`schedule.rs`)

- **`parse_hm("07:30")`** → minutos desde 00:00; `None` se inválido (`h < 24`, `m < 60`).
- **`period_at(day_start, night_start, now)`:** `day` se `d <= n` e `now ∈ [d, n)`; se `d > n` (turno que cruza a meia-noite), `day` se `now >= d || now < n`. Horários inválidos caem em **07:00 / 19:00**.
- **`now_minutes()`:** `libc::localtime_r` (fuso local).
- **`overlay(&mut Settings)`**, só se `schedule.enabled`:
  1. calcula o período e `light = manual_for(período).unwrap_or(período == "day")`;
  2. `theme.mode = "light" | "dark"`;
  3. se **não** usa matugen (`!theme.matugen`), troca `theme.static_theme` pelo par claro/escuro (`palette::pair`);
  4. se `schedule.night_light`: `night.enabled = true`, `night.start = schedule.night_start`, `night.end = schedule.day_start`. A luz noturna passa a seguir **o mesmo relógio**.
- **`wallpaper_for(s, período)`:** arquivo ou, se for pasta, uma imagem sorteada (`list_images`, índice pelos nanossegundos do relógio). Vazio ou inexistente → `None` (não troca).
- **`tick(force)`:** relê `settings.toml`; se desligado, sai. Compara o período com `schedule-last`; se igual (e sem `force`) nada faz. Se mudou: grava `schedule-last`, **apaga `schedule-manual`** (a troca manual perde o efeito), troca o wallpaper (com a camada efetiva perf+horário, via `change_wallpaper`) e reaplica `apply::run`, e notifica "Bom dia — tema claro" / "Boa noite — tema escuro".
- **Troca manual** (`set_manual(period, light)`): grava `"<período> <light|dark>"` em `schedule-manual`. `manual_for` só vale se o período gravado é o atual, então a virada o invalida mesmo sem apagar o arquivo.
- **Vigia (`watch`):** laço infinito com `tick(false)` a cada **20 s**, relendo as configurações a cada volta (ligar/desligar ou mudar horários vale sem reiniciar). `start()` lança `setsid -f serp schedule watch`; `stop()` envia `kill`; `running()` confere `/proc/PID/cmdline`. O `apply::run_with` inicia o vigia se `schedule.enabled` e o para se desligado.

### 3.3 Modo noturno (`night.rs`)

**Configuração do redshift** (`render_conf`): o arquivo `generated/redshift.conf` é gerado por `render::render_all` (`render.rs`) a partir das configurações **efetivas** (com a camada do horário, por isso `night_light` funciona), e começa com `; GERADO pelo serp - nao edite`.

```ini
[redshift]
temp-day=<day_temperature, ≥ temp-night, ≤ 6500>
temp-night=<temperature, 1000–6500>
brightness-day=1.0
brightness-night=<brightness/100, com brightness limitado a 10–100>
transition=1
fade=1
adjustment-method=randr
dawn-time=<end>-<end + transition>
dusk-time=<start>-<start + transition>
```

Regras de robustez:

- Só comentários com `;` (o parser do redshift rejeita `#`) e somente ASCII; ambos testados.
- Transição de **no mínimo 1 min** (`transition_min.max(1)`).
- **Horários que cruzam a meia-noite.** O redshift exige amanhecer < anoitecer *no mesmo dia*. Se `start <= end` (a noite começa depois da meia-noite, ex.: `00:00`–`06:30`), o anoitecer é forçado para `23:57-23:58` (`start = 23*60+57`, transição de 1 min), o mais perto da meia-noite que o redshift permite. Se `start > end` (ex.: `20:00`–`06:30`), usa os valores como estão.

**Troca manual contra a agenda.** O arquivo `night-manual` contém `on` ou `off` (`manual() → Option<bool>`):

| Função | Comportamento |
|---|---|
| `toggle(s)` | se `is_on` → `stop()` (mata o redshift, `redshift -x` devolve a cor) e grava `off`; senão grava o `.conf`, `force_on` (`redshift -P -O TEMP -b BRILHO -m randr`, filtro fixo) e grava `on` |
| `is_on(s)` | com troca manual, vale ela; sem, `night.enabled && redshift rodando && scheduled_night(s)` |
| `auto(s)` | apaga `night-manual`, `redshift -x`, regrava o `.conf` e inicia (ou para, se `night.enabled = false`) |
| `restart(s)` | chamado por `apply.rs` **somente quando `generated/redshift.conf` mudou**; ignora se não há sessão bspwm ou se há troca manual; inicia/para conforme `night.enabled` |
| `start()` / `stop()` | ambos **limpam** `night-manual` e (re)iniciam/param o redshift via `setsid -f redshift -c CONF -m randr` |
| `preview(s, secs)` | para o redshift, aplica o filtro fixo por `secs` s, restaura (`redshift -x`) e reinicia se estava ligado ou `night.enabled` |

Portanto: "ligado de dia fica ligado, desligado à noite fica desligado" até você rodar `serp night auto` (botão direito no cartão da central de controle) ou usar `serp night start`/`stop` (que apagam `night-manual`). Atenção: mudar as configurações do modo noturno **não** cancela uma troca manual, porque `restart` retorna cedo enquanto `night-manual` existe.

`scheduled_night(s)` calcula `period_at(night.end, night.start, agora) == "night"` depois de aplicar `schedule::overlay` numa cópia, ou seja, respeita o horário do tema quando `schedule.night_light` está ligado.

### 3.4 Quem chama quem

```
settings.toml ──► apply::run_with ──► perf::effective_settings ──► schedule::overlay ──► render_all
                      │                                                                     │
                      │                                                    generated/redshift.conf (render_conf)
                      │                                                                     │ mudou?
                      │                                                          night::restart (se sem troca manual)
                      ├── schedule::start/stop (vigia 20 s) ──► tick ──► change_wallpaper + apply::run
                      └── battery::start/stop  (vigia 5 s)  ──► serp mode sync ──► perf::sync ──► side_effects + apply::run
```

## 4. Arquivos, estado e cache

Todos em `~/.local/state/bspwm-serp/` (`paths::state_dir`), exceto o `.conf`:

| Arquivo | Escrito por | Conteúdo / uso |
|---|---|---|
| `perf-last` | `perf::sync` | último perfil efetivo (para saber de onde se transiciona) |
| `perf-hz` | `perf::side_effects` | `1` enquanto a taxa foi reduzida por este módulo |
| `perf-prof` | idem | perfil de energia do sistema anterior (`powerprofilesctl get`) |
| `perf-pres` | idem | `"<dnd_já_ligado> <caffeine_já_ligado>"` (`0`/`1`) |
| `schedule-last` | `schedule::tick` | último período tratado (`day`/`night`) |
| `schedule-manual` | `schedule::set_manual` | `"day light"`, `"night dark"` etc.; apagado a cada virada |
| `schedule.pid` | `schedule::watch` | PID do vigia |
| `night-manual` | `night::set_manual` | `on` ou `off`; ausente = segue a agenda |
| `caffeine` | `notif::caffeine_set` | PID do `systemd-inhibit` e timeouts originais do `xset` |
| `~/.config/bspwm-serp/generated/redshift.conf` | `render::render_all` / `night` | configuração do redshift |
| `$XDG_RUNTIME_DIR/serp-batteryDISPLAY.pid` | `battery::watch` | PID do vigia de bateria |

## 5. Configuração e personalização

### 5.1 `[perf]` (`struct Perf`)

| Campo | Padrão | Faixa/valores | Descrição |
|---|---|---|---|
| `perf.mode` | `auto` | `auto`, `estiloso`, `rapido`, `bateria`, `apresentacao` | perfil escolhido |
| `perf.on_battery` | `bateria` | `bateria`, `rapido`, `estiloso` | o que o `auto` usa desconectado |
| `perf.battery_hz` | `48` | 0–144 (passo 6 na TUI) | taxa no perfil bateria; `0` = não mexe |
| `perf.power_profile` | `true` | bool | troca para `power-saver` no perfil bateria |

### 5.2 `[schedule]` (`struct Schedule`)

| Campo | Padrão | Descrição |
|---|---|---|
| `schedule.enabled` | `false` | liga o tema por horário |
| `schedule.day_start` | `"07:00"` | início do dia (`HH:MM`) |
| `schedule.night_start` | `"19:00"` | início da noite (`HH:MM`) |
| `schedule.day_wallpaper` | `""` | arquivo ou pasta (sorteia); vazio = não troca |
| `schedule.night_wallpaper` | `""` | idem |
| `schedule.night_light` | `true` | a luz noturna acompanha o relógio (sobrescreve `night.enabled/start/end`) |

### 5.3 `[night]` (`struct Night`)

| Campo | Padrão | Faixa na TUI (`schema.rs`) | Faixa efetiva em `render_conf` |
|---|---|---|---|
| `night.enabled` | `false` | bool | — |
| `night.start` | `"20:00"` | `HH:MM` | inválido → 20:00 |
| `night.end` | `"06:30"` | `HH:MM` | inválido → 06:30 |
| `night.temperature` | `3500` K | 1500–6500, passo 100 | limitado a 1000–6500 |
| `night.day_temperature` | `6500` K | 4000–6500, passo 100 | limitado a `[temperature, 6500]` |
| `night.brightness` | `90` % | 40–100, passo 5 | limitado a 10–100 |
| `night.transition_min` | `30` min | 0–180, passo 5 | mínimo 1 |

### 5.4 Como modificar o código

**Novo perfil** (ex.: `silencioso`):

1. `perf.rs`: adicione o nome em `MODES` e `REAL`; complete `label` e `describe`.
2. Adicione um braço em `overlay` com os campos de `Settings` que ele altera (use `cap` para só reduzir).
3. Se tiver efeitos fora dos arquivos, trate-os em `side_effects` (guarde o estado anterior em `state_dir` e restaure ao sair, como `perf-prof`).
4. Atualize a lista `Choice(&[...])` de `perf.mode` em `schema.rs` e, se aplicável, a de `perf.on_battery`.
5. Acrescente o caso nos testes `camadas_dos_perfis` e `auto_vira_bateria_so_desconectado`.

**Novo campo afetado por uma camada:** altere o `overlay` correspondente; como `apply.rs` já usa a cópia efetiva, os geradores (`render.rs`) enxergam o valor sem outras mudanças. Não grave nada em `settings.toml` dentro de `overlay`.

**Mudar o intervalo dos vigias:** `Duration::from_secs(20)` em `schedule::watch`; `5 s`/ciclo de 6 ticks em `battery::watch`.

Depois: `cd serp && cargo build --release && cargo test`.

## 6. Instalação e dependências

| Componente do instalador | Dependência | Usada por |
|---|---|---|
| `energia` | `powerprofilesctl` (pacote `power-profiles-daemon`) | perfil Bateria (opcional, controlado por `perf.power_profile`) |
| `noturno` | `redshift` | `night.rs` |
| `nucleo` | `xrandr`, `notify-send`, `rofi`, `dunst` | taxa de atualização, avisos, menu de perfis |
| `notificacoes` | `dunstctl`, `notify-send` | não perturbe do perfil Apresentação |
| `wallpaper` | `feh`, `mpv`, `xwinwrap`, `ffmpeg` | wallpaper por período e vídeo parado |

```bash
./install.sh --components
./install.sh --component energia --deps
./install.sh --component noturno --deps
```

Nomes dos pacotes por distribuição: [05-instalacao.md](05-instalacao.md). Observação: `systemd-inhibit` (do systemd) é necessário ao `caffeine`.

## 7. Solução de problemas

| Sintoma | Causa provável | O que fazer |
|---|---|---|
| Troquei de perfil e o `settings.toml` mudou | só `perf.mode` muda (é a sua escolha), nunca os valores de blur/animação | comportamento esperado |
| Em "bateria" o blur voltou ao desligar o perfil | é o esperado: as camadas não alteram o arquivo | — |
| Taxa de atualização não muda | sem painel `eDP*`/`LVDS*`; ou o painel não oferece a taxa pedida | confira `xrandr`; ajuste `perf.battery_hz` para uma taxa existente |
| Perfil `auto` não troca ao tirar o carregador | vigia de bateria parado (`battery.warn = false` ou sem `BAT*`) | ligue `battery.warn`; rode `serp mode sync` |
| Perfil de energia não volta | `perf-prof` ausente (já era `power-saver` ao entrar) | `powerprofilesctl set balanced` |
| Notificações continuam pausadas depois de Apresentação | já estavam pausadas antes (a reversão respeita o estado anterior) | `dunstctl set-paused false` |
| Tema não muda na hora marcada | vigia parado; ou hora com formato inválido (cai em 07:00/19:00) | `serp schedule status`; `serp schedule now` |
| `Super+Ctrl+T` voltou sozinho | a virada do período apaga a troca manual | comportamento projetado |
| Wallpaper do período não troca | caminho vazio, inexistente ou pasta sem imagens | confira `schedule.day_wallpaper`/`night_wallpaper` |
| `night toggle` não obedece a agenda | troca manual vigente (`night-manual`) | `serp night auto` |
| Redshift: "Malformed assignment" | `.conf` editado à mão com `#` | não edite o arquivo; rode `serp apply` |
| Filtro não acende à meia-noite | horário `00:00`–`06:30`: o anoitecer vira 23:57 | esperado (limitação do redshift) |
| `redshift` recusa ("há um servidor X? o driver suporta gama?") | driver sem suporte a gama RandR | teste `redshift -P -O 4000` no terminal |

## 8. Testes e desenvolvimento

```bash
cd serp && cargo test perf schedule night battery
```

| Módulo | Testes |
|---|---|
| `perf.rs` | `auto_vira_bateria_so_desconectado`, `camadas_dos_perfis` (estiloso = identidade, rápido nunca aumenta tempos), `taxas_do_painel_interno` (`parse_panel_rates`) |
| `schedule.rs` | `horas_validas_e_invalidas`, `periodo_dia_e_noite_inclusive_atravessando_a_meia_noite`, `camada_desligada_nao_muda_nada`, `camada_ligada_escolhe_o_modo_e_sincroniza_a_luz_noturna` |
| `night.rs` | `noite_depois_da_meia_noite_gera_horarios_validos`, `horarios`, `conf_com_transicao_e_virada_de_dia`, `conf_so_usa_comentarios_com_ponto_e_virgula`, `transicao_zero_vira_um_minuto` |
| `battery.rs` | `niveis_ordenados_e_sem_repeticao`, `avisa_uma_vez_por_nivel_e_so_descarregando`, `pulou_niveis_...`, `carregar_zera_...`, `urgencia_cresce_com_o_nivel` |

**Teste manual sem efeitos** (use `SERP_NO_RELOAD=1` para gerar arquivos sem recarregar nada):

```bash
SERP_NO_RELOAD=1 serp mode rapido ; serp mode status
grep -n "blur" ~/.config/bspwm-serp/generated/*.conf | head   # a camada vale nos arquivos gerados
grep -n "perf" ~/.config/bspwm-serp/settings.toml            # só perf.mode mudou
serp schedule status
serp night status
```

**Armadilhas**

- O teste `camada_ligada_...` em `schedule.rs` apaga `schedule-manual` do estado **real** do usuário (`paths::state_dir()`). Rodar `cargo test` na sua máquina pode, portanto, cancelar uma troca manual em vigor.
- `schedule::tick` chama `apply::run(&s, ...)` com as configurações **brutas**; as camadas são reaplicadas dentro de `run_with`. Não passe configurações já "efetivas" a `apply::run`, ou as camadas seriam aplicadas duas vezes (inofensivo para o `overlay` atual, mas frágil).
- `night::start` (comando `serp night start`) grava o `.conf` a partir das configurações brutas (`render_conf(&s)` em `main.rs`), sem a camada do horário; o `apply` regrava com a camada. Na prática, prefira `serp apply`/`serp night auto`.
- A taxa de atualização só é restaurada se `perf-hz` existir; se esse arquivo for apagado enquanto a taxa estiver reduzida, a restauração não ocorre.

### Inconsistências encontradas

- **`night.temperature`:** o schema da TUI limita 1500–6500 K, mas `render_conf` aceita 1000–6500 (`clamp(1000, 6500)`). Valores entre 1000 e 1499 só são possíveis editando o arquivo à mão.
- **`night.brightness`:** TUI 40–100 %, `render_conf` 10–100 %.
- **`night.transition_min`:** TUI permite `0`, mas o código eleva para 1 min.
- **Vigia de bateria x perfil `auto`:** o perfil `auto` depende de `battery watch`, que só é iniciado com `battery.warn = true`.

## Veja também

- [Menu de energia](11-menu-de-energia.md)
- [Visão geral, Alt+Tab e troca de workspace](12-visao-geral-e-alt-tab.md) (pausa do vídeo e duração do deslize)
- [Notificações e launcher](15-notificacoes-e-launcher.md) (não perturbe e caffeine)
- [Wallpaper, clipboard, capturas e fetch](16-wallpaper-clipboard-capturas-fetch.md)
- [Configuração (settings.toml)](03-configuracao.md)
- [Arquitetura](01-arquitetura.md)
- [Solução de problemas](18-solucao-de-problemas.md)
