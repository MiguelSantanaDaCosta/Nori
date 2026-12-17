# 17 — Referência de arquivos do Nori

Tabela exaustiva dos arquivos que o Nori lê, grava ou gera: configuração, saídas do `serp apply`, estado persistente, cache, arquivos de execução (PID/trava) e dados do usuário. Cada linha informa o **caminho**, **quem escreve**, **quem lê**, **formato** e **se pode apagar**. Levantado por `grep` em `serp/src`, `scripts/` e `eww/scripts/` (paths: `serp/src/paths.rs`).

**Índice**

1. [Diretórios e variáveis](#1-diretórios-e-variáveis)
2. [Configuração e backups (na raiz)](#2-configuração-e-backups)
3. [Arquivos gerados pelo apply](#3-arquivos-gerados-pelo-apply)
4. [Estado persistente](#4-estado-persistente)
5. [Cache](#5-cache)
6. [Execução: PIDs e travas](#6-execução-pids-e-travas)
7. [Dados do usuário](#7-dados-do-usuário)
8. [Arquivos fora do repositório alterados pelo serp](#8-arquivos-fora-do-repositório-alterados-pelo-serp)
9. [Limpeza segura](#9-limpeza-segura)
10. [Inconsistências](#10-inconsistências)

---

## 1. Diretórios e variáveis

| Nome usado abaixo | Caminho real | Definido em |
|---|---|---|
| `ROOT` | `~/.config/bspwm-serp` (ou `$SERP_DIR`) | `paths::root` |
| `STATE` | `~/.local/state/bspwm-serp` | `paths::state_dir` (**não** usa `XDG_STATE_HOME`) |
| `CACHE` | `~/.cache/bspwm-serp` | `paths::cache_dir` (**não** usa `XDG_CACHE_HOME`) |
| `RUN` | `$XDG_RUNTIME_DIR` (fallback `/tmp`) | vários módulos |
| `SHARE` | `~/.local/share/bspwm-serp` | `clip.rs`, `calc.rs` |
| `<D>` | `$DISPLAY` com `:`, `.`, `/` trocados por `_` (ex.: `:0` → `_0`) | `battery.rs`, `menutag.rs`, `vidwall.rs`, `ws.rs` |

Legenda "Apagar?": **Sim** = recriado automaticamente sem perda; **Cuidado** = perde preferência/estado; **Não** = é a sua configuração.

## 2. Configuração e backups

| Caminho | Escreve | Lê | Formato | Apagar? |
|---|---|---|---|---|
| `ROOT/settings.toml` | `Settings::save` (`config.rs`): TUI, `serp set`, `serp preset load`, `display`, `mode` etc.; `safe-boot`/`backup restore` | Todo comando do serp (`Settings::load`); `bspwmrc` indiretamente | TOML (`toml::to_string_pretty`; o campo `wallpaper` é zerado ao salvar) | **Não** (se faltar, vale o padrão `Settings::default`) |
| `ROOT/settings.example.toml` | Mantenedor (versionado) | Humanos | TOML | Sim |
| `ROOT/backups/settings-<unix>.toml` | `backup::snapshot_before`, chamado antes de cada gravação que muda o arquivo (mantém `KEEP = 40`) | `serp backup list/restore`, `safe_boot` | TOML (cópia do settings anterior) | Sim (perde histórico) |
| `ROOT/backups/hypr-motion/` | Não é escrito pelo código atual (resíduo de versão anterior) | — | — | Sim |
| `ROOT/settings.quebrado-<unix>.toml` | `doctor::safe_boot` (cópia do arquivo inválido) | Humanos | TOML inválido | Sim |
| `ROOT/hooks/<evento>` e `hooks/<evento>.d/*` | Usuário | `hooks.rs` (`scripts`, `run`; precisa de bit de execução; limite de 15 s) | Script executável | Não |
| `ROOT/presets/*.toml` | `serp preset save`, usuário | `presets.rs` (`serp preset list/load/delete`) | TOML parcial de settings | Cuidado |
| `ROOT/fastfetch.user.jsonc` | Usuário | `render::render_all` (substitui o modelo; o serp **nunca** grava) | JSONC com `{{cores}}` | Não |
| `ROOT/fonts/` | Usuário | `fonts.rs` (`serp fonts list/install`) | Arquivos de fonte | Não |

Também em `ROOT/`: `serp export <arq>` cria um `.tar.gz` com `settings.toml`, `hooks` e `presets` (`doctor::export`), onde você escolher.

## 3. Arquivos gerados pelo apply

Todos são reescritos **apenas se o conteúdo mudou** (`render::write_all`). Edições manuais se perdem. Apagar é **Sim**: `serp apply` os recria (inclusive para quem ainda não tem o arquivo). Todos os modelos estão em `serp/templates/`.

| Caminho | Modelo / origem | Lido por | Formato |
|---|---|---|---|
| `ROOT/picom/picom.conf` | `picom.conf.tpl` ou `picom-ftlabs.conf.tpl` (`picomx::detect`) | picom (`bspwmrc`, `apply`) | libconfig |
| `ROOT/dunst/dunstrc` | `dunstrc.tpl` | dunst | INI |
| `ROOT/rofi/launcher.rasi` | `launcher.rasi.tpl` | `scripts/launcher.sh`, menus rofi (`devtools`, `notif`, `perf`) | rasi |
| `ROOT/rofi/power.rasi` | `power.rasi.tpl` | `scripts/power.sh`, `display.rs` (menu de tela) | rasi |
| `ROOT/rofi/wallpaper.rasi` | `wallpaper.rasi.tpl` | `scripts/wallpaper.sh` | rasi |
| `ROOT/rofi/clipboard.rasi` | `clipboard.rasi.tpl` | `clip.rs` (menu rofi do clipboard) | rasi |
| `ROOT/eww/eww.yuck` | `eww.yuck.tpl` | eww | yuck |
| `ROOT/eww/vars.scss` | `vars.scss.tpl` | `eww/eww.scss` (import) | SCSS |
| `ROOT/sxhkd/sxhkdrc` | `keybinds::render_sxhkdrc` (tabela `BINDS`) | sxhkd | sxhkdrc |
| `ROOT/generated/bspwm.sh` | `bspwm.sh.tpl` | `bspwmrc`, `apply` | bash |
| `ROOT/generated/autostart.sh` | `lists::render_autostart` | `bspwmrc` | bash |
| `ROOT/generated/kitty-colors.conf` | `kitty.conf.tpl` | kitty (`include`) | kitty.conf |
| `ROOT/generated/ghostty-colors` | `ghostty.tpl` | ghostty | config ghostty |
| `ROOT/generated/gtk.css` | `gtk.css.tpl` | GTK (se você o importar) | CSS |
| `ROOT/generated/lock-color` | `lock-color.tpl` | `lock.rs` (fallback i3lock) | texto (cor) |
| `ROOT/generated/fastfetch.jsonc` | `fastfetch.jsonc.tpl` ou `fastfetch.user.jsonc` | fastfetch | JSONC |
| `ROOT/generated/nori-logo.ans` | `fetch::static_logo` (logo de `fetch.logo`/`fetch.style`) | shell/fastfetch | ANSI |
| `ROOT/generated/tmux.conf` | `tmuxcfg::render_conf` | tmux (`source-file` no bloco do Nori) | tmux.conf |
| `ROOT/sounds/` · `ROOT/sounds/nori/` | você (`serp sound add`) · `sound::ensure_builtin` (8 sons sintetizados) | `serp sound`, aba *Sons* | wav/ogg/mp3/flac |
| `ROOT/hooks-importados/` | `serp import` (hooks do pacote, **sem** permissão de execução) | você revisa e move para `hooks/` | scripts |
| `ROOT/.generate-only/` | `serp apply --generate-only` (estado e cache isolados) | — | pastas |
| `~/.local/state/bspwm-serp/install.manifest` | `install.sh` | `--uninstall`, `--reinstall`, `--update` | TSV: tipo, caminho, destino, backup |
| `~/.local/state/bspwm-serp/tmux-backup/` | `serp tmux install` | `serp tmux restore` | cópia do tmux.conf original + manifest |
| `~/.local/state/bspwm-serp/clip-pause` | `serp clip pause` | o daemon do clipboard | segundos (0 = até retomar) |
| `~/.local/state/bspwm-serp/barfs.lock` | `serp barfs` | ele mesmo (uma instância só, `flock`) | trava |
| `~/.config/bspwm-serp-backup-update-*/` | `install.sh --update` | `--restore-changes` | suas versões, `conflitos.patch`, `LEIA-ME.txt` |
| `ROOT/generated/redshift.conf` | `night::render_conf` | redshift (`night.rs`) | INI |
| `ROOT/generated/palette.json` | `apply::run_with` | `fetch.rs`, `scripts/shot.sh`/`shot_overlay.py`, `apply::old_palette` | JSON `{name, colors}` |
| `ROOT/generated/nori.png`, `nori-sono.png`, `nori-brava.png` (128 px) e `nori-grande.png` (320 px) | `lockui::mascot::Iguana` (a cada apply) | dunst (ícones), painéis (`controlcenter`, `powerpanel`) | PNG |
| `ROOT/generated/nvim-palette.lua` | `themes::install` (se `apps_theme.nvim`) | `~/.config/nvim/colors/serp.lua` | Lua |
| `ROOT/generated/nori-eq.conf` | `eq.rs` (ao ligar o equalizador) | PipeWire (`pipewire -c`) | conf do PipeWire |

## 4. Estado persistente

Em `STATE` (`~/.local/state/bspwm-serp/`). Sem estes arquivos o Nori volta ao comportamento padrão.

| Arquivo | Escreve | Lê | Formato | Apagar? |
|---|---|---|---|---|
| `wallpaper` | `apply::set_wallpaper`/`change_wallpaper` | `restore_wallpaper`, `random_wallpaper`, `lock.rs`, painéis | caminho absoluto (1 linha) | Cuidado (perde o wallpaper atual) |
| `eq.json` | `eq::save` | `eq::load` (`apply`, painel de áudio) | JSON `EqState {enabled, gains[10], preset, prev_sink}` | Cuidado |
| `picker.json` | `picker.rs` | `picker.rs` | JSON `{sort, scale, favs[]}` | Cuidado (perde favoritos) |
| `playlist.json` | `picker::write_playlist` | `picker::read_playlist`, `apply::slideshow_loop` | JSON `{active, minutes, shuffle, items[], idx}` | Cuidado |
| `clip.pid` | `clip::daemon` | `clip.rs::other_daemon_alive` | PID | Sim |
| `schedule.pid` | `schedule::watch` | `schedule::running` | PID | Sim |
| `schedule-last` | `schedule.rs` | `schedule.rs` | texto (`day`/`night`) | Sim |
| `schedule-manual` | `schedule::set_manual` | `schedule::manual_for` | `"<período> light\|dark"`; some na virada do período | Sim |
| `night-manual` | `night::set_manual` | `night::manual` | `on` ou `off` | Sim |
| `perf-last` | `perf::sync` | `perf::sync` | nome do perfil efetivo | Sim |
| `perf-prof`, `perf-hz`, `perf-pres` | `perf.rs` (`write_state`) | `perf.rs` | texto (perfil anterior; marcador de taxa; `"<dnd> <caf>"`) — existem só enquanto o efeito dura | Sim |
| `caffeine` | `notif::caffeine` | `notif::caffeine_on` | linha 1 = PID do `systemd-inhibit`; linha 2 = timeouts do `xset` salvos | Sim (ao ligado, deixa o inhibit órfão) |
| `display-last` | `display.rs` (linha `xrandr` aplicada) | Humanos/diagnóstico | texto (comando xrandr) | Sim |
| `last-geometry` | `scripts/shot.sh` | `scripts/shot.sh` | `"x y w h"` | Sim |
| `recording.pid`, `recording` | `scripts/shot.sh` | `scripts/shot.sh` | PID / caminho do vídeo; existem só gravando | Sim (se não estiver gravando) |
| `thumb.png` | `scripts/shot.sh` (miniatura da gravação) | notificação | PNG | Sim |
| `wallpaper-sort` | `scripts/wallpaper.sh` (legado) | idem | texto | Sim |

## 5. Cache

Em `CACHE` (`~/.cache/bspwm-serp/`). Tudo é recriável.

| Caminho | Escreve | Lê | Formato | Apagar? |
|---|---|---|---|---|
| `palettes/<hash16>.json` | `palette::resolve` (cache do matugen) | idem | JSON de cores | Sim (reexecuta o matugen) |
| `thumbs-picker/<hash16>.png` | `picker.rs` | `picker.rs` | PNG | Sim |
| `thumbs/` | `scripts/wallpaper.sh` | idem | miniaturas | Sim |
| `ws-thumbs/` | `overview.rs` | `overview.rs` | PNG | Sim |
| `vidwall/<hash16>.png` | `vidwall::thumb` (quadro do vídeo) | `apply::show_wallpaper`, `lock.rs` | PNG | Sim |
| `lock/<hash16>.png` | `lock::background` (wallpaper desfocado/escurecido; guarda só os 4 mais recentes) | `lockui` | PNG | Sim |
| `fontprev/<hash16>.png` | `preview.rs` | TUI | PNG | Sim |
| `weather.json` | `weather.rs` | `serp weather` (barra) | JSON | Sim |
| `location.json` | `weather.rs` | `weather.rs` | JSON | Sim |
| `cover-<hash>` | `controlcenter::cover_path` (baixa a capa com `curl`) | central, painel de mídia | imagem | Sim |
| `net.log` | `netpick::log` (corta em 32 KB) | Humanos | texto `HH:MM:SS msg` | Sim |
| `lock.log` | `lockui::log_line` (corta em 64 KB, sem senha) | Humanos | texto | Sim |
| `serp.log` | **ninguém** no repositório | `doctor.rs` | texto | Sim (ver [§10](#10-inconsistências)) |

## 6. Execução: PIDs e travas

Em `RUN`. Somem no logout/reboot. `<D>` = `$DISPLAY` normalizado.

| Arquivo | Escreve | Lê | Função |
|---|---|---|---|
| `serp-power.pid`, `serp-controlcenter.pid`, `serp-mediapanel.pid`, `serp-audiopanel.pid`, `serp-overview.pid`, `serp-picker.pid`, `serp-clippick.pid` | cada painel | o mesmo painel (2ª execução envia `SIGTERM` e fecha: *toggle*) | PID do painel aberto |
| `serp-net-wifi.pid`, `serp-net-bt.pid` | `netpick.rs` | `netpick.rs` | idem, um por tipo |
| `serp-battery<D>.pid` | `battery::watch` | `battery::running` | daemon de bateria |
| `serp-menutag<D>.pid` | `menutag::daemon` | `menutag::running` | daemon dos menus de contexto |
| `serp-vidwall<D>.pids` | `vidwall.rs` | `vidwall::stop` | PIDs do `xwinwrap`/`mpv` (um por linha) |
| `serp-ws<D>.lock` | `ws.rs` (flock) | `ws.rs` | fila de trocas de workspace |
| `serp-ws<D>.fired` | `ws.rs` | `ws.rs` | instante (ms) da última animação |
| `serp-ws<D>.wheel` | `ws.rs` | `ws.rs` | instante (ms) do último evento de roda (descarte, 140 ms) |
| `serp-ws-pending<D>` | `ws.rs` | `ws.rs::merge_pending` | janelas ainda marcadas (1ª linha = id da troca) |
| `serp-ws-scroll` | `eww/scripts/ws-scroll.sh` | idem | trava de rolagem na barra (timestamp) |
| `rofi-wallpaper.pid` | `scripts/wallpaper.sh` (`rofi -pid`) | idem | rofi do seletor legado |
| `eww-server_<hash>` | eww | eww | socket do daemon (não é do serp) |

> No `$XDG_RUNTIME_DIR` aparece também `rofi.pid`; **não encontrei** no repositório quem o cria (nenhum `-pid` além de `rofi-wallpaper.pid`) — provavelmente configuração externa do rofi.

Processos sem arquivo de PID (detecção por `pgrep -f`): `serp clip daemon` (também tem `clip.pid`), `serp barfs`, `serp display watch`, `serp wallpaper daemon`.

## 7. Dados do usuário

Em `SHARE` (`~/.local/share/bspwm-serp/`) e outros.

| Caminho | Escreve | Lê | Formato | Apagar? |
|---|---|---|---|---|
| `clipboard/history.jsonl` (+ `history.jsonl.tmp` na regravação) | `clip.rs::save`/`store` (daemon) | `clippick.rs`, `serp clip …` | JSON Lines (texto, tipo, `pinned`, `file`, `bytes`, instante) | Cuidado (perde histórico e fixados). Diretório protegido por `secure_dir`. |
| `clipboard/img/<arquivo>` | `clip.rs` | `clippick.rs` | imagens copiadas | Cuidado |
| `calc-history` | `calc.rs` | `calc.rs` | texto (uma conta por linha) | Sim |
| `~/.local/share/fonts/bspwm-serp/` | `serp fonts install` | fontconfig | fontes | Cuidado |
| Pasta de capturas (`screenshot.dir`, padrão `~/Pictures/Screenshots`) e vídeos (`screenshot.video_dir`, padrão `~/Videos`) | `scripts/shot.sh` | usuário | PNG/MP4 | Não |

## 8. Arquivos fora do repositório alterados pelo serp

Gravados em `apply` por `themes::install` (desligável por campo de `apps_theme` ou por `SERP_NO_THEMES`):

| Caminho | Condição | Observação |
|---|---|---|
| `~/.config/nvim/colors/serp.lua` | `apps_theme.nvim` | lê `ROOT/generated/nvim-palette.lua` |
| `~/.vscode*/extensions/serp.serp-theme-1.0.0/{package.json,themes/serp-color-theme.json}` | `apps_theme.vscode` e pasta `.vscode`/`.vscode-oss` existir | extensão local |
| `~/.config/{Code,Code - OSS,VSCodium}/User/settings.json` | `vscode_activate` / `vscode_fonts` | só chaves do serp; cria `settings.json.serp-bak` uma vez (`backup_once`) |
| `~/.config/{qt5ct,qt6ct}/colors/serp.conf` e `<tool>.conf` | `apps_theme.qt` e pasta existir | cria `.serp-bak` uma vez |
| gsettings `org.gnome.desktop.interface` (`color-scheme`, `gtk-theme`) | `apps_theme.gtk_sync` | via `gsettings set` |

## 9. Limpeza segura

```bash
# Cache inteiro (tudo é recriado sob demanda)
rm -rf ~/.cache/bspwm-serp

# Regerar tudo que é gerado (sem recarregar processos)
SERP_NO_RELOAD=1 serp apply        # ou: serp apply --no-reload

# Zerar estado (perde wallpaper atual, favoritos, equalizador, playlist)
rm -rf ~/.local/state/bspwm-serp
```

Evite apagar `settings.toml`, `hooks/`, `presets/` e `~/.local/share/bspwm-serp/clipboard` sem copiar antes (`serp export` guarda os três primeiros).

## 10. Inconsistências

- `CACHE/serp.log` é lido por `doctor.rs` (linha ~169) e não é escrito por nenhum código do repositório.
- `ROOT/backups/hypr-motion/` existe na instalação examinada, mas nenhum módulo atual o menciona.
- `STATE` e `CACHE` são fixos em `~/.local/state` e `~/.cache`: `XDG_STATE_HOME`/`XDG_CACHE_HOME` são ignorados.
- Painéis usam `XDG_RUNTIME_DIR` com fallback `/tmp`, mas os PIDs dos painéis (`serp-power.pid` etc.) **não** incluem o `DISPLAY` no nome, ao contrário de bateria, menutag, vidwall e ws.

## Veja também

- [01-arquitetura.md](01-arquitetura.md) — fluxo do apply e processos
- [03-configuracao.md](03-configuracao.md) — campos do `settings.toml`
- [18-solucao-de-problemas.md](18-solucao-de-problemas.md)
- [16-wallpaper-clipboard-capturas-fetch.md](16-wallpaper-clipboard-capturas-fetch.md), [09-audio-equalizador.md](09-audio-equalizador.md), [13-perfis-horario-noturno.md](13-perfis-horario-noturno.md)
