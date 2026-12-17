# 14 — Tela de bloqueio (Nori)

> **Resumo.** O Nori tem uma tela de bloqueio própria, escrita em Rust (x11rb + cairo/pango + xkbcommon + PAM por FFI), com relógio grande, data, avatar, campo de senha em pílula, chips de status e a iguana Nori passeando pela tela. O `i3lock` (de preferência o `i3lock-color`) continua instalado como **plano B**: ele cobre a tela enquanto a interface própria sobe (quando não há fade) e assume o bloqueio se a interface falhar.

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

![Tela de bloqueio](../screenshots/lock-typing.jpg)
![A Nori dorme quando você some](../screenshots/lock-sleep.jpg)
![A Nori fica brava com senha errada](../screenshots/lock-angry.jpg)

---

## 1. Visão geral

| Peça | Arquivo | Papel |
|---|---|---|
| Ponto de entrada | `scripts/lock.sh` | Chama `serp lock`; se falhar, cai num `i3lock` de cor sólida |
| Orquestração | `serp/src/lock.rs` | Resolve paleta e fundo, monta os argumentos do i3lock, escolhe o motor, aplica o plano B |
| Interface | `serp/src/lockui/mod.rs` | Janelas X, captura de teclado/mouse, desenho, fade, laço de eventos |
| Autenticação | `serp/src/lockui/pam.rs` | `pam_authenticate` por FFI, em **processo filho** (`serp lock-pam`) |
| Mascote | `serp/src/lockui/mascot.rs` | A iguana Nori: corpo, patas, humores, cores |

Princípio de projeto (comentário em `lockui/mod.rs`): **a tela nunca fica sem bloqueio**. A interface própria só assume depois de capturar teclado e mouse; se algo falhar (erro *ou* pânico, via `catch_unwind` em `lock.rs::run_serp`), um `i3lock` continua ou é aberto.

Quem dispara o bloqueio:

- atalho `super + l` (`serp/src/keybinds.rs`, ação `lock` → `scripts/lock.sh`);
- menu de energia (`scripts/power.sh`, `serp/src/powerpanel.rs` chamam `scripts/lock.sh`);
- `xss-lock` (iniciado em `bspwm/bspwmrc`: `xss-lock -l -- "$SERP/scripts/lock.sh"`), ao suspender ou ao disparar o protetor de tela.

## 2. Como usar

- **Bloquear:** `Super+L`, ou pelo menu de energia, ou na linha de comando `~/.config/bspwm-serp/scripts/lock.sh`.
- **Desbloquear:** digite a senha da sua conta de usuário e tecle `Enter`.

Teclas no campo de senha (`lockui/mod.rs::classify`):

| Tecla | Efeito |
|---|---|
| `Enter` / `Enter` do teclado numérico | Envia a senha |
| `Esc` ou `Ctrl+U` | Limpa o campo |
| `Backspace` | Apaga o último caractere |
| Letras, acentos, teclas mortas | Entram no campo (layout do `setxkbmap`, mais *compose*) |
| `Ctrl+outra tecla`, `Tab`, `Shift` sozinho, teclas de controle | Ignoradas |

O campo mostra um ponto por caractere (até 22 pontos desenhados), o texto `CAPS` quando Caps Lock está ativo, e `verificando...` durante a conferência. Senha errada: o campo balança e fica com a borda de erro; **a partir da 3ª falha seguida** há uma espera crescente (`3 × (tentativas − 2)` s, no máximo 15 s) em que o teclado é ignorado.

Chips na parte de baixo (todos opcionais): bateria (`/sys/class/power_supply/BAT*`), layout de teclado, **quantidade** de notificações e mídia tocando.

Comandos úteis (só leitura ou inofensivos):

```sh
serp lock --print          # só imprime o comando i3lock que seria usado
serp lock-demo --seconds 8 --typed 5 --mood angry   # (oculto) só desenha; não captura teclado nem autentica
```

`lock-demo` aceita `--seconds` (padrão 8), `--typed N` (finge N caracteres digitados) e `--mood sleep|angry` (`serp/src/main.rs`, `Cmd::LockDemo`).

## 3. Como funciona por dentro

### 3.1 Cadeia de decisão

