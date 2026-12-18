# Guia do desenvolvedor

> Como compilar, testar e estender o Nori: estrutura do crate `serp`, convenções do projeto e receitas passo a passo (nova configuração, subcomando, atalho, painel gráfico, preset, distribuição no instalador).

**Índice**

1. [Visão geral](#1-visão-geral)
2. [Pré-requisitos, build e testes](#2-pré-requisitos-build-e-testes)
3. [Estrutura do crate](#3-estrutura-do-crate)
4. [Convenções do projeto](#4-convenções-do-projeto)
5. [Receitas](#5-receitas)
   - [A — adicionar uma configuração nova](#receita-a--adicionar-uma-configuração-nova)
   - [B — adicionar um subcomando](#receita-b--adicionar-um-subcomando)
   - [C — adicionar um atalho](#receita-c--adicionar-um-atalho)
   - [D — criar um painel gráfico novo](#receita-d--criar-um-painel-gráfico-novo)
   - [E — adicionar um preset](#receita-e--adicionar-um-preset)
   - [F — adicionar uma distribuição ao install.sh](#receita-f--adicionar-uma-distribuição-ao-installsh)
6. [Depuração](#6-depuração)
7. [Solução de problemas](#7-solução-de-problemas)
8. [Veja também](#veja-também)

---

## 1. Visão geral

O Nori é um *rice* de bspwm cujo "cérebro" é um único binário Rust, o **`serp`** (`serp/` no repositório). Quase tudo que se estende passa por ele:

```text
repo (=~/.config/bspwm-serp)
├── serp/                 crate Rust (Cargo.toml, src/, templates/, data/)
│   ├── src/              ~55 módulos (um por assunto)
│   ├── templates/        modelos *.tpl dos arquivos gerados + presets/*.toml
│   └── data/emoji.tsv    dados do modo emoji do launcher
├── scripts/  eww/scripts/   shell do dia a dia (+ scripts/shot_overlay.py)
├── bspwm/bspwmrc         inicialização da sessão
├── install.sh            instalador (dependências, build, links)
├── settings.toml         SUA configuração (ignorada pelo git)
└── generated/ picom/ eww/eww.yuck … arquivos GERADOS (não edite)
```

Regra de ouro: **o `serp` é dono de todas as configurações e gera todos os arquivos**. Para mudar o comportamento de picom, dunst, rofi, eww ou sxhkd, edite o *template* (`serp/templates/`) ou o gerador (`render.rs`, `keybinds.rs`…), nunca o arquivo gerado.

## 2. Pré-requisitos, build e testes

### 2.1 Pré-requisitos

| Item | Detalhe (fonte) |
|---|---|
| Rust ≥ 1.90 | `edition = "2024"` em `serp/Cargo.toml`; `MIN_RUST="1.90"` em `install.sh` |
| Bibliotecas de desenvolvimento | cairo, pango (+ pangocairo), libxkbcommon, PAM (cabeçalhos `security/pam_appl.h`), fontconfig; `pkg-config` |
| Dependências do crate | `x11rb` (feature `randr`), `cairo-rs`, `pango`, `pangocairo`, `xkbcommon`, `libc`, `anyhow`, `clap` (derive), `dirs`, `image`, `ratatui`, `ratatui-image`, `serde`, `serde_json`, `toml`, `ureq` |
| Para rodar de verdade | uma sessão X11 com bspwm; para testes de lógica pura, nada disso |

Pacotes por distribuição (listas `LIBS_arch`, `LIBS_debian`, `LIBS_fedora` do `install.sh`):

```bash
./install.sh --deps                       # tudo (Arch, Debian/Ubuntu, Fedora)
./install.sh --component nucleo --deps    # só o núcleo
./install.sh --check                      # só confere, não altera nada
```

Equivalentes mínimos para compilar: Arch `rust cairo pango libxkbcommon pam fontconfig base-devel`; Debian/Ubuntu `build-essential pkg-config libcairo2-dev libpango1.0-dev libxkbcommon-dev libpam0g-dev libfontconfig-dev`; Fedora `gcc pkgconf-pkg-config cairo-devel pango-devel libxkbcommon-devel pam-devel fontconfig-devel`. Detalhes em [05-instalacao.md](05-instalacao.md).

### 2.2 Build

```bash
cd ~/.config/bspwm-serp/serp
cargo build --release            # gera serp/target/release/serp
```

`bin/serp` é um link simbólico para `serp/target/release/serp` (criado por `install.sh`, função `do_build`); os atalhos, o `bspwmrc` e a barra chamam `~/.config/bspwm-serp/bin/serp` por **caminho absoluto**. Por isso, depois de recompilar, a nova versão já vale para os próximos comandos. Processos de longa duração (daemons do clipboard, bateria, schedule, barfs…) continuam com o binário antigo até serem reiniciados (`serp apply` reinicia os que ele controla; veja `apply.rs`).

Para reinstalar sem recompilar: `./install.sh --no-build`.

### 2.3 Testes

```bash
cd serp && cargo test --release
```

Atualmente (`cargo test --release -- --list`) são cerca de **206 testes unitários**, dentro dos módulos (`#[cfg(test)]`), mais os **testes de integração** em `tests/*.sh` (tabela abaixo), que rodam em HOME temporário e, quando precisam de tela, num Xvnc privado. Módulos com testes unitários (contagem aproximada de `#[test]`; os números exatos mudam a cada versão, rode `cargo test --release -- --list`):

| Área | Módulos (nº de testes) |
|---|---|
| Animação / picom | `motion` (21), `picomx` (1), `menutag` (1), `ws` (3), `wallfx` (2), `vidwall` (3) |
| Configuração | `config` (2), `backup` (1), `hooks` (1), `icons` (3), `palette` (2), `themes` (8) |
| Painéis | `controlcenter` (5), `mediapanel` (4), `audiopanel` (4), `netpick` (2), `powerpanel` (4), `overview` (2), `switcher` (2), `clippick` (1) |
| Sistema | `audio` (5), `eq` (3), `perf` (3), `schedule` (4), `night` (5), `battery` (5), `display` (6), `devtools` (7), `notif` (3), `clip` (4), `doctor` (1) |
| Launcher / utilitários | `launch` (5), `calc` (6), `fetch` (10) |
| Tela de bloqueio | `lock` (6), `lockui/mod` (7), `lockui/mascot` (7), `lockui/pam` (4) |

Rodar um módulo ou um teste: `cargo test --release motion::`, `cargo test --release redes_wifi`. Os testes seguem a regra de **extrair a lógica em funções puras** (ex.: `netpick::parse_wifi`, `perf::overlay`, `perf::effective_name`) para poderem ser testados sem X11 nem comandos externos.

### 2.4 Teste manual seguro

```bash
export SERP_DIR=/tmp/nori-teste SERP_NO_RELOAD=1   # raiz descartável, sem recarregar nada
mkdir -p $SERP_DIR && ./target/release/serp apply  # gera tudo na pasta de teste
./target/release/serp get bar.width
```

Lembre: estado e cache (`~/.local/state/bspwm-serp`, `~/.cache/bspwm-serp`) **não** seguem o `SERP_DIR` (`paths.rs`).

## 3. Estrutura do crate

`serp/src/main.rs` declara todos os módulos. Agrupados por responsabilidade:

| Grupo | Módulos | Papel |
|---|---|---|
| **Entrada** | `main.rs` | clap (`Cmd` + subenums) e `match` de despacho |
| **Configuração** | `config.rs`, `schema.rs`, `paths.rs`, `presets.rs`, `backup.rs`, `hooks.rs`, `keybinds.rs`, `lists.rs` | structs/padrões, rótulos e faixas, caminhos, presets, backups, ganchos, atalhos, autostart/regras |
| **Geração** | `apply.rs`, `render.rs`, `palette.rs`, `themes.rs`, `picomx.rs`, `motion.rs`, `icons.rs`, `icon_catalog.rs`, `fonts.rs` | variáveis → templates → arquivos; paleta (matugen/temas); picom (oficial × ftlabs); animações; ícones |
| **TUI** | `tui.rs`, `preview.rs` (prévias de fonte/wallpaper em thread de fundo), `mock.rs` (desktop em miniatura) | configurador interativo ([02b-serp-tui.md](02b-serp-tui.md)) |
| **Painéis X11 (cairo)** | `controlcenter.rs`, `mediapanel.rs`, `audiopanel.rs`, `netpick.rs`, `powerpanel.rs`, `overview.rs`, `switcher.rs`, `picker.rs`, `clippick.rs`, `lockui/` | janelas próprias (x11rb + cairo/pango + xkbcommon) |
| **Sessão e sistema** | `ws.rs`, `display.rs`, `night.rs`, `perf.rs`, `schedule.rs`, `notif.rs`, `battery.rs`, `barfs.rs`, `menutag.rs`, `audio.rs`, `eq.rs`, `clip.rs`, `lock.rs` | utilitários e daemons |
| **Mídia/visual** | `wallfx.rs`, `vidwall.rs`, `logo_mask.rs`, `fetch.rs`, `weather.rs`, `devtools.rs`, `calc.rs`, `launch.rs` | wallpaper, vídeo, fetch, clima, módulos de dev, calculadora, modos do launcher |
| **Diagnóstico** | `doctor.rs` | `doctor`, `safe-boot`, `export`/`import`, `doctor --perf` |

Fluxo de dados central (detalhado em [03-configuracao.md](03-configuracao.md#3-como-funciona-por-dentro)):

```text
settings.toml → Settings (config.rs) → [perf/schedule overlay] → palette → render::vars → templates → arquivos
                                                       └→ keybinds::render_sxhkdrc, lists::render_*, night::render_conf
```

## 4. Convenções do projeto

- **Idioma**: tudo em português do Brasil — mensagens ao usuário (`println!`, `bail!`, notificações), rótulos e ajudas do `schema.rs`, comentários, docs e *commits*. Identificadores de código (funções, structs, campos) ficam em inglês; chaves do `settings.toml` são em inglês (`bar.opacity`), mas **valores de presets** podem ser em português (`ilhas`, `suave`, `rapido`).
- **Mensagens de erro**: use `anyhow` (`bail!`, `.context("…")`) com texto que diga **o que fazer** (ex.: `use: serp net wifi | bt (recebi 'x')`). O `main` devolve `Result` e o erro sai na `stderr`.
- **Sem Python**, exceto `scripts/shot_overlay.py` (overlay de captura, GTK3 + cairo; `serp doctor` o verifica). Todo o resto é Rust ou shell (`bash`/`sh`).
- **Geração, não edição**: arquivos gerados começam com `# GERADO pelo serp` (veja `render_sxhkdrc`). Não os edite nem os versione (`.gitignore` ignora `generated/`).
- **Caminhos absolutos**: scripts e atalhos chamam `~/.config/bspwm-serp/bin/serp`; não dependem de `PATH`.
- **Processos**: nunca mexa em processos fora de uma sessão bspwm; respeite `SERP_NO_RELOAD` (padrão de `apply.rs`).
- **Sem bloquear a UI**: painéis fazem E/S (`nmcli`, `bluetoothctl`…) em threads e comunicam por `mpsc` (ver `netpick.rs`).
- **Privacidade**: o histórico do clipboard fica em modo 600; a tela de bloqueio nunca mostra o conteúdo das notificações, só a contagem.
- **Commits**: uma linha em português, em minúsculas, no formato `área: o que mudou` — ex.: `install.sh: --components e --component NOME (instala só o que um componente precisa)`, `menu de energia: painel com a Nori no estilo da central…`, `serp: aba Painel de mídia (largura e altura)…` (veja `git log`). Um assunto por commit; o código gerado, `settings.toml` e `backups/` nunca entram.
- **Teste o que for lógica**: nova função pura → teste no mesmo arquivo em `#[cfg(test)] mod tests`.

## 5. Receitas

### Receita A — adicionar uma configuração nova

Exemplo: `bar.pulse` (bool, padrão `false`) que liga uma classe CSS na barra. Passos:

1. **Struct e padrão** — `serp/src/config.rs`: acrescente o campo à struct (`pub struct Bar { … pub pulse: bool, … }`) **e** ao `impl Default for Bar` (`pulse: false`). Como a struct tem `#[serde(default)]`, arquivos antigos continuam válidos. Se for um preset-dependente, ajuste também `Bar::with_preset` (e `matches_preset` já compara tudo).
2. **Schema (TUI e `serp set`)** — `serp/src/schema.rs`, na `Section` certa de `SECTIONS`:
   ```rust
   f!("bar.pulse", "Pulsar", Bool, "", "Anima a barra ao receber notificação"),
   // com dependência:            , ("bar.enabled", "true")),
   // inteiro:  Int { min: 0, max: 100, step: 5 }   escolha: Choice(&["a", "b"])
   ```
   Tipos disponíveis: enum `Kind` (`Bool`, `Int`, `Choice`, `Text`, `Font`, `MonoFont`, `Theme`, `IconTheme`, `Program`, `CursorTheme`, `Icon`, `Time`, `Bezier`, …). Sem `Field`, a opção funciona no arquivo e em `serp get/set` (só sem validação), mas **não aparece na TUI** (caso de `screenshot.freeze`).
3. **Variável de template** — `serp/src/render.rs`, função `vars()`: `put("bar_pulse", b(s.bar.pulse));` (helpers `b()` para bool, `dec()` para 0–1, `alpha()` para hex).
4. **Template** — use `{{bar_pulse}}` no modelo certo de `serp/templates/` (`eww.yuck.tpl`, `vars.scss.tpl`, `picom.conf.tpl`, `dunstrc.tpl`, `launcher.rasi.tpl`…). `render::fill` **falha** se o template citar uma chave que `vars()` não definiu (nada é gravado).
5. **Recarregar** — se o arquivo gerado novo precisa de reload específico, ajuste `apply::run_with` (os `touched("…")`). Para eww/picom/dunst/sxhkd já existe.
6. **Exemplo e docs** — acrescente a chave em `settings.example.toml` (hoje desatualizado) e na tabela de [03-configuracao.md](03-configuracao.md).
7. **Verifique**:
   ```bash
   cd serp && cargo build --release && cargo test --release
   serp get bar.pulse            # padrão
   serp set bar.pulse true       # grava e aplica
   grep -n pulse ~/.config/bspwm-serp/eww/eww.yuck   # saiu no arquivo gerado?
   ```

Se a opção também pertence a **presets de visual**, ela já é carregada porque `presets::merge` copia seções inteiras (`bar`, `launcher`…). Se for uma seção **nova** de `Settings`, inclua-a em `presets::merge` apenas se for "visual".

### Receita B — adicionar um subcomando

1. **Defina o comando** em `serp/src/main.rs`:
   - variante em `enum Cmd` com doc-comment `///` em português (vira a ajuda): `Foo { #[arg(long)] rapido: bool },`
   - se tiver subcomandos, crie `enum FooCmd` com `#[derive(Subcommand)]`;
   - ocultar de `--help`: `#[command(hide = true)]`.
2. **Escreva o módulo**: `serp/src/foo.rs` com `pub fn run(...) -> anyhow::Result<()>`, e declare `mod foo;` no topo do `main.rs` (ordem alfabética aproximada).
3. **Despache** no `match cli.cmd`: `Some(Cmd::Foo { rapido }) => foo::run(&s, rapido)?,`.
4. **Resiliência**: se o comando precisa funcionar com `settings.toml` quebrado, acrescente-o a `tolerant = matches!(…)` em `main()`.
5. **Se muda configuração**: `s.set(…)`/atribuição + `s.save()?` + `apply_and_report(&s, true)?` (padrão dos demais).
6. **Atalho/botão**: veja as receitas C e D; para a barra, chame `~/.config/bspwm-serp/bin/serp foo` (em `eww.yuck.tpl`, `setsid -f` para janelas).
7. **Teste e documente**: `cargo test --release`; `serp foo --help`; acrescente a [02-serp-cli.md](02-serp-cli.md).

Mensagem de uso coerente: erros de argumento devem usar `bail!("use: serp foo a | b (recebi '{x}')")` como `serp net`.

### Receita C — adicionar um atalho

1. **Registre em `BINDS`** (`serp/src/keybinds.rs`):
   ```rust
   b!("meu_painel", "Programas", "Abre o meu painel", "super + shift + m", "~/.config/bspwm-serp/bin/serp foo"),
   ```
   Campos: `id` único (usado em `[keybinds]` e `serp keys`), `group` (agrupa no `sxhkdrc` e na TUI: `Programas`, `Janelas`, `Workspaces`, `Sessão`, `Dev`, `Mídia`), descrição, combinação padrão (sintaxe sxhkd) e comando (`{terminal}`, `{files}`, `{browser}` são substituídos).
2. **Evite conflitos**: `serp keys list` mostra os existentes; `keybinds::conflicts` só avisa.
3. **Padrões `{a,b}`**: use no `key` e no `cmd` o mesmo número de alternativas; atalhos com `{` só permitem trocar o modificador (`is_pattern`).
4. **Gere**: `serp apply` reescreve `sxhkd/sxhkdrc` e manda `SIGUSR1` ao sxhkd (ou Super+Shift+R).
5. **Documente** o atalho no manual do componente.

O usuário pode sobrescrever qualquer atalho sem mexer no código: `serp keys set meu_painel "super + m"`.

### Receita D — criar um painel gráfico novo

O exemplo mais enxuto é **`serp/src/netpick.rs`** (≈800 linhas, com Wi-Fi e Bluetooth). Anatomia (confira lendo o arquivo):

```text
netpick::run(kind)                       ← ponto de entrada (main.rs: `serp net wifi|bt`)
 ├─ pid_file()  em $XDG_RUNTIME_DIR/serp-net-*.pid   → "toggle": 2ª chamada fecha o painel aberto
 ├─ log()       em ~/.cache/bspwm-serp/net.log        → registra por que fechou (rotaciona > 32 KB)
 └─ run_inner()
     ├─ RustConnection::connect(None)      conexão X11 (x11rb)
     ├─ randr_get_monitors                 acha o monitor principal
     ├─ posição perto da barra             usa s.bar.position/width/margin
     ├─ create_window(override_redirect)   janela sem decoração; WM_CLASS "serp-net"
     ├─ grab_keyboard (até 100 tentativas) + grab_pointer
     ├─ xkbcommon (kb_names → Keymap → State)   teclado correto, layouts, teclas mortas
     ├─ thread de leitura periódica (2,5 s)  ──mpsc::channel<Ev>──┐
     ├─ thread de ações (nmcli/bluetoothctl) ───────────────────────┤
     └─ laço principal (10 ms): eventos X11 + try_recv(Ev) → draw() → present()
```

Passos para um painel `foo`:

1. **Módulo**: copie o esqueleto de `netpick.rs` para `serp/src/foo.rs`. Reaproveite os utilitários de `crate::lockui` (`Rgb`, `Anchor`, `text_at`, `rrect`, `strftime`, `kb_names`; são `pub(crate)` em `lockui/mod.rs`).
2. **Constantes de layout** no topo (`W`, `PAD`, `HEAD_H`, `ROW_H`…), cores via `palette::resolve(s)` → `Pal { bg, surface, text, primary… }` com valores de reserva (`rgb(&pal_map, "bg", "#181825")`) para nunca falhar sem paleta.
3. **Estado** `struct App` com `dirty: bool` (só redesenha quando preciso), `hover`, `sel`, `scroll`, canal `rx: Receiver<Ev>`.
4. **E/S fora da UI**: comandos externos em `std::thread::spawn`, resultados por `Sender<Ev>`. A janela nunca trava (princípio declarado no cabeçalho de `netpick.rs`).
5. **Entrada**: `key()` com `xkbcommon::xkb::keysyms` (Esc fecha; setas, Enter…); mouse: `Event::ButtonPress` (1 = clique, 4/5 = roda), fechar ao clicar fora; `MotionNotify` limitado a ~16 ms.
6. **Toggle e pid**: mantenha o padrão `pid_file` + checagem de `/proc/<pid>/comm` e `cmdline` antes de `SIGTERM`, para o mesmo clique abrir e fechar.
7. **Registrar o comando** (Receita B): `mod foo;`, variante em `Cmd`, despacho no `match`.
8. **Ligar à interface**: botão na barra (`serp/templates/eww.yuck.tpl`, `:onclick "setsid -f $HOME/.config/bspwm-serp/bin/serp foo"`, como nas linhas de `serp net wifi`) e/ou atalho (Receita C).
9. **Regras do picom** (sombra/blur/animação da janela): o `netpick.rs` define `WM_CLASS` `serp-net` mas, no estado atual, **nenhum template ou módulo cita essa classe** (`grep -rn serp-net serp/templates serp/src` só acha o próprio `netpick.rs`). Se o seu painel precisar de regra própria no picom, acrescente-a em `serp/templates/picom.conf.tpl` ou em `motion.rs` (regras de animação) e confira o resultado em `picom/picom.conf` após o `apply`.
10. **Testes**: extraia parsers e cálculos de layout em funções puras e teste-os (`netpick::parse_wifi`, `parse_bt_info`).
11. **Dimensões configuráveis**: se o tamanho deve ser ajustável, siga o painel de mídia: `media.width/height` em `config.rs::MediaPanel` + `schema.rs` (aba *Painel de mídia*).

Limitações conhecidas do padrão: a janela é `override_redirect` e captura teclado e ponteiro (não há integração com o WM); em multi-monitor usa o monitor **principal** do RandR.

### Receita E — adicionar um preset

**Preset de visual** (`serp preset`):

1. Crie `serp/templates/presets/meu-preset.toml` com um comentário na 1ª linha (é a descrição) e **só os campos que diferem do padrão**, nas seções que `presets::merge` aceita (`appearance`, `bar`, `launcher`, `fonts`, `icons`, `canvas`, `motion`, `theme.{matugen,static_theme,mode,scheme,prefer}`, `terminal.{opacity,blur,padding}`):
   ```toml
   # Meu preset: barra no topo, Nord, sem blur.
   [appearance]
   blur = false

   [bar]
   position = "top"

   [theme]
   matugen = false
   static_theme = "nord"
   ```
2. Registre em `presets::BUILTIN` (`serp/src/presets.rs`): `("meu-preset", include_str!("../templates/presets/meu-preset.toml")),` — a ordem da lista é a ordem de exibição. O nome deve passar em `valid_name` (letras, números, `-`, `_`, até 40).
3. Recompile. Na primeira `serp preset list` o arquivo é copiado para `<raiz>/presets/` **apenas se ainda não existir** (se você já tem um arquivo com o mesmo nome, ele prevalece).
4. Teste: `serp preset load meu-preset`.

Para o usuário final, basta `serp preset save nome` (sem recompilar).

**Estilo pronto de barra/launcher/notificações**: acrescente o nome em `BAR_PRESETS`/`LAUNCHER_PRESETS`/`NOTIF_PRESETS` e uma linha no `match` de `with_preset` (`config.rs`); o teste `presets_trocam_o_visual_e_preservam_o_resto` (e o da barra/notificações) percorre as constantes e valida `matches_preset`.

**Preset de movimento**: nome em `MOTION_PRESETS` + ramo em `Motion::from_preset`.

### Receita F — adicionar uma distribuição ao `install.sh`

O instalador trabalha com **famílias** (`arch`, `debian`, `fedora`, `unknown`). Para uma nova (ex.: `opensuse`):

1. **Detecção** — `detect_family()`: acrescente o ID/`ID_LIKE` ao `case` (ex.: `*" opensuse "*|*" suse "*) FAMILY=opensuse ;;`). `NORI_OS_RELEASE=arquivo` permite testar com um `os-release` falso.
2. **Tabela de pacotes** — `DEPS_TABLE` tem o formato `comando|obrigatório|arch|debian|fedora` (`"-"` = não há no repositório → o instalador compila/avisa). Acrescente a nova coluna em **todas** as linhas e leia-a em `pkg_of()` (`read -r c r a d f z` + `opensuse) echo "$z"`).
3. **Bibliotecas de compilação** — crie `LIBS_opensuse=(…)` (e `EWW_LIBS_opensuse` para compilar o eww) ao lado de `LIBS_debian`/`LIBS_fedora`.
4. **Instalação** — nos três lugares com `case "$FAMILY"`: `install_component_deps()` (`--component … --deps`), `install_deps()` e, se aplicável, `symbols_font()`/`install_rust` (`[ "$FAMILY" != arch ]` já cobre as demais). Use o gerenciador da distro (`zypper install -y …`).
5. **Conferência** — `check_deps()` e `list_components()` já usam `pkg_of`, então passam a sugerir os pacotes certos.
6. **Teste sem instalar nada**:
   ```bash
   NORI_OS_RELEASE=./os-release-falso ./install.sh --check
   NORI_OS_RELEASE=./os-release-falso ./install.sh --components
   ./install.sh --dry-run --deps --yes        # só imprime os comandos
   NORI_FORCE_MISSING="eww matugen" ./install.sh --check   # simula faltas
   ```
7. **Componentes**: `COMPONENTS` lista `nome|descrição|comandos` (comandos da `DEPS_TABLE`); ao criar um comando novo na tabela, associe-o ao componente certo para `--component NOME --deps` instalá-lo.
8. Atualize [05-instalacao.md](05-instalacao.md) e o `README.md`.

> Não testado: o instalador foi desenvolvido e testado no Arch; Debian/Ubuntu e Fedora seguem a mesma lógica, mas os nomes de pacote podem variar entre versões (o próprio `install_deps` avisa isso).

## 6. Depuração

| Necessidade | Como |
|---|---|
| Ver o que `apply` faria sem tocar em processos | `SERP_NO_RELOAD=1 serp apply` |
| Pular temas de apps (nvim, VS Code, Qt, GTK) | `SERP_NO_THEMES=1 serp apply` |
| Diagnóstico geral | `serp doctor` (código de saída 1 se houver falha) |
| Consumo dos processos do rice | `serp doctor --perf --secs 5` |
| Log do painel de rede | `~/.cache/bspwm-serp/net.log` |
| Depuração específica | `SERP_WS_DEBUG`, `SERP_SWITCHER_DEBUG`, `SERP_BARFS_DEBUG`, `SERP_SHOT_DEBUG` |
| Ver a tela de bloqueio sem bloquear | `serp lock-demo --seconds 10 --typed 4 --mood angry` |
| Testar monitores sem aplicar | `serp display apply --dry-run` ou `SERP_DISPLAY_DRY=1` |
| Testar um gancho | `serp hooks run apply` |

## 7. Solução de problemas

| Sintoma | Causa | O que fazer |
|---|---|---|
| `cargo build` falha com `Package cairo was not found` / `pangocairo` / `xkbcommon` | falta pacote `-dev` | instale conforme §2.1 (`./install.sh --deps`) |
| `error: edition 2024 is unstable` ou similar | Rust < 1.90 | `rustup update` (ou `./install.sh --deps`) |
| falha de link com `-lpam` | cabeçalhos/lib do PAM ausentes | `pam` (Arch), `libpam0g-dev` (Debian), `pam-devel` (Fedora) |
| Recompilei e nada mudou na sessão | processo antigo ainda rodando, ou arquivo gerado não mudou | `serp apply`; reinicie o daemon/painel específico; Super+Shift+R recarrega barra e atalhos |
| `variável desconhecida '…'` no `apply` | template usa `{{x}}` sem `put("x", …)` em `render::vars` | Receita A, passo 3 |
| Novo campo não aparece na TUI | falta o `f!(…)` em `schema.rs` | Receita A, passo 2 |
| Novo atalho não funciona | combinação duplicada ou sxhkd não recarregou | `serp keys list`; `pkill -USR1 -x sxhkd` (o `apply` já faz) |
| `bin/serp` ausente | instalação sem build | `./install.sh` ou `ln -sf serp/target/release/serp bin/serp` |

## 8. Veja também

- [01-arquitetura.md](01-arquitetura.md) — como as peças se encaixam
- [02-serp-cli.md](02-serp-cli.md) — todos os subcomandos
- [02b-serp-tui.md](02b-serp-tui.md) — o configurador interativo (em reescrita)
- [03-configuracao.md](03-configuracao.md) — referência do `settings.toml`
- [05-instalacao.md](05-instalacao.md) — instalação e dependências
- [06-sessao-bspwm.md](06-sessao-bspwm.md) · [07-barra-eww.md](07-barra-eww.md) — sessão e barra
- [17-referencia-de-arquivos.md](17-referencia-de-arquivos.md) · [18-solucao-de-problemas.md](18-solucao-de-problemas.md)

## Testes, CI e medições

| O quê | Como |
|---|---|
| Unitários (187) | `cargo test --manifest-path serp/Cargo.toml --locked` (debug e `--release`) |
| Instalador reversível (HOME descartável) | `tests/installer.sh` |
| Regressões do instalador: falha de backup, links, remoção byte a byte, trava, diário | `tests/installer_regressoes.sh` |
| Salvamento recuperável (`txn.rs`), configurador (`tui/regressoes.rs`, com `TestBackend` do Ratatui), atalhos (`keybinds.rs`), histórico/`:diff`/`:check` (`edits.rs`), central sem X11 (`ccstate.rs`, `controlcenter.rs`) | `cargo test` (todos com HOME/`SERP_DIR` descartáveis e sem `DISPLAY`) |
| Topologias de monitores (texto de `xrandr` simulado): taxa por saída/modo, 59,94 × 60, modo físico no snapshot, relações por dependência em todas as permutações de 3 telas, autorreferência/ciclo/ausente, `auto_configure` com 1 e 8 telas, zero saídas, zoom 150 % + vertical | `cargo test display::topologias` |
| CLI com `xrandr` falso no PATH: recusa não grava o TOML, `only` inexistente, `keys set` letra solta/conflito/`--force`/`--swap`, vigia de confirmação (token antigo × prazo vencido), `--dry-run` sem efeito | `cargo test --test display_cli` (em `serp/tests/display_cli.rs`) |
| Medição da central num X privado com ferramentas simuladas (tempo até a janela, Esc, processos ociosos/arraste, sobras após 20 ciclos). **Dados simulados, não hardware.** Precisa de Xvnc, xdotool, bc | `tests/central_medicao.sh /caminho/do/serp [rótulo]` |
| Atualização que preserva edições, `--restore-changes`, `--make-patch`, menu de texto | `tests/update.sh` |
| Regressões do atualizador: divergência sem perder edições, código de saída/recompilação, binários, renomeações, `--plan`/`--dry-run`, cache | `tests/update_regressoes.sh` |
| `serp audio` contra `wpctl`/`pactl` falsos (sem processos sobrando) | `tests/audio_cli.sh` |
| Sons de eventos, inclusive o dunst real chamando o script | `tests/sound_cli.sh` |
| Bloqueio com a tela crescendo, central em 768p/1080p, monitor órfão (Xvnc) | `tests/physical_sim.sh` |
| Descritor do xss-lock / bloqueio | `tests/lock_fd.sh` |
| Catálogo de dependências | `tests/deps_catalog.sh` |
| Geração isolada | `tests/generate_only.sh` (nada fora da raiz) |
| 10 presets × picom Stock/FT-Labs | `tests/presets_matrix.sh` |
| Licenças das dependências | `scripts/licenses.sh > docs/third-party-licenses.md` |

CI (`.github/workflows/ci.yml`): Rust **1.90.0 (mínimo)** e **stable**, `--locked`, Clippy bloqueando só `correctness`/`suspicious`, ShellCheck (`-S warning`), sintaxe Bash/Python, todos os `.toml`. `cargo fmt --check` roda **informativo**: o código ainda não passou pelo rustfmt e um diff de ~1500 trechos esconderia as mudanças reais; formate em um commit separado quando for conveniente.

**Medição de referência** (esta máquina, release, 1 aquecimento + 30 execuções, relógio monotônico, HOME temporário, temas e recargas desligados, picom Stock): `serp get bar.position` mediana 22,2 ms / P95 23,3 ms; `serp apply --no-reload` mediana 27,0 ms / P95 31,0 ms; segunda aplicação idêntica: 0 arquivos alterados e `nori.png` com o mesmo mtime. Valem só para o ambiente da medição (não comparar com outras máquinas).
