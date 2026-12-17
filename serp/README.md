# serp — o programa do Nori

Crate Rust (edição 2024, Rust ≥ 1.85) que produz o binário `serp` (e o alias `nori`). É, ao mesmo tempo:

- o **dono das configurações** (`settings.toml`) e o **gerador** de todos os arquivos (picom, dunst, rofi, eww, sxhkd…);
- o **configurador** interativo (TUI) e a **CLI**;
- os **painéis gráficos** próprios (central, mídia/EQ, Wi-Fi/Bluetooth, energia, visão geral, Alt+Tab, seletor de wallpapers, clipboard, bloqueio);
- os **vigias** em segundo plano (clipboard, bateria, monitores, barra em tela cheia, tema por horário, áudio).

```bash
cargo build --release          # gera target/release/serp  (bin/serp aponta para ele)
cargo test --release           # 165 testes unitários
```

Manual: [`docs/manual/04-desenvolvimento.md`](../docs/manual/04-desenvolvimento.md) (guia do desenvolvedor) e
[`01-arquitetura.md`](../docs/manual/01-arquitetura.md).

## Estrutura

| Caminho | Papel |
|---|---|
| `src/main.rs` | CLI (clap): enum `Cmd` e subcomandos |
| `src/config.rs` | `Settings` e todas as structs de configuração, com os padrões (`Default`) e os presets |
| `src/schema.rs` | tabela declarativa dos campos (`SECTIONS`), grupos/ícones da TUI e busca |
| `src/render.rs`, `templates/` | variáveis e templates → arquivos gerados |
| `src/apply.rs` | `serp apply`: gera, grava só o que mudou e recarrega serviços; camadas de perfil/horário |
| `src/tui.rs`, `preview.rs`, `mock.rs` | o configurador |
| `src/palette.rs`, `themes.rs`, `wallfx.rs`, `vidwall.rs`, `picker.rs` | cores do wallpaper, temas dos apps, dissolução, vídeo, seletor |
| `src/controlcenter.rs`, `mediapanel.rs`, `audiopanel.rs`, `eq.rs`, `audio.rs` | central, player, painel de áudio, equalizador, módulo de volume |
| `src/netpick.rs` | seletores de Wi-Fi e Bluetooth |
| `src/powerpanel.rs`, `overview.rs`, `switcher.rs`, `ws.rs` | energia, visão geral, Alt+Tab, troca de workspace |
| `src/perf.rs`, `schedule.rs`, `night.rs`, `battery.rs` | perfis, tema por horário, luz noturna, bateria |
| `src/lock.rs`, `lockui/` | bloqueio (UI própria, mascote, PAM) |
| `src/clip.rs`, `clippick.rs`, `launch.rs`, `calc.rs`, `notif.rs`, `fetch.rs` | clipboard, launcher, notificações, `nori fetch` (o logo gira em ASCII/cores/letras 3D) |
| `src/display.rs`, `keybinds.rs`, `hooks.rs`, `backup.rs`, `presets.rs`, `doctor.rs` | monitores (hotplug, autoconfiguração), atalhos, ganchos, backups, presets, diagnóstico |
| `src/importer.rs`, `panelmon.rs` | importação transacional (`serp import`); monitor e área útil dos painéis |
| `src/sound.rs` | sons de eventos (`serp sound`) |
| `src/tmuxcfg.rs`, `tmuxview.rs` | integração com o tmux (tema, instalação com backup, visão geral) |
| `src/logos.rs`, `logo_mask.rs` | logos do `nori fetch` (a Nori, arch, linux, imagens) |
| `templates/` | modelos dos arquivos gerados + `presets/*.toml` |
| `data/emoji.tsv` | 1923 emojis embutidos (modo emoji do launcher) |

## Variáveis de ambiente úteis

| Variável | Efeito |
|---|---|
| `SERP_DIR` | raiz do projeto (padrão `~/.config/bspwm-serp`) |
| `SERP_NO_RELOAD=1` | gera arquivos, mas não recarrega nenhum processo |
| `SERP_NO_THEMES=1` | não escreve nos temas de nvim/VS Code/Qt/GTK |
| `NORI_DEMO=1` | painéis usam dados de exemplo (capturas de tela e docs); `NORI_DEMO_COVER` = capa de exemplo |
| `NORI_FAKE_EXTRAS` | valores falsos para os chips do bloqueio (`Artista\|Título\|3`) |

Lista completa: [17 Referência de arquivos](../docs/manual/17-referencia-de-arquivos.md).