```
 super+L / xss-lock / menu de energia
              │
        scripts/lock.sh
              │  [ -x bin/serp ] ?
              ├── sim ──► serp lock ──────────────┐ (Ok = desbloqueado → exit 0)
              │                                    │ (Err)
              └── não ──┐                          ▼
                        └──────────► i3lock -n -c <cor de generated/lock-color>

 serp lock  (lock.rs::run)
    paleta (palette::resolve) + fundo (background) + args
        │
        ├─ lock.engine = "i3lock" ──► i3lock <args> em primeiro plano
        └─ lock.engine = "serp"   ──► run_serp
                                        │
              ┌─ fade desligado: abre i3lock "de cobertura" (sem relógio/anel)
              │  fade ligado:   sem cobertura (ela estragaria a dissolução)
              ▼
         lockui::run  ── captura teclado+mouse ── 1º quadro ── SIGTERM na cobertura
              │
      Ok  → desbloqueou
      Err/pânico → notify-send "Bloqueio simples" + (cobertura ainda viva? espera por ela
                                                      : abre i3lock completo)
```

### 3.2 `lock.rs` (orquestração)

- `background()` — com `lock.source = "wallpaper"`, lê o wallpaper atual (`paths::wallpaper_state()`), usa `vidwall::still()` (quadro do vídeo se for vídeo animado) e gera um PNG com ImageMagick (`paths::magick()`): `-resize WxH^ -gravity center -extent WxH`, `-blur 0xN` se `blur > 0` e `-colorize N%` (limitado a 90) se `dim > 0`. Cache em `~/.cache/bspwm-serp/lock/<hash>.png` (hash de arquivo, mtime, tamanho da tela, blur, dim); sobram só os 4 mais recentes.
- `screen_size()` — `xrandr --current`, interpretado por `parse_screen` (padrão 1920×1080 se falhar).
- `is_color()` — detecta o i3lock-color por `i3lock --version`; se o i3lock for o simples, `plain_args` passa só `--nofork`, `--ignore-empty-password`, `--color` e (se PNG) `--image`.
- `color_args()` — monta clock/date/anel do i3lock-color com as cores da paleta. O formato da data (`date_format`) só usa "de" se o idioma (`LC_TIME`, `LC_ALL`, `LANG`) começa com `pt`.
- `ui_opts()` — converte `Settings.lock` na struct `lockui::Opts`. Detalhe: `time_size` é **multiplicado por 3** para a interface própria (42 → 126 px a 1080 de altura), mas passado direto ao i3lock.
- `--nofork` é obrigatório: o `xss-lock` espera o bloqueador em primeiro plano.

### 3.3 Por que o PAM roda em processo filho

`pam.rs::check` chama `pam_start` + `pam_authenticate` (sem `pam_acct_mgmt`, que falhava neste serviço mesmo com a senha certa e travou o bloqueio uma vez). O serviço PAM é o primeiro existente entre `/etc/pam.d/i3lock`, `system-auth`, `login` (`pam::service`; a variável `SERP_PAM_SERVICE` força outro, para teste).

A conferência roda em **`serp lock-pam`**, um processo filho que lê a senha do stdin e sai com `0` (aceita) ou `1` (recusada) — `pam::cli_check`. Motivos: um PAM travado não prende a interface (o filho é morto após `AUTH_TIMEOUT` = 12 s) e a senha não passa por argumentos de linha de comando.

`spawn_check` executa **`/proc/self/exe`** e **não** `std::env::current_exe()`. Razão (comentário no código): `/proc/self/exe` representa o *programa que está rodando*, não um caminho em disco. Recompilar o `serp` com o bloqueio aberto substitui o arquivo; `current_exe()` passava a devolver `".../serp (deleted)"`, o `exec` falhava e **nenhuma senha, nem a certa, era aceita**. O teste `o_filho_roda_mesmo_com_o_arquivo_apagado` cobre o mecanismo. `SERP_PAM_CHILD` troca o programa do filho (só para testar o plano B).

### 3.4 Falha interna × senha errada

O laço em `lockui::run` classifica o resultado do filho:

| Resultado | Origem | Efeito |
|---|---|---|
| `Ok` (código 0) | PAM aceitou | Registra no log, desbloqueia |
| `Wrong` (código 1) | PAM recusou | `auth_failed("Senha incorreta")`: balança, iguana brava, contagem de tentativas, zera `internal_fails` |
| `Internal` | código diferente de 0/1, erro em `try_wait`, tempo esgotado (12 s) | Conta em `internal_fails` |

Tratamento de `Internal`:

