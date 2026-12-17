# 01 — Arquitetura do Nori

O **Nori** (antes "bspwm-serp") é um *rice* de bspwm acompanhado de um configurador/CLI em Rust, o `serp` (alias `nori`). O princípio central: **o `serp` é dono de todas as configurações** (`settings.toml`) e **gera** todos os arquivos que os outros programas leem (picom, dunst, rofi, eww, sxhkd, redshift, cores de terminais etc.). Este documento descreve o mapa do repositório, o fluxo de geração/recarga, os processos em segundo plano, o padrão comum dos painéis gráficos e o ciclo de vida de uma sessão.

**Índice**

1. [Visão geral e objetivos](#1-visão-geral-e-objetivos)
2. [Mapa do repositório](#2-mapa-do-repositório)
3. [Fluxo central: settings.toml → arquivos → recarga](#3-fluxo-central)
4. [Processos em segundo plano](#4-processos-em-segundo-plano)
5. [Painéis gráficos em Rust (padrão comum)](#5-painéis-gráficos-em-rust)
6. [Variáveis de ambiente](#6-variáveis-de-ambiente)
7. [Ciclo de vida da sessão (bspwmrc)](#7-ciclo-de-vida-da-sessão)
8. [Estado, cache e arquivos gerados](#8-estado-cache-e-arquivos-gerados)
9. [Como modificar a arquitetura](#9-como-modificar)
10. [Limitações e inconsistências conhecidas](#10-limitações-e-inconsistências)
11. [Testes e desenvolvimento](#11-testes-e-desenvolvimento)

---

## 1. Visão geral e objetivos

- **Uma única fonte da verdade.** Tudo vive em `settings.toml` (raiz do repositório, ignorado pelo git). Os arquivos de picom, dunst, rofi, eww, sxhkd etc. são **saída**, recriados a cada `serp apply`; editá-los à mão não persiste.
- **Falha segura.** `serp safe-boot` (`serp/src/doctor.rs::safe_boot`) restaura o último backup válido se o `settings.toml` estiver quebrado; sem o binário, o `bspwmrc` chama `bspwm/fallback.sh`; sem `sxhkdrc` gerado, usa `bspwm/fallback-sxhkdrc`.
- **Sem mexer em processos fora do bspwm.** `apply::run_with` só recarrega serviços se `pgrep -x bspwm` achar uma sessão (função `running`).
- **Painéis próprios em vez de rofi** onde a experiência importa (central, mídia, Wi-Fi/BT, energia, visão geral, Alt+Tab, wallpapers, clipboard, bloqueio); o rofi continua no launcher e em alguns menus (`rofi/*.rasi` gerados).
- **Um binário só.** O `serp` (crate em `serp/`, `Cargo.toml`: x11rb, cairo-rs, pango/pangocairo, xkbcommon, clap, ratatui, serde/toml, ureq, image, dirs, libc) concentra CLI, TUI, geração, daemons e painéis. Os daemons são o próprio binário relançado com um subcomando (`setsid -f serp <cmd>`).

## 2. Mapa do repositório

Raiz: `~/.config/bspwm-serp` (sobrescrevível por `SERP_DIR`, ver `serp/src/paths.rs::root`).

```
bspwm-serp/
├── settings.toml            # configuração do usuário (git-ignorado)
├── settings.example.toml    # exemplo versionado
├── install.sh               # instalador por componentes (DEPS_TABLE / COMPONENTS)
├── README.md
├── bin/serp                 # binário compilado (git-ignorado)
├── bspwm/
│   ├── bspwmrc              # script de início da sessão
│   ├── fallback.sh          # modo mínimo (serp ausente)
│   └── fallback-sxhkdrc     # atalhos mínimos
├── scripts/                 # scripts shell chamados por atalhos/sessão
├── eww/
│   ├── eww.scss             # estilo estático da barra (importa vars.scss)
│   ├── eww.yuck             # GERADO
│   ├── vars.scss            # GERADO
│   └── scripts/             # listeners/polls da barra
├── presets/                 # presets de visual do usuário (*.toml)
├── fonts/                   # fontes extras (opcional)
├── serp/                    # código-fonte Rust
│   ├── Cargo.toml / Cargo.lock
│   ├── data/emoji.tsv       # dados do modo emoji do launcher
│   ├── templates/           # modelos *.tpl embutidos no binário (include_str!)
│   │   └── presets/         # presets embutidos
│   └── src/                 # módulos (tabela abaixo)
├── generated/               # saída do apply (git-ignorado)
├── picom/ dunst/ rofi/ sxhkd/   # saída do apply (arquivos gerados)
├── backups/                 # backups do settings.toml (git-ignorado)
├── hooks/                   # ganchos do usuário (git-ignorado)
└── docs/                    # manuais e capturas
```

### 2.1 Scripts (`scripts/` e `eww/scripts/`)

| Arquivo | Papel |
|---|---|
| `scripts/bar.sh` | (Re)inicia o daemon do eww e abre `topbar`/`canvas` conforme `bar.enabled`, `canvas.enabled`, `bar.monitor`, `canvas.monitor`. |
| `scripts/launcher.sh` | Abre o rofi com `rofi/launcher.rasi`. |
| `scripts/lock.sh` | Chama `serp lock`; chamado por `xss-lock` e pelo atalho de bloqueio. |
| `scripts/power.sh` | Chama `serp power`; reserva em rofi. |
| `scripts/wallpaper.sh` | Seletor antigo em rofi (miniaturas em `~/.cache/bspwm-serp/thumbs`). |
| `scripts/shot.sh`, `scripts/shot_overlay.py` | Capturas, gravação, overlay de seleção. |
| `scripts/dropdown.sh`, `scripts/settings-term.sh`, `scripts/toggle.sh` | Terminal dropdown, terminal da TUI, alternadores. |
| `eww/scripts/workspaces.sh`, `focus.sh`, `media.sh`, `stats.sh`, `sys.sh`, `ws-scroll.sh` | Fontes de dados da barra (ver [07-barra-eww.md](07-barra-eww.md)). |

### 2.2 Módulos do `serp` (`serp/src/`)

| Módulo | Responsabilidade |
|---|---|
| `main.rs` | CLI (clap): enum `Cmd` e despacho; carrega `Settings` (modo "tolerante" para `safe-boot`, `doctor`, `export`, `import`, `backup`, `menu-tag`, `calc`). |
| `config.rs` | Structs `Settings` e padrões; `load`/`save`/`get`/`set`. |
| `schema.rs` | Rótulos, tipos e limites de cada campo (usado pela TUI e por `set`). |
| `paths.rs` | `root`, `settings_file`, `state_dir`, `cache_dir`, `wallpaper_state`, `expand`, `magick`. |
| `render.rs` | `vars` (mapa de variáveis), `outputs` (saída ↔ template), `render_all`, `write_all`. |
| `palette.rs` | Resolve a paleta (tema embutido ou matugen, com cache). |
| `apply.rs` | `run`/`run_with`: gera e recarrega; troca de wallpaper com dissolução; slideshow. |
| `themes.rs` | Instala temas em nvim, VS Code, Qt (qt5ct/qt6ct), GTK (gsettings). |
| `keybinds.rs` | Tabela `BINDS` e `render_sxhkdrc`. |
| `lists.rs`, `motion.rs`, `picomx.rs`, `icons.rs`, `icon_catalog.rs`, `fonts.rs` | Regras de apps, animações do picom, detecção do picom, ícones, fontes. |
| `perf.rs`, `schedule.rs`, `night.rs`, `weather.rs`, `devtools.rs` | Perfis, tema por horário, modo noturno, clima, ferramentas dev. |
| `clip.rs`, `clippick.rs` | Daemon e painel do clipboard. |
| `audio.rs`, `eq.rs`, `audiopanel.rs`, `mediapanel.rs` | Volume, equalizador, painel de mídia. |
| `netpick.rs`, `controlcenter.rs`, `powerpanel.rs`, `overview.rs`, `switcher.rs`, `picker.rs` | Painéis gráficos. |
| `lock.rs`, `lockui/` (`mod.rs`, `pam.rs`, `mascot.rs`) | Tela de bloqueio, PAM, mascote Nori. |
| `display.rs`, `ws.rs`, `barfs.rs`, `menutag.rs`, `battery.rs`, `notif.rs`, `launch.rs`, `calc.rs` | Monitores, workspaces, barra×tela cheia, menus de contexto, bateria, DND/caffeine, launcher, calculadora. |
| `vidwall.rs`, `wallfx.rs`, `fetch.rs`, `logos.rs`, `logo_mask.rs` | Wallpaper animado, dissolução, `nori fetch` e os logos que ele gira (a Nori, `arch`, `linux`, imagens). |
| `sound.rs` | Sons de eventos (`serp sound`, aba *Sons*): síntese dos sons embutidos, player, decisão de quando tocar. |
| `tmuxcfg.rs`, `tmuxview.rs` | Tema e instalação segura no `tmux.conf`; sessão por terminal; visão geral do tmux. |
| `importer.rs`, `panelmon.rs` | Importação transacional de pacotes; política de monitor dos painéis e área útil. |
| `backup.rs`, `hooks.rs`, `presets.rs`, `doctor.rs` | Backups (mantém 40), ganchos, presets, diagnóstico/export/import. |
| `tui.rs`, `preview.rs`, `mock.rs` | Configurador interativo (ver [02b-serp-tui.md](02b-serp-tui.md)). |

## 3. Fluxo central

```
 usuário ──► TUI (serp) ─┐
             serp set ───┼──► settings.toml ──┐   (Settings::save → backup::snapshot_before)
             edição ─────┘                    │
                                              ▼
                        perf::effective_settings   (perfil de desempenho por cima, sem gravar)
                        schedule::overlay          (tema por horário por cima)
                                              │
                        palette::resolve ─────┤  (tema embutido OU matugen + cache)
                                              ▼
                        render::render_all  (templates + vars) ── falha aqui = nada é gravado
                                              ▼
                        render::write_all   (grava SÓ o que mudou; devolve a lista "changed")
                                              ▼
              ┌──────────────── apply::run_with: reload? ─────────────────┐
              │ não: SERP_NO_RELOAD / --no-reload / sem bspwm → termina   │
              │ sim: inicia/para daemons e recarrega por arquivo mudado   │
              └──────────────────────────────────────────────────────────┘
```

Recarga por arquivo alterado (`apply::run_with`):

| Arquivo que mudou | Ação |
|---|---|
| `generated/bspwm.sh` | `bash generated/bspwm.sh` (bordas, gaps, regras `bspc`); pulado em troca suave de wallpaper (`soft`). |
| `sxhkd/sxhkdrc` | `pkill -USR1 -x sxhkd` |
| `picom/picom.conf` | `pkill -x picom` e `picom --config … -b` após 0,3 s |
| `dunst/dunstrc` | `dunstctl reload` (modo suave) ou `pkill dunst` + `dunst -conf` |
| `eww/eww.yuck`, `eww/vars.scss` | `eww reload` (só cores, modo suave) ou `scripts/bar.sh` |
| `generated/redshift.conf` | `night::restart` |
| `generated/kitty-colors.conf` | `pkill -USR1 -x kitty` |
| `generated/ghostty-colors` | `pkill -USR2 -x ghostty` |

Antes disso, no mesmo `apply`: reiniciam/param os daemons conforme `clipboard.enabled`, `battery.warn`, `schedule.enabled`, `display.hotplug`, `theme.slideshow`/playlist, `menu_roll`; sobe `barfs`; restaura o equalizador se estava ligado (`eq::load().enabled`). Também são recriados a cada apply os avatares `generated/nori*.png` e `generated/palette.json`, e `themes::install` escreve em nvim/VS Code/Qt/GTK (pulado com `SERP_NO_THEMES`). O `main.rs::report` dispara o gancho `apply`.

Saídas geradas pela lista `render::outputs` + extras de `render_all`: `picom/picom.conf` (`picom.conf.tpl` ou `picom-ftlabs.conf.tpl`, escolhido por `picomx::detect`), `eww/eww.yuck`, `eww/vars.scss`, `rofi/{launcher,power,wallpaper,clipboard}.rasi`, `dunst/dunstrc`, `generated/{bspwm.sh,kitty-colors.conf,ghostty-colors,gtk.css,lock-color,fastfetch.jsonc,nori-logo.ans,redshift.conf,autostart.sh}`, `sxhkd/sxhkdrc`. Lista completa em [17-referencia-de-arquivos.md](17-referencia-de-arquivos.md).

> `fastfetch.user.jsonc` (raiz): se existir, substitui o modelo e o `serp` nunca o grava.

### 3.1 Troca de wallpaper (caso especial)

`apply::change_wallpaper`: grava `~/.local/state/bspwm-serp/wallpaper`; se `theme.wallpaper_fade` e possível (bspwm rodando, sem vídeo, sem `SERP_NO_RELOAD`), faz `wallfx::crossfade` enquanto uma thread resolve a paleta (matugen); as bordas do bspwm são interpoladas (`mix_hex`) e, após 35 % da dissolução, `run_with(…, soft=true)` aplica o resto. Caso contrário, `feh` direto + `apply::run`.

## 4. Processos em segundo plano

Todos são o próprio `serp` (exceto picom, dunst, sxhkd, eww), iniciados com `setsid -f`. Detecção de "já rodando" por `pgrep -f` ou arquivo de PID.

| Processo | Comando | Quem inicia | Função / detecção |
|---|---|---|---|
| clip daemon | `serp clip daemon` | `apply` (se `clipboard.enabled`) | Lê `clipboard`/`primary` a cada 500 ms, grava histórico; relê settings a cada 20 ciclos e sai se desligado. PID em `state/clip.pid`. |
| battery watch | `serp battery watch` | `apply` (se `battery.warn` e há bateria) | Avisos de bateria baixa. PID em `$XDG_RUNTIME_DIR/serp-battery<DISPLAY>.pid`. |
| barfs | `serp barfs` | `bspwmrc` e `apply` (`barfs::start`) | Manda a barra para o fundo quando há tela cheia no monitor dela (`bspc subscribe` + checagem periódica). Detecção `pgrep -f "serp barfs"`. |
| display watch | `serp display watch` | `display boot` / `apply` (se `display.hotplug`) | Poll de 3 s do xrandr; aplica política `display.on_connect`. |
| schedule watch | `serp schedule watch` | `apply` (se `schedule.enabled`) | Troca de tema por período. PID em `state/schedule.pid`. |
| audio watch | `serp audio watch --json` | eww (`deflisten vol`) | Emite estado do volume via `pactl subscribe` (com fallback para poll de 300 ms). Não é daemon do `apply`. |
| menu-tag | `serp menu-tag` | `apply` (picom stock + `motion.menu_roll`) | Marca menus de contexto com direção do rolo (`_PICOM_ROLL`). PID em `$XDG_RUNTIME_DIR/serp-menutag<DISPLAY>.pid`. |
| slideshow | `serp wallpaper daemon` | `wallpaper boot` / `apply` | Slideshow/playlist; relê settings a cada 15 s e sai quando ambos estão desligados. |
| vidwall | `xwinwrap` + `mpv` | `vidwall::start` | Wallpaper animado; PIDs em `$XDG_RUNTIME_DIR/serp-vidwall<DISPLAY>.pids`. |
| equalizador | `pipewire` filtro (`nori-eq.conf`) | `serp audio eq restore` | Cadeia de filtros; ver [09](09-audio-equalizador.md). |
| eww daemon | `eww -c eww daemon` | `scripts/bar.sh` | Hospeda barra (`topbar`) e `canvas`. |
| picom | `picom --config picom/picom.conf -b` | `bspwmrc`, `apply` | Compositor. |
| dunst | `dunst -conf dunst/dunstrc` | `bspwmrc`, `apply` | Notificações. |
| sxhkd | `sxhkd -c sxhkd/sxhkdrc` | `bspwmrc` | Atalhos; recarrega com `SIGUSR1`. |

```
bspwmrc
 ├─ serp safe-boot ; serp wallpaper boot ; serp display boot ──► (display watch)
 ├─ sxhkd, picom, dunst, polkit-gnome, nm-applet, xss-lock
 ├─ generated/autostart.sh
 ├─ scripts/bar.sh ─► eww daemon ─► listeners: workspaces.sh, focus.sh, serp audio watch
 └─ serp barfs
serp apply ─► clip daemon, battery watch, schedule watch, display watch,
              menu-tag, slideshow, barfs, eq restore (conforme settings)
```

## 5. Painéis gráficos em Rust

Painéis: `controlcenter.rs` (Super+C), `mediapanel.rs`, `audiopanel.rs`, `netpick.rs` (Wi-Fi/BT), `powerpanel.rs`, `overview.rs`, `switcher.rs`, `picker.rs`, `clippick.rs` e a tela de bloqueio `lockui/mod.rs`. Padrão comum (verificado em `powerpanel.rs::run_inner`, igual nos demais):

```
 serp <painel>
   │ 1. Settings::load + setlocale
   │ 2. arquivo de PID em $XDG_RUNTIME_DIR (toggle: 2ª chamada mata a 1ª — SIGTERM)
   │ 3. RustConnection::connect (x11rb); monitor sob o ponteiro (RandR)
   │ 4. create_window com override_redirect(1) + WM_CLASS "serp-…"
   │ 5. grab_keyboard (até 100 tentativas × 20 ms) + grab_pointer
   │ 6. xkbcommon: Keymap::new_from_names (kb_names) com fallback "us"
   │ 7. cairo ImageSurface + pango; paleta de palette::resolve
   │ 8. laço: poll_for_event → atualiza estado → draw/present (sleep ~15 ms)
   │     └─ threads de leitura enviam resultados por mpsc::Sender<St> (nunca bloqueiam a UI)
   └ 9. ungrab, destroy_window, remove PID
```

Detalhes e exceções:

- **Toggle por PID**: `controlcenter`, `mediapanel`, `audiopanel`, `overview`, `picker`, `clippick`, `powerpanel` e `netpick` (`serp-net-<tipo>.pid`) usam `pid_file()`; o `switcher` não (é mantido pelo Alt apertado) e abre primeiro uma janela `INPUT_ONLY` 1×1 só para o grab.
- **Threads + `mpsc`**: confirmado em `controlcenter.rs` (atualização a cada 2,5 s e `act` para comandos), `mediapanel.rs`, `audiopanel.rs` (espectro), `netpick.rs`, `picker.rs` (miniaturas). `powerpanel.rs` e `overview.rs` não usam `mpsc` (não há leitura lenta).
- Comandos externos disparados em thread (`act`) para a UI não congelar: `wpctl`/`pactl`, `nmcli`, `bluetoothctl`, `playerctl`, `brightnessctl` etc. (veja [08](08-central-de-controle.md), [10](10-wifi-bluetooth.md)).
- O avatar da Nori vem de `generated/nori*.png`.

## 6. Variáveis de ambiente

Levantadas por `grep` em `serp/src`:

| Variável | Onde | Efeito |
|---|---|---|
| `SERP_DIR` | `paths::root` | Raiz do rice (padrão `~/.config/bspwm-serp`). Os ganchos a recebem. |
| `SERP_NO_RELOAD` | `apply.rs`, `display.rs`, `night.rs`, `schedule.rs`, `perf.rs`, `main.rs` | Nenhuma recarga de processos (testes/scripts). |
| `SERP_NO_THEMES` | `apply.rs` | Não escreve em nvim/VS Code/Qt/GTK. |
| `SERP_DISPLAY_DRY` | `display.rs` | Só imprime o `xrandr`, não aplica. |
| `SERP_PICOM_FLAVOR` (`stock`\|`ftlabs`), `SERP_PICOM_BIN` | `picomx.rs` | Força o tipo de picom / binário usado na detecção. |
| `SERP_VIDWALL_MPV_ARGS` | `vidwall.rs` | Argumentos extras do mpv. |
| `SERP_PAM_SERVICE`, `SERP_PAM_CHILD` | `lockui/pam.rs` | Serviço PAM e executável do processo filho de autenticação. |
| `NORI_FAKE_EXTRAS` | `lockui/mod.rs` | Dados falsos nos extras da tela de bloqueio (capturas). |
| `SERP_BARFS_DEBUG`, `SERP_SWITCHER_DEBUG`, `SERP_WS_DEBUG` | `barfs.rs`, `switcher.rs`, `ws.rs` | Depuração. |
| `SERP_EVENT`, `SERP_DIR`, `SERP_PRIMARY` | `hooks.rs`, `main.rs` | **Definidas pelo serp** para os ganchos (`SERP_PRIMARY` só no evento `apply`). `SERP_WALLPAPER` é citada na descrição do evento `wallpaper`, mas nenhum código a define. |
| `XDG_RUNTIME_DIR`, `DISPLAY`, `USER`, `LANG`/`LC_*`, `TERM`, `PATH` | vários | Padrão do sistema; PIDs usam `XDG_RUNTIME_DIR` (fallback `/tmp`). |
| `XDG_SESSION_TYPE=x11` | `bspwmrc`, `apply` (eww) | Força o eww em X11. |

## 7. Ciclo de vida da sessão

`bspwm/bspwmrc` (resumo, na ordem):

1. `export SERP`, `PATH` (inclui `~/.local/bin`, `~/.cargo/bin`) e `XDG_SESSION_TYPE=x11`.
2. `serp safe-boot` (ou `fallback.sh` se `bin/serp` não existe).
3. `serp wallpaper boot` (wallpaper do login — `random` ou o último — e `apply::run(&s, false)`: gera tudo **sem** recarregar; inicia slideshow se ligado).
4. `serp display boot` (aplica layout salvo; inicia o vigia se `display.hotplug`).
5. Cria os desktops (`display.workspaces = split` divide 10 workspaces entre monitores).
6. `bspc config` fixo (bordas, gaps, foco) e depois `generated/bspwm.sh` (valores do serp) e regras `bspc rule`.
7. `setxkbmap`, `xset r rate`, cursor.
8. `sxhkd` (com fallback), `picom`, `dunst`, polkit, `nm-applet`, `xss-lock -- scripts/lock.sh`.
9. `generated/autostart.sh`, `scripts/bar.sh`, `serp barfs`.
10. Se algo falhou (`FAILED`), `notify-send` crítico apontando para `serp doctor`.

Daemons dependentes de settings (clip, bateria, schedule…) sobem no primeiro `serp apply` com bspwm rodando — não no `bspwmrc`.

## 8. Estado, cache e arquivos gerados

Resumo (detalhes, donos e formato em [17-referencia-de-arquivos.md](17-referencia-de-arquivos.md)):

| Local | Conteúdo |
|---|---|
| `~/.local/state/bspwm-serp/` | Estado persistente (wallpaper atual, `eq.json`, `picker.json`, `playlist.json`, perfis, tema por horário…). |
| `~/.cache/bspwm-serp/` | Caches recriáveis (miniaturas, paletas, clima, fundo do bloqueio). |
| `$XDG_RUNTIME_DIR` | PIDs e travas (`serp-*.pid`, `serp-ws*`). |
| `~/.local/share/bspwm-serp/` | Histórico do clipboard e da calculadora. |
| `generated/`, `picom/`, `dunst/`, `rofi/`, `sxhkd/`, `eww/` | Saídas do `apply`. |

## 9. Como modificar

- **Novo campo de configuração**: adicione ao struct em `config.rs` (com padrão), ao `schema.rs` (rótulo/limites), exponha em `render.rs::vars` (`put("chave", …)`) e use `{{chave}}` no template em `serp/templates/`.
- **Novo arquivo gerado**: acrescente uma linha em `render::outputs` (ou `out.push` em `render_all`), crie o `.tpl` e trate a recarga em `apply::run_with` (`touched("…")`). Adicione o caminho ao `.gitignore`.
- **Novo atalho**: entrada `b!(…)` em `keybinds.rs::BINDS`.
- **Novo painel**: copie o esqueleto de `powerpanel.rs` (PID toggle, `override_redirect`, grabs, xkbcommon), registre o módulo (`mod`) e o subcomando em `main.rs`.
- Templates são embutidos com `include_str!`: após editar, **recompile** (`cargo build --release` em `serp/`) e rode `serp apply`.

## 10. Limitações e inconsistências

- `doctor.rs` lê `~/.cache/bspwm-serp/serp.log`, mas nada no repositório grava esse arquivo (ver `grep serp.log`); o aviso nunca dispara a menos que você redirecione logs para lá.
- `scripts/wallpaper.sh` (rofi) guarda `state/wallpaper-sort`; o seletor atual (`serp picker`, Super+W) usa `picker.json`. O script é legado.
- A detecção de daemons por `pgrep -f "serp …"` pode casar processos de outro usuário/sessão; não foi testado com múltiplos usuários.
- Em `hooks.rs::EVENTS` há 8 eventos, mas só `apply` (`main.rs::report`) e os de `scripts/shot.sh` (`screenshot`, `recording-start/stop`, via `serp hooks run`) são disparados por código do repositório; `session-start`, `wallpaper`, `monitors` e `night` não têm chamador (só rodam manualmente com `serp hooks run`).
- Painéis exigem X11 (não há suporte a Wayland).

## 11. Testes e desenvolvimento

```bash
cd serp && cargo build --release     # binário em serp/target/release/serp (copiado para bin/serp)
cargo test                           # testes unitários nos próprios módulos (#[cfg(test)])
SERP_NO_RELOAD=1 SERP_NO_THEMES=1 SERP_DIR=/tmp/rice-teste ./target/release/serp apply
```

Use `SERP_DIR` para testar sem tocar na configuração real e `serp doctor` / `serp doctor --perf` para diagnóstico. Veja [04-desenvolvimento.md](04-desenvolvimento.md).

## Veja também

- [02-serp-cli.md](02-serp-cli.md) · [02b-serp-tui.md](02b-serp-tui.md) · [03-configuracao.md](03-configuracao.md) · [04-desenvolvimento.md](04-desenvolvimento.md)
- [05-instalacao.md](05-instalacao.md) · [06-sessao-bspwm.md](06-sessao-bspwm.md) · [07-barra-eww.md](07-barra-eww.md)
- [17-referencia-de-arquivos.md](17-referencia-de-arquivos.md) · [18-solucao-de-problemas.md](18-solucao-de-problemas.md)
