# O comando `serp` (CLI)

> Referência de todos os subcomandos do `serp` (alias `nori`): o que cada um faz, com exemplos reais, e como o programa descobre onde está o projeto.

**Índice**

1. [Visão geral](#1-visão-geral)
2. [Como usar](#2-como-usar)
3. [Como funciona por dentro](#3-como-funciona-por-dentro)
4. [Referência dos subcomandos](#4-referência-dos-subcomandos)
5. [Arquivos, estado e cache](#5-arquivos-estado-e-cache)
6. [Variáveis de ambiente](#6-variáveis-de-ambiente)
7. [Solução de problemas](#7-solução-de-problemas)
8. [Testes e desenvolvimento](#8-testes-e-desenvolvimento)
9. [Veja também](#veja-também)

---

## 1. Visão geral

`serp` é o binário Rust do projeto Nori (antes "bspwm-serp"). Ele é ao mesmo tempo:

- o **configurador**: sem argumentos abre a TUI (veja [02b-serp-tui.md](02b-serp-tui.md));
- o **gerador**: lê `settings.toml` e escreve os arquivos de picom, dunst, rofi, eww, sxhkd etc. (`serp apply`);
- o **host dos painéis gráficos** (central de controle, mídia, Wi-Fi/Bluetooth, energia, visão geral, Alt+Tab, seletor de wallpaper, clipboard, bloqueio), que são subcomandos do mesmo binário;
- um conjunto de **utilitários de sessão** (áudio, modo noturno, perfis, monitores, workspaces…), chamados pelos atalhos do sxhkd, pelo `bspwmrc` e pela barra.

`nori` é o **mesmo binário** com outro nome: o instalador cria dois links simbólicos (`install.sh`, função `do_build`):

```text
~/.local/bin/serp  ->  <repo>/bin/serp  ->  <repo>/serp/target/release/serp
~/.local/bin/nori  ->  <repo>/bin/serp
```

Em `serp/src/main.rs` o nome do comando no clap é fixo (`#[command(name = "serp", ...)]`); por isso `nori --help` também imprime `Usage: serp`. Não há tratamento especial do `argv[0]`.

## 2. Como usar

```bash
serp                      # abre o configurador (TUI)
serp --help               # lista os subcomandos
serp <comando> --help     # ajuda de um subcomando
serp --version            # versão (vem do Cargo.toml)
nori apply                # idêntico a `serp apply`
```

Receita mais comum de uso por script:

```bash
serp get bar.opacity                # lê            -> 88
serp set bar.position top           # grava + aplica (barra vai para o topo)
serp set bar.opacity 70 --no-apply  # grava sem gerar/recarregar nada
serp apply                          # gera tudo e recarrega o que estiver rodando
```

## 3. Como funciona por dentro

### 3.1 Estrutura de `main.rs`

`serp/src/main.rs` declara os módulos (`mod apply; mod barfs; …`) e define:

- `struct Cli` com `cmd: Option<Cmd>` — `None` chama `tui::run()`;
- `enum Cmd` (subcomandos de primeiro nível) e subenums (`ThemeCmd`, `WallCmd`, `KeysCmd`, `PresetCmd`, `DevCmd`, `NotifCmd`, `CalcCmd`, `BatteryCmd`, `BackupCmd`, `HooksCmd`, `WsCmd`, `MotionCmd`, `DisplayCmd`, `NightCmd`, `ClipCmd`, `FontsCmd`);
- `fn main()` — um grande `match cli.cmd` que despacha para o módulo dono do assunto.

### 3.2 Carga do `settings.toml` e comandos "tolerantes"

```text
main()
  └─ Cli::parse()
  └─ tolerant = cmd ∈ { MenuTag, Calc, Doctor, SafeBoot, Export, Import, Backup }
  └─ s = tolerant ? Settings::load().unwrap_or_default()   # arquivo quebrado -> padrões
                  : Settings::load()?                      # arquivo quebrado -> erro
  └─ match cmd { ... }
```

Os comandos de recuperação precisam funcionar justamente quando o `settings.toml` está inválido, então usam o padrão em vez de abortar. Todos os outros abortam com `parse de <arquivo>` se o TOML estiver quebrado — nesse caso use `serp safe-boot` ou `serp backup restore` (veja [03-configuracao.md](03-configuracao.md#9-recuperação-de-settingstoml-quebrado)).

### 3.3 Fluxo de `set` / `apply`

```text
serp set bar.position top
   │  schema::find(path)  → valida Choice (lista) e Int (min..max)   [main.rs]
   │  Settings::set()     → mantém o tipo do campo existente (bool/int/float/string)
   │  Settings::save()    → backup::snapshot_before() + grava settings.toml
   └─ apply::run(&s, reload=true)
         ├─ perf::effective_settings + schedule::overlay   (camadas por cima, sem tocar no arquivo)
         ├─ palette::resolve → render::render_all → render::write_all (só grava o que mudou)
         ├─ themes::install (nvim, VS Code, Qt, GTK)
         └─ se há sessão bspwm: reinicia/recarrega só o que mudou (sxhkd, picom, dunst, eww…)
   └─ hooks::run("apply", …)
```

Pontos importantes (conferidos em `apply.rs` e `main.rs`):

- `apply` **nunca mexe em processos** se não houver `bspwm` rodando, se `SERP_NO_RELOAD` estiver definida, ou com `--no-reload`.
- `serp set` só valida faixa/lista para campos que existem em `schema::SECTIONS`; outros campos (ex.: `screenshot.freeze`, que está em `config.rs` mas não no schema) são aceitos pelo `Settings::set` com checagem apenas de tipo.
- Para `*.preset` (`bar`, `launcher`, `notifications`, `motion`), `Settings::set` aplica o preset inteiro (`with_preset` / `apply_motion_preset`).
- Chaves de `keybinds.*` podem ser criadas por `set` (`is_keybind` em `config.rs`).

## 4. Referência dos subcomandos

Convenções: `[x]` opcional, `<x>` obrigatório. Subcomandos marcados como *(interno)* aparecem com `hide = true` ou são chamados por scripts; não precisam de uso manual.

### 4.1 Configuração e geração

| Comando | Função |
|---|---|
| `serp apply [--no-reload]` | Gera todos os arquivos a partir do `settings.toml` e recarrega o que estiver rodando. Imprime `paleta: X \| N arquivo(s) alterado(s)` e `recarregado: …`. |
| `serp get <caminho>` | Lê um valor (`serp get bar.opacity`). Seções inteiras saem como JSON (`serp get bar.modules`). Erro `campo desconhecido` se não existir. |
| `serp set <caminho> <valor> [--no-apply]` | Altera, salva e (por padrão) aplica. Valida lista e faixa quando o campo está no schema. |
| `serp preset list \| load <nome> [--full] \| save <nome> [--all] \| delete <nome> [--full]` | Presets de visual e perfis completos. Detalhes em [03-configuracao.md](03-configuracao.md#7-presets-de-visual-e-perfis-completos). |
| `serp keys list \| set <id> "<combinação>" \| reset <id>` | Atalhos do sxhkd. `list` marca com `*` os que você alterou. `set` usa a **mesma validação** do configurador: recusa letra solta (sem Super/Ctrl/Alt; valem sozinhas só F1–F24, `XF86…` e `Print`), compara modificadores como conjunto. Se a combinação **colide** com outra ação, nada é alterado e o comando lista as ações afetadas e as saídas: `--swap` (troca as duas ações de uma vez; só vale se o pedido for a combinação que a outra ação usa hoje) ou `--force` (mantém as duas; lembre que no sxhkdrc a última carregada vence). |
| `serp backup list \| restore <N>` | Backups automáticos do `settings.toml` (1 = mais recente). |
| `serp hooks list \| run <evento>` | Ganchos do usuário. |
| `serp export <arquivo.tar.gz>` / `serp import <arquivo>` | Leva `settings.toml`, `hooks/` e `presets/` para outra máquina. `import` valida os caminhos do pacote, guarda backup e roda `apply`. |
| `serp safe-boot` | Se o `settings.toml` estiver inválido: copia o ruim para `settings.quebrado-<ts>.toml`, restaura o backup válido mais recente (ou volta ao padrão) e avisa por `notify-send`. Usado no início do `bspwmrc`. |
| `serp doctor [--perf] [--secs N]` | Diagnóstico (binários, arquivos, processos, log). Com `--perf`, mede CPU/RAM dos processos do rice por `N` segundos (padrão 3). Sai com código 1 se houver falha. |

Exemplos:

```bash
serp set theme.matugen false
serp set motion.preset hyprland        # aplica o preset inteiro de animações
serp keys set terminal "super + Return"
serp keys reset terminal
serp backup list && serp backup restore 2
serp export ~/nori-backup.tar.gz
serp doctor --perf --secs 5
```

### 4.2 Tema, cores e wallpaper

| Comando | Função |
|---|---|
| `serp theme list` | Lista os 12 temas embutidos (`palette::THEMES`). |
| `serp theme set <nome>` | Usa um tema embutido e **desliga** o matugen (`theme.matugen = false`). |
| `serp theme mode dark \| light \| toggle` | Claro/escuro em tudo (paleta, GTK, Qt, nvim, VS Code). Também aceita `claro`, `escuro`, `alternar`. Com o tema por horário ligado, a troca vale só até a próxima virada de período. |
| `serp wallpaper set <arquivo>` | Define o wallpaper e, com matugen ligado, regera as cores. |
| `serp wallpaper restore` | Reaplica o último wallpaper (estado em `~/.local/state/bspwm-serp/wallpaper`). |
| `serp wallpaper random` | Sorteia da pasta `theme.wallpaper_dir`. |
| `serp wallpaper boot` | *(bspwmrc)* wallpaper do login + `apply --no-reload` + slideshow se ligado. |
| `serp wallpaper daemon` | *(automático)* laço do slideshow. |
| `serp picker` | Seletor gráfico de wallpapers (Super+W). Veja [16-wallpaper-clipboard-capturas-fetch.md](16-wallpaper-clipboard-capturas-fetch.md). |
| `serp schedule [status \| watch \| now]` | Tema por horário (padrão `status`). Veja [13-perfis-horario-noturno.md](13-perfis-horario-noturno.md). |
| `serp motion preset <nome> \| toggle \| status` | Presets de animação: `nenhuma sutil suave fluida elastica rapida hyprland` (`config::MOTION_PRESETS`); `toggle` liga/desliga tudo (Super+Ctrl+A). |
| `serp fonts list \| install [--from DIR]` | Fontes extras → `~/.local/share/fonts/bspwm-serp`. |

```bash
serp theme set nord
serp theme mode toggle
serp wallpaper set ~/Pictures/Wallpapers/praia.jpg
serp motion status     # "ligadas · preset base: suave · velocidade 100% · curva ease-out"
```

### 4.3 Painéis gráficos (X11 + cairo)

Todos são janelas próprias criadas via x11rb; cada um é um subcomando.

| Comando | Atalho / origem | Manual |
|---|---|---|
| `serp center` | Super+C | [08](08-central-de-controle.md) |
| `serp media` | clique no título da faixa na barra | [09](09-audio-equalizador.md) |
| `serp audio panel` | clique no ícone de volume | [09](09-audio-equalizador.md) |
| `serp net wifi \| bt` (aceita `wi-fi`, `bluetooth`) | clique nos ícones da barra | [10](10-wifi-bluetooth.md) |
| `serp power` | Super+Shift+E | [11](11-menu-de-energia.md) |
| `serp overview` | Super+Ctrl+Tab | [12](12-visao-geral-e-alt-tab.md) |
| `serp switcher [--reverse]` | Alt+Tab / Alt+Shift+Tab | [12](12-visao-geral-e-alt-tab.md) |
| `serp picker` | Super+W | [16](16-wallpaper-clipboard-capturas-fetch.md) |
| `serp clip pick` | Super+V | [16](16-wallpaper-clipboard-capturas-fetch.md) |
| `serp lock [--print]` | Super+L (via `scripts/lock.sh`) e xss-lock | [14](14-tela-de-bloqueio.md) |

`serp net` com argumento diferente de `wifi`/`bt` falha com `use: serp net wifi | bt`.

### 4.4 Áudio, brilho de sessão e energia

| Comando | Função |
|---|---|
| `serp audio toggle \| up [N] \| down [N] \| status \| watch [--json]` | Volume via `wpctl`/`pactl`. `--json` é o formato consumido pela barra. |
| `serp audio panel` | Painel de áudio. |
| `serp audio eq on \| off \| toggle \| status \| preset X \| set N dB …` | Equalizador de 10 bandas (resto da linha vai para `eq::run_cmd`). |
| `serp mode auto \| estiloso \| rapido \| bateria \| apresentacao \| menu \| cycle \| status` | Perfil de desempenho (padrão do argumento: `menu`; Super+Ctrl+P). `sync` também é aceito internamente (reaplica o perfil efetivo). |
| `serp dnd on \| off \| toggle \| status` | Não incomodar (dunst). |
| `serp caffeine on \| off \| toggle \| status` | Impede bloqueio, apagar a tela e suspensão. |
| `serp notif history` | Histórico do dunst em rofi (Enter mostra de novo, Alt+Del apaga). |
| `serp battery watch` | *(automático)* vigia a bateria; iniciado pelo `apply` se `battery.warn`. |
| `serp night status \| toggle \| auto \| start \| stop \| preview [SEGS] [--temp K] [--brightness %]` | Modo noturno (redshift). `preview` mostra o filtro por `SEGS` (padrão 6). |

```bash
serp audio up 5
serp audio eq preset bass        # presets em eq::PRESETS: flat bass vocal night vshape
serp night preview 10 --temp 3000
serp mode bateria
```

### 4.5 Monitores e workspaces

| Comando | Função |
|---|---|
| `serp display list` | Saídas detectadas (xrandr) e a configuração salva em `[[monitors]]`. |
| `serp display apply [--dry-run]` | Valida o plano contra as saídas reais (modo e taxa anunciados por cada uma, relações sem ciclos/autorreferência, saída com modos), aplica, **reconsulta** e confere posição/tamanho; se o xrandr recusar ou o resultado não bater, devolve as telas ao estado anterior e sai com erro. `--dry-run` e `SERP_DISPLAY_DRY=1` só imprimem o comando: não chamam o xrandr nem travam. |
| `serp display mirror \| extend \| external \| internal` | Presets de layout; aplicam e só **depois** de o xrandr aceitar gravam em `[[monitors]]`. Recusa ou sem saída conectada: erro e `settings.toml` intacto. |
| `serp display only <SAÍDA>` | Só a saída indicada, que precisa estar **conectada** (senão erro lista as disponíveis antes de qualquer gravação). |
| `serp display set <SAÍDA> <campo> <valor>` | Campos: `enabled primary mode rate scale rotate position`. Trabalha numa cópia: aplica e confere **antes** de gravar. Ex.: `serp display set HDMI-A-0 scale 150`. |
| `serp display confirm-watch <token>` | *(oculto, interno)* vigia de confirmação da TUI: no prazo, devolve as telas do snapshot se o token ainda for o atual. |
| `serp display menu` | Menu rápido em rofi (Super+Shift+P). |
| `serp display watch` / `boot` | *(automático)* vigia hotplug / aplica no login. |
| `serp ws goto <1-10> \| next \| prev [--move] [--drop-late]` | Troca de workspace com animação. `--move` leva a janela em foco; `--drop-late` descarta o excesso da roda do mouse. Só é usado nos atalhos se o deslize estiver ligado (veja `render_sxhkdrc`). |

### 4.6 Ferramentas de desenvolvimento, informação e outros

| Comando | Função |
|---|---|
| `serp dev bar` | JSON do estado dos módulos de dev (consumido pela barra). |
| `serp dev menu git \| containers \| ports \| vpn \| disks \| resources` | Abre o menu correspondente (atalhos Super+Ctrl+G/D/O/V/U/M). |
| `serp fetch [--once] [--seconds N] [--fps N] [--no-icons] [--logo-only] [--logo L] [--style E]` | Info do sistema com um logo girando. `--logo`: `nori` (padrão, a iguana) \| `arch` \| `linux` \| caminho de uma imagem; `--style`: `auto`/`ascii` (a Nori e imagens suas em letras e algarismos, girando como moeda) \| `cores` (blocos coloridos, 24 bits) \| `letras` (nuvem 3D). `--once` imprime um quadro (para `.zshrc`). Padrões: `--seconds 0` (até uma tecla), `--fps 15` (~1 % de um núcleo). `NORI_DEMO=1` troca `usuário@host` por `nori@desktop`. Veja [16 §2.5.1](16-wallpaper-clipboard-capturas-fetch.md). |
| `serp sound play EVENTO\|ARQUIVO` · `list` · `set EVENTO ARQUIVO\|off` · `add ARQUIVO [NOME]` · `remove NOME` · `on` · `off` · `notify …` | Sons de eventos (`notify` é chamado pelo dunst). Veja [21](21-sons.md). |
| `serp tmux install \| restore \| status \| reload \| shell \| overview` | Integração com o tmux: instala um bloco no fim do `tmux.conf` (com backup), restaura, sessão por terminal e a visão geral (`Super+Alt+Tab`). Veja [19](19-tmux.md). |
| `serp defaults` | Imprime **todas** as configurações com os valores padrão (a base do `settings.example.toml`, conferido por um teste). |
| `serp calc eval <expressão…>` | Avalia uma conta (`serp calc eval 2*(3+4)`). |
| `serp calc rofi` | *(interno)* modo script do rofi. |
| `serp clip daemon \| pick \| list \| clear \| copy <N> \| stats` | Histórico do clipboard. `copy 1` recopia o item mais recente. |
| `serp weather` | Imprime o JSON do widget de clima. |

### 4.7 Subcomandos internos (ocultos ou só para scripts)

| Comando | Quem chama |
|---|---|
| `serp launch <modo> [arg]` (`hide`) | rofi (modos `win ssh emoji files web`). |
| `serp barfs` (`hide`) | `apply` (esconde a barra com tela cheia). |
| `serp wall-fade <antigo> <novo> [ms]` (`hide`) | dissolução entre wallpapers. |
| `serp lock-pam` (`hide`) | tela de bloqueio (confere a senha por PAM; lê do stdin). |
| `serp lock-demo [--seconds S] [--typed N] [--mood sleep\|angry]` (`hide`) | só para ver/testar a tela de bloqueio; **não** captura teclado nem autentica. |
| `serp menu-tag` | daemon do picom v13 (menus de contexto). |

## 5. Arquivos, estado e cache

### 5.1 Como `paths.rs` decide a raiz do projeto

```rust
pub fn root() -> PathBuf {
    if let Ok(d) = std::env::var("SERP_DIR") { return PathBuf::from(d); }
    dirs::home_dir().unwrap_or_default().join(".config/bspwm-serp")
}
```

Ordem de decisão: **1)** variável `SERP_DIR`, se definida; **2)** `~/.config/bspwm-serp`. O `serp` **não** procura a raiz a partir do local do binário nem do diretório atual. O instalador (`install.sh`) garante que `~/.config/bspwm-serp` aponte para o repositório (cria um link simbólico se o clone estiver em outro lugar).

| Função em `paths.rs` | Caminho |
|---|---|
| `root()` | `$SERP_DIR` ou `~/.config/bspwm-serp` |
| `settings_file()` | `<raiz>/settings.toml` |
| `state_dir()` | `~/.local/state/bspwm-serp` (**não** muda com `SERP_DIR`) |
| `cache_dir()` | `~/.cache/bspwm-serp` (**não** muda com `SERP_DIR`) |
| `wallpaper_state()` | `<state_dir>/wallpaper` |
| `expand("~/x")` | expande o `~/` inicial |
| `magick()` | `magick` (ImageMagick 7) ou `convert` (v6), detectado uma vez |

Uso prático: testar sem tocar na instalação real.

```bash
SERP_DIR=/tmp/nori-teste serp get bar.opacity    # arquivo inexistente -> valores padrão
SERP_DIR=/tmp/nori-teste SERP_NO_RELOAD=1 serp apply
```

> Atenção: com `SERP_DIR` diferente, `apply` grava `picom/`, `eww/`, `generated/` etc. dentro dessa pasta, mas estado e cache continuam em `~/.local/state` e `~/.cache`.

### 5.2 Arquivos tocados pelo CLI

| Arquivo | Quem escreve |
|---|---|
| `<raiz>/settings.toml` | `set`, `theme`, `preset load`, `keys`, `motion`, `display`, `backup restore`, `import`, TUI |
| `<raiz>/backups/settings-<ts>.toml` | `Settings::save` (até 40) |
| `<raiz>/presets/*.toml` | `preset save` / primeira chamada de `preset list` (embutidos) |
| `<raiz>/hooks/` | você; lido por `hooks` |
| arquivos gerados (`picom/picom.conf`, `eww/*`, `rofi/*.rasi`, `dunst/dunstrc`, `sxhkd/sxhkdrc`, `generated/*`) | `apply` |
| `~/.cache/bspwm-serp/serp.log`, `net.log` … | diversos (veja [17-referencia-de-arquivos.md](17-referencia-de-arquivos.md)) |

## 6. Variáveis de ambiente

Encontradas por `grep` no código e nos scripts:

| Variável | Efeito |
|---|---|
| `SERP_DIR` | Raiz do projeto (`paths::root`); também repassada aos ganchos. |
| `SERP_NO_RELOAD` | Se definida, `apply` não recarrega nada e `serp mode` não recarrega. |
| `SERP_NO_THEMES` | Pula `themes::install` (nvim, VS Code, Qt, GTK) no `apply`. |
| `SERP_PICOM_FLAVOR`, `SERP_PICOM_BIN` | Forçam a detecção do picom (`picomx.rs`). |
| `SERP_DISPLAY_DRY` | Modo seco do módulo `display`. |
| `SERP_BARFS_DEBUG`, `SERP_SWITCHER_DEBUG`, `SERP_WS_DEBUG`, `SERP_SHOT_DEBUG` | Depuração dos respectivos módulos/scripts. |
| `SERP_VIDWALL_MPV_ARGS` | Argumentos extras do mpv no wallpaper de vídeo. |
| `SERP_REC_BACKEND` | Backend da gravação de tela. |
| `SERP_PAM_SERVICE`, `SERP_PAM_CHILD` | Serviço PAM / modo filho da tela de bloqueio. |
| `SERP_TERM_W`, `SERP_TERM_H` | Tamanho do terminal flutuante (`settings-term.sh`). |
| `SERP_EVENT`, `SERP_PRIMARY`, `SERP_WALLPAPER` | **Dentro dos ganchos**: nome do evento e dados extras. |

## 7. Solução de problemas

| Sintoma | Causa | O que fazer |
|---|---|---|
| `Error: parse de …/settings.toml` ao rodar qualquer comando | TOML inválido | `serp safe-boot` ou `serp backup restore 1` (esses funcionam com o arquivo quebrado). |
| `valor inválido 'x' — use: a, b, c` | `set` em campo `Choice` | Use um dos valores listados (ou veja a tabela em [03](03-configuracao.md)). |
| `bar.width deve estar entre 28 e 96` | fora da faixa do schema | Ajuste o valor. |
| `campo desconhecido: x.y` | caminho inexistente | `serp get <seção>` para ver as chaves da seção (JSON). |
| `serp apply` imprime "0 arquivo(s) alterado(s)" e nada muda na tela | nada mudou nos arquivos gerados, ou não há sessão bspwm, ou `SERP_NO_RELOAD` está definida | Confira `pgrep -x bspwm` e `echo $SERP_NO_RELOAD`. |
| `nori: command not found` | `~/.local/bin` fora do `PATH` | Acrescente `export PATH="$HOME/.local/bin:$PATH"` (o instalador avisa). |
| `serp net` abre e fecha na hora | o mesmo comando faz *toggle*; um segundo clique fecha | Veja `~/.cache/bspwm-serp/net.log`. |
| Comando funciona no terminal mas não pelo atalho | sxhkd usa caminho absoluto `~/.config/bspwm-serp/bin/serp` | Confira se `bin/serp` existe e é executável (`serp doctor`). |

## 8. Testes e desenvolvimento

- Compilar: `cd serp && cargo build --release`; testar: `cargo test --release` (veja [04-desenvolvimento.md](04-desenvolvimento.md)).
- Para adicionar um subcomando siga a receita "Adicionar um subcomando" em [04-desenvolvimento.md](04-desenvolvimento.md#receita-b--adicionar-um-subcomando).
- Ao testar comandos que alteram o sistema, use `SERP_DIR` apontando para uma pasta descartável e `SERP_NO_RELOAD=1`.

## Veja também

- [01-arquitetura.md](01-arquitetura.md) — visão geral do projeto
- [02b-serp-tui.md](02b-serp-tui.md) — o configurador interativo
- [03-configuracao.md](03-configuracao.md) — referência do `settings.toml`
- [04-desenvolvimento.md](04-desenvolvimento.md) — guia do desenvolvedor
- [05-instalacao.md](05-instalacao.md) — instalação e dependências
- [17-referencia-de-arquivos.md](17-referencia-de-arquivos.md) · [18-solucao-de-problemas.md](18-solucao-de-problemas.md)


## Adendos desta versão

- **`serp import ARQUIVO`** é transacional: lista o pacote (só arquivos comuns e pastas; recusa links, caminhos fora do formato, excesso de entradas ou de tamanho), extrai para uma pasta temporária privada, valida `settings.toml` (interpretação, faixas do esquema por campo e renderização das saídas) e os presets, e só então publica (cópia temporária + `rename`, com reversão do conjunto). **Hooks do pacote não ficam ativos**: vão para `hooks-importados/` sem permissão de execução; revise e mova para `hooks/`. Qualquer rejeição deixa tudo como estava.
- **`serp apply --generate-only`** gera os arquivos **só dentro da raiz** (`SERP_DIR`): não recarrega nada, não grava temas em Neovim/VS Code/Qt/GTK, não roda hooks e usa `<raiz>/.generate-only/` no lugar de `~/.cache` e `~/.local/state`. Já o `--no-reload` apenas não recarrega processos (os temas dos aplicativos ainda são gravados).
- **`serp clip pause [MIN]` / `resume` / `status`**: modo privado do histórico (o que for copiado durante a pausa é descartado, não só escondido).
- **`serp display consolidate`**: move janelas e workspaces de monitores que o X já desligou para o monitor principal.
- **`display.panel_monitor`** (`primary` | `pointer` | `focused`): em que monitor abre a central de controle. A janela cabe na área útil (descontada a barra) e, se o conteúdo for maior, **apps e notificações rolam** (roda do mouse, ↑↓/jk, PgUp/PgDn, Home/End); energia, rede, volume e brilho ficam sempre visíveis.
- **`[keyboard]`** (aba Teclado): layout/modelo/variante aplicados no login; `manage = false` não mexe no teclado.
- **Monitores novos (autoconfiguração)**: o vigia (`display.hotplug`, consulta a cada 2 s) trata como **novo** o monitor que acabou de aparecer e que não tem configuração **ou** cuja configuração salva o deixa desligado (sobra de uma desconexão/teste); a política `display.on_connect` (`extend` | `mirror` | `nothing`) liga só ele, sem mexer na escala, rotação e posição dos demais, e avisa por notificação. Se a configuração salva já o deixa **ligado**, ela vale. `nothing` desliga a autoconfiguração. **`serp display auto`** faz o mesmo agora, para os monitores conectados que estão apagados.