1. 1ª falha vinda do processo filho → repete a **mesma** senha em uma **thread** (`spawn_thread_check`, plano B interno);
2. falha vinda da thread → mostra "Erro ao verificar — tente de novo";
3. **3 falhas internas seguidas** → `lockui::run` devolve `Err` e `lock.rs` entrega o bloqueio ao **i3lock**, que tem o PAM dele (você não fica preso numa tela que não consegue verificar senha).

Senha errada **não** conta como falha interna. Se `spawn_check` nem consegue abrir o filho, a conferência já vai direto para a thread. Além disso, `pam::ready()` é testado antes de tudo: se o PAM não inicia para o usuário, a tela própria **recusa** assumir o bloqueio (`bail!("PAM indisponível...")`) e o plano B entra.

### 3.5 Janelas, captura e desenho

- Uma janela `override_redirect` por monitor (RandR 1.5 `GetMonitors`; sem RandR, a tela inteira), `WM_CLASS = serp-lock/SerpLock`. O monitor primário recebe a interface; os demais, só fundo e a iguana, que passeia pela área virtual inteira.
- Captura: até 150 tentativas (20 ms) de `grab_keyboard` + `grab_pointer`; se não conseguir, `bail!` e o plano B entra. O primeiro quadro completo é pintado **antes** de enviar `SIGTERM` ao i3lock de cobertura (sem piscar). Ao assumir, a notificação é pausada (`dunstctl set-paused true`) e restaurada na saída se não estava pausada.
- Laço: quadro a cada `FRAME` = 50 ms, dorme 6 ms entre iterações; reempilha as janelas (`StackMode::ABOVE`) a cada 700 ms; repinta só a região suja (`Rect::union/clip`), via `put_image` em pedaços que cabem na requisição X.
- Teclado: `setxkbmap -query` alimenta o `xkb::Keymap` (cai em `us`), com tabela *compose* do locale.
- Avatar: primeiro PNG existente entre `~/.face` e `~/.face.icon`; sem ele, inicial do usuário numa bolinha.
- `lock.screen_off` > 0: após N s sem entrada, `xset dpms force off`.

### 3.6 Fade por opacidade

Com `lock.fade = true`, as janelas nascem com `_NET_WM_WINDOW_OPACITY = 0` e a opacidade sobe (curva `motion::eval([0.4, 0, 0.2, 1])`) — **depende do picom**; sem compositor a propriedade é ignorada (o texto do schema avisa que o fade final precisa do picom). Linha do tempo, com `F = fade_ms`:

| Fase | Janela (opacidade) | Interface (alfa de grupo) |
|---|---|---|
| Entrada | dissolve em `F` | surge de 0,5F a 1,3F |
| Saída (após senha aceita) | dissolve de 0,3F a 1,3F | some em 0,5F |

Na saída o teclado/mouse são devolvidos (`ungrab`) assim que a senha é aceita, e a janela se fecha em `1,3F`. Com fade ligado **não há i3lock de cobertura** (ele ficaria opaco por cima do desktop e estragaria a dissolução); o custo é que, durante a subida, o desktop fica visível até a captura de teclado ocorrer. Sem fade, a cobertura segura o bloqueio.

### 3.7 A iguana Nori (`mascot.rs`)

- **Corpo:** coluna de `NUM_SEGMENTS = 20` pontos; a cabeça segue o alvo e cada segmento é puxado mantendo distância `BASE_SEGMENT_DIST × escala` (10,2 × escala). Do 8º segmento em diante há uma ondulação de cauda (`wag`). O teste `corpo_mantem_o_comprimento_dos_segmentos` garante a invariante.
- **Patas:** 4 `Leg` (2 dianteiras ancoradas no segmento 3, 2 traseiras no 9). Cada pata tem uma posição ideal; quando se afasta mais que um limiar (19,5 × escala andando, 13,5 parada) e a pata vizinha na diagonal não está no meio de um passo (`prog < 0.65`), dá um passo com easing cúbico e arco lateral. Resultado: passos alternados, sem levantar duas patas do mesmo lado.
- **Movimento:** passeia por destinos aleatórios (`waypoint`, trocados a cada 4,5–9 s ou ao chegar), com 65 % de chance de pausa de 1,2–3,2 s. Velocidade máxima 135 × `SPEED`. RNG próprio (XorShift64), sem dependência.
- **Digitando:** quando há caracteres no campo, o alvo passa a ser **embaixo da pílula** (ela vai "espiar"), balançando levemente.
- **Humores** (`lock.moods`):
  - **dorme:** `ig.sleeping` fica verdadeiro quando não há verificação em andamento e passou `sleep_after` s sem entrada (mínimo 5 s). Dormindo, a iguana **para**, fecha os olhos e solta "Zzz" (`draw_zzz`, desenhado por cima da interface). Qualquer tecla/mouse acorda.
  - **brava:** `anger()` ao receber senha errada: 2,6 s, velocidade ×1,55, olhos estreitos e sobrancelhas; também acorda a que dormia.
- **Cores:** `lock.mascot_colors = "albina"` (`Colors::albina`, pastel original) ou `"tema"` (`Colors::tema`, derivada da paleta do matugen).
- **Tamanho:** `(mascot_scale/100).max(0.4) × altura/1080`.
- As mesmas rotinas geram os avatares das notificações e o retrato do launcher (`render_icon`, `render_portrait`) — ver [15](15-notificacoes-e-launcher.md).

### 3.8 Chips de mídia e notificações — privacidade

`poll_extras` roda numa thread a cada 2,5 s e guarda em um `Mutex<Extras>`:

- **Mídia:** `playerctl metadata --format "{{status}}…{{artist}}…{{title}}"`; só aparece com status `Playing`/`Paused` e título não vazio, cortado em 46 caracteres (`media_chip`). Este chip **mostra artista e título** com a tela bloqueada; por isso há `lock.media` para desligá-lo.
- **Notificações:** `dunstctl count waiting` — apenas o **número**. O conteúdo das notificações nunca é lido nem exibido (e o dunst fica pausado durante o bloqueio, por isso elas se acumulam como "waiting").

`NORI_FAKE_EXTRAS="Artista|Título|3"` injeta valores falsos (capturas de tela e testes).

### 3.9 `lock.log`

`log_line` escreve em `~/.cache/bspwm-serp/lock.log` linhas `AAAA-MM-DD HH:MM:SS mensagem`, recriando o arquivo quando passa de 64 KB. Mensagens: "verificando a senha (processo filho)", "senha aceita: desbloqueando", "senha recusada pelo PAM", "FALHA INTERNA na verificação (...)", "falha ao abrir o processo filho (...)". **A senha nunca é registrada.**

## 4. Arquivos, estado e cache

| Caminho | Quem escreve | Conteúdo |
|---|---|---|
| `~/.config/bspwm-serp/scripts/lock.sh` | repositório | Ponto de entrada |
| `~/.config/bspwm-serp/generated/lock-color` | `serp apply` (`serp/templates/lock-color.tpl`) | Cor sólida do plano B do `lock.sh` |
| `~/.cache/bspwm-serp/lock/<hash>.png` | `lock::background` | Fundo (wallpaper desfocado/escurecido), 4 mais recentes |
| `~/.cache/bspwm-serp/lock.log` | `lockui::log_line` | Diagnóstico, até ~64 KB, sem senha |
| `paths::wallpaper_state()` | picker/wallpaper | Wallpaper atual (lido) |
| `~/.face`, `~/.face.icon` | você | Avatar PNG (lido) |
| `/etc/pam.d/{i3lock,system-auth,login}` | sistema | Serviço PAM usado |

## 5. Configuração e personalização

Seção `[lock]` do `settings.toml` (struct `Lock`, `serp/src/config.rs`; faixas do `serp/src/schema.rs`). Edite pela TUI (`serp`), por `serp set lock.CAMPO VALOR` ou direto no arquivo.

| Campo | Padrão | Faixa / valores | Observação |
|---|---|---|---|
| `engine` | `serp` | `serp` \| `i3lock` | `i3lock` = i3lock-color com anel |
| `source` | `wallpaper` | `wallpaper` \| `color` | Fundo |
| `blur` | 0 | 0–40 | `0` = nítido |
| `dim` | 20 | 0–80 (código limita a 90) | Escurecimento em % |
| `clock` | `true` | bool | |
| `date` | `true` | bool | Depende de `clock` |
| `time_size` | 42 | 20–120 | px; na tela própria é ×3 e escala com a altura/1080 |
| `ring` | `true` | bool | Só efeito no motor i3lock (e no plano B) |
| `ring_radius` | 110 | 60–220 | idem |
| `mascot` | `true` | bool | Só no motor `serp` |
| `mascot_scale` | 125 | 50–300 % | 125 = tamanho do desenho original |
| `mascot_colors` | `albina` | `albina` \| `tema` | |
| `moods` | `true` | bool | Dormir e ficar brava |
| `sleep_after` | 25 | 5–300 s | |
| `media` | `true` | bool | Chip de mídia (mostra artista e título) |
| `notif_count` | `true` | bool | Chip só com o número |
| `screen_off` | 60 | 0–600 s | `0` = nunca; só motor `serp` |
| `fade` | `true` | bool | Precisa do picom para o efeito visível |
| `fade_ms` | 900 | 100–2000 | Duração `F` |

### Como modificar o código

- **Mudar o layout** (posições, tamanhos): `lockui/mod.rs::geo` (puro e testado) e `App::draw_ui`. Tudo escala por `sc = altura/1080`.
- **Novo chip:** adicione um item ao vetor `chips` em `draw_ui` (ícone Nerd Font + texto) e, se precisar de dado externo, um campo em `Extras` e leitura em `poll_extras` (thread; nunca bloqueie o laço de desenho). Adicione a opção em `config.rs::Lock` (com padrão), `schema.rs` e `lock.rs::ui_opts`/`Opts`.
- **Novo humor da iguana:** estado em `Iguana` (como `sleeping`/`angry`), lógica em `step`, aparência em `draw`; gatilhos em `lockui::run` e `auth_failed`.
- **Trocar cores:** `Pal::new` (interface) lê as chaves `bg, surface, text, subtext, primary, tertiary, error, on_primary` da paleta; `Colors::tema` (iguana).
- Depois de mudar o código: `cd serp && cargo build --release` e copie/instale o binário como o resto do projeto (ver [04](04-desenvolvimento.md)). O fundo em cache não precisa ser limpo — o hash cobre blur e dim.

## 6. Instalação e dependências

Componente `bloqueio` (`./install.sh --components`): comandos `xss-lock` e `i3lock`.

```sh
./install.sh --component bloqueio --deps    # instala as dependências do componente
./install.sh --component bloqueio --check   # só confere
```

| Distro | Pacotes |
|---|---|
| Arch | `xss-lock`, `i3lock-color` (AUR) |
| Debian/Ubuntu | `xss-lock`, `i3lock` (simples) |
| Fedora | `xss-lock`, `i3lock` (simples) |

Para compilar o `serp` precisa-se também de cairo, pango, libxkbcommon e **libpam** de desenvolvimento (`LIBS_*` em `install.sh`). Opcionais de runtime usados pelos chips: `playerctl` (mídia) e `dunstctl` (contagem, pausa); `xset` e `setxkbmap` (núcleo). O `install.sh` avisa quando o `i3lock` instalado não é o `-color`: nesse caso a tela própria funciona normalmente e o i3lock só serve de plano B, com visual básico.

## 7. Solução de problemas

| Sintoma | Causa provável | O que fazer |
|---|---|---|
| Tela de i3lock simples em vez da iguana | Interface própria falhou (veja a notificação "Bloqueio simples") | `tail ~/.cache/bspwm-serp/lock.log` e `serp lock --print`; teste com `serp lock-demo` |
| "PAM indisponível" | `pam_start` falhou para o serviço escolhido | Verifique `/etc/pam.d/i3lock`, `system-auth` ou `login`; teste com `SERP_PAM_SERVICE=login` |
| Senha certa não é aceita; log mostra "FALHA INTERNA" | Filho `serp lock-pam` não rodou (binário removido/substituído, `/proc` restrito) ou PAM travou (12 s) | Depois de 3 falhas o i3lock assume: digite a senha nele. Corrija o binário e recompile |
| Senha errada repetida e espera de segundos | Comportamento esperado a partir da 3ª tentativa | Aguarde (máx. 15 s) |
| "não consegui capturar o teclado/mouse" | Outro cliente mantém a captura (menu, outro bloqueador) | Feche o menu aberto; o i3lock assume |
| Sem fade ao desbloquear | Sem picom (a opacidade não é aplicada) | Inicie o picom ou desligue `lock.fade` |
| Desktop aparece por instantes ao bloquear | Fade ligado → sem cobertura durante a subida | Desligue `lock.fade` para ter a cobertura do i3lock |
| Chip de mídia ausente | `playerctl` não instalado, nada tocando ou `lock.media = false` | Instale `playerctl` |
| Contador de notificações sempre 0 | `dunstctl` ausente ou `lock.notif_count = false` | Instale/inicie o dunst |
| Fundo desatualizado após trocar wallpaper | `paths::wallpaper_state()` não foi atualizado | Troque pelo seletor ([16](16-wallpaper-clipboard-capturas-fetch.md)) |
| Monitor não apaga | `screen_off = 0` ou `xset` sem DPMS | Ajuste `lock.screen_off`; cheque `xset q` |

## 8. Testes e desenvolvimento

Testes unitários (`cd serp && cargo test lock`):

| Módulo | Testes (resumo) |
|---|---|
| `lock.rs` | `rgba`, `parse_screen`, formato da data por idioma, argumentos com imagem/relógio/anel, sem anel, i3lock simples (só PNG) |
| `lockui/mod.rs` | `classify` (teclas), campo conta caracteres e não bytes, geometria estável e proporcional, `Rect::union/clip`, `media_chip`, `parse_count`, data capitalizada |
| `lockui/pam.rs` | serviço PAM não vazio, senha com NUL recusada sem travar, filho roda com o executável apagado, usuário não vazio |
| `lockui/mascot.rs` | passeia sem sair da tela, comprimento dos segmentos, espia sob o campo ao digitar, `bbox`, `hex` inválido, dorme não anda, brava passa em ~2,6 s |

Teste manual **seguro**: `serp lock-demo --seconds 8` (não captura entrada nem autentica). Para ver os humores: `--mood sleep` / `--mood angry`; para o campo preenchido: `--typed 6`. Em demo, ao enviar com Enter, após 700 ms a tela simula "Senha incorreta".

Armadilhas:

- **Nunca** teste o bloqueio real sem outra sessão (TTY/SSH) para matar o processo se algo falhar. O `Opts.demo` existe justamente para evitar isso.
- Recompilar com o bloqueio aberto é seguro por causa de `/proc/self/exe`, mas o *novo* binário só vale no próximo bloqueio.
- `time_size` tem escalas diferentes nos dois motores (×3 na interface própria).
- A descrição de `lock.engine` em `schema.rs` e o comentário de `config.rs::Lock` ainda falam em "dragão (Serpantinum)"; o mascote atual é a iguana Nori (resquício de nome antigo).
- `lock.ring`/`ring_radius` não têm efeito visual na interface própria (a cobertura é criada com `ring = false`).

## Veja também

- [01 — Arquitetura](01-arquitetura.md)
- [03 — Configuração](03-configuracao.md)
- [05 — Instalação](05-instalacao.md)
- [06 — Sessão bspwm](06-sessao-bspwm.md) (autostart do `xss-lock`)
- [11 — Menu de energia](11-menu-de-energia.md)
- [15 — Notificações e launcher](15-notificacoes-e-launcher.md) (avatares gerados pelo mesmo mascote)
- [18 — Solução de problemas](18-solucao-de-problemas.md)


## Segurança: o que mudou

- **Fundo opaco da tela inteira** por baixo das janelas dos monitores: o desktop some no primeiro instante (mesmo com `lock.fade`) e um monitor plugado durante o bloqueio também fica coberto (o tamanho é reajustado a cada 200 ms).
- **Padrões**: `lock.fade = false` e `lock.media = false` (sem música na tela bloqueada). O `settings.example.toml` é gerado de `serp defaults` e um teste garante a equivalência.
- **Descritor de suspensão do `xss-lock -l`** (`XSS_SLEEP_LOCK_FD`): o `lock.sh` não mantém uma cópia até o fim. O serp fecha a dele e cria `$NORI_LOCK_READY` quando a tela está protegida; só então o script solta a sua cópia. Se o serp falhar antes, o `i3lock` sobe (sem herdar o descritor) e só depois a suspensão é liberada. Sem serp e sem `i3lock`: erro explícito (código 127) e notificação. Teste: `tests/lock_fd.sh` (pipe + processos substitutos).
- **Processo**: sem core dump e sem leitura da memória por outros processos (`PR_SET_DUMPABLE`), cópias da senha zeradas, e `SERP_PAM_SERVICE`/`SERP_PAM_CHILD` só valem em build de debug/teste.
- **Aviso fora do código**: se você inicia o X com `startx` sem `exec`, o shell logado no TTY continua acessível por Ctrl+Alt+F1 sem senha. Use `exec startx`.

Verificação física pendente: veja `docs/manual/20-validacao-manual.md`.
