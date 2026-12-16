# Visão geral dos workspaces, Alt+Tab e troca animada de workspace

Este manual cobre três peças que trabalham juntas em torno das janelas e dos workspaces do bspwm: a **visão geral** (`serp overview`, uma grade com todos os workspaces), o **Alt+Tab** com miniaturas (`serp switcher`) e a **troca animada de workspace** (`serp ws`). As duas primeiras mostram miniaturas que a terceira guarda num cache.

Código-fonte: `serp/src/overview.rs`, `serp/src/switcher.rs`, `serp/src/ws.rs` (e `serp/src/vidwall.rs` para a pausa do wallpaper em vídeo).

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

![Visão geral dos workspaces](../screenshots/overview.jpg)
![Alt+Tab com prévias](../screenshots/switcher.jpg)

---

## 1. Visão geral

| Peça | Comando | Atalho padrão (`serp/src/keybinds.rs`) | Janela |
|---|---|---|---|
| Visão geral | `serp overview` | `Super+Ctrl+Tab`; também botão direito nos workspaces da barra | tela cheia do monitor, `override_redirect`, classe `serp-overview` |
| Alt+Tab | `serp switcher [--reverse]` | `Alt+Tab` / `Alt+Shift+Tab` | faixa de cartões centralizada, classe `serp-switcher` |
| Troca animada | `serp ws goto N \| next \| prev [--move] [--drop-late]` | `Super+1…0` (`ws goto`), `Super+PageUp/PageDown` (`prev`/`next`), `Super+roda` (`--drop-late`), `Super+Shift+roda` (`--move --drop-late`); a barra usa `serp ws goto` no clique e `eww/scripts/ws-scroll.sh` na roda | nenhuma (marca janelas para o picom) |

**O problema central: janelas de workspaces escondidos não podem ser capturadas ao vivo.** Quando você sai de um workspace, o bspwm desmapeia (`unmap`) as janelas dele. Uma janela desmapeada não tem conteúdo que o servidor X devolva em `GetImage`. Por isso, a solução é guardar uma **miniatura ao sair** do workspace: `serp ws` chama `overview::cache_current()` imediatamente antes de trocar. A visão geral e o Alt+Tab usam essas miniaturas para os workspaces escondidos, e captura ao vivo apenas para o que está visível.

```
 serp ws (trocando 1 → 2)
    │
    ├─ cache_current():  GetImage de cada janela visível do ws 1  ──► ~/.cache/bspwm-serp/ws-thumbs/<id>.png
    ├─ marca janelas com _PICOM_SLIDE (animação)
    └─ bspc desktop -f 2        (janelas do ws 1 somem do X)

 Alt+Tab / overview mais tarde:
    ws visível  → snapshot() ao vivo
    ws escondido → load_thumb(<id>) do cache   (se não houver: inicial da classe)
```

## 2. Como usar

### 2.1 Visão geral (`serp overview`)

Abre uma grade com todos os workspaces do monitor onde está o ponteiro. Cada célula mostra as janelas nas **posições reais** (retângulos proporcionais ao monitor), com a miniatura dentro. O workspace em foco tem contorno cinza; o selecionado, contorno na cor primária.

| Ação | Efeito |
|---|---|
| Clique no fundo de uma célula | vai para aquele workspace (pela troca animada) |
| Clique numa janela (sem arrastar) | foca a janela (troca de workspace se preciso) |
| **Arraste** uma janela para outra célula | move a janela para esse workspace (`bspc node ID -d NOME`), sem seguir; a grade atualiza |
| Clique fora de qualquer célula | fecha |
| `←` `→` `↑` `↓` | movem a seleção (não circular) |
| `Enter` | vai ao workspace selecionado |
| `1`…`9`, `0` | vai direto ao workspace de mesmo nome (`0` = `10`) |
| `Esc` | fecha |

O arrasto só começa depois de o ponteiro se afastar mais de 8 px do ponto de clique; antes disso é um clique que foca a janela. Rodar `serp overview` de novo com a visão geral aberta a fecha (pid-file `$XDG_RUNTIME_DIR/serp-overview.pid`).

### 2.2 Alt+Tab (`serp switcher`)

O atalho é disparado com o Alt ainda pressionado.

| Gesto | Efeito |
|---|---|
| Toque rápido em Alt+Tab (soltar o Alt antes da janela abrir) | alterna para a janela anterior, sem mostrar nada |
| Segurar Alt e repetir `Tab` | avança (`Shift+Tab`: volta) |
| `←` `→` `↑` `↓` | movem a seleção (circular) |
| Soltar o Alt | confirma a janela selecionada |
| `Enter` | confirma |
| `Esc` | cancela |
| Clique num cartão | escolhe e confirma; clique fora cancela |
| `Alt+Shift+Tab` (`--reverse`) | começa pela janela **mais antiga** da lista, em vez da segunda mais recente |

A lista inclui janelas de **todos** os workspaces (e de todos os monitores), na ordem de uso mais recente. Com menos de duas janelas o comando não faz nada. Janelas da classe `Eww` (a barra) são ignoradas. Cada cartão tem a miniatura, o selo do workspace (com "· oculta" para janelas escondidas), o título e a classe.

### 2.3 Troca animada (`serp ws`)

```bash
serp ws goto 3          # vai ao workspace 3 (1–10)
serp ws next            # próximo no monitor atual (next.local)
serp ws prev
serp ws next --move     # leva a janela em foco junto
serp ws prev --drop-late  # para a roda do mouse: descarta se a fila encheu
```

As teclas `Super+1…0`, `Super+PageUp/PageDown` e `Super+roda` só passam por `serp ws` quando o deslize está ativo (`slide` em `keybinds.rs`); senão o `sxhkdrc` gerado usa o `bspc desktop -f` direto (exceto a roda, que sempre usa `serp ws ... --drop-late`). Enviar janela (`Super+Shift+1…0`) usa sempre `bspc node -d`, sem animação nem miniatura.

## 3. Como funciona por dentro

### 3.1 Visão geral (`overview.rs`)

**Leitura do estado.** `run_inner` executa `bspc wm -d` (dump JSON do estado completo do bspwm) e chama `parse_desks(state, px, py)`:

- escolhe o monitor cujo retângulo contém o ponteiro (ou o primeiro);
- para cada desktop, percorre recursivamente `root → firstChild/secondChild`, coletando nós com `client` não nulo e `hidden = false`;
- janelas **tiled** usam `rectangle` do nó; **floating** usam `client.floatingRectangle`; coordenadas ficam **relativas ao monitor**;
- devolve `Vec<Desk { name, focused, wins: Vec<WinR> }>` e o retângulo do monitor.

**Grade.** `grid(n, cols, sw, sh, mon_w, mon_h)` calcula as células: `cols` é limitado a `1..=n`, margem de 48 px, espaço de 22 px entre células, 30 px de rótulo. A largura vem da tela; se a altura não couber, as células encolhem pela altura **mantendo a proporção do monitor**. O resultado é centralizado.

**Miniaturas.** Para cada janela de cada workspace:

- workspace em foco: `switcher::snapshot` (ao vivo, `GetImage`) e **grava** no cache (`save_thumb`), sempre, independentemente de `overview.thumbnails`;
- demais: `load_thumb(id)` do cache; sem arquivo, a célula mostra a inicial da classe.

`save_thumb` converte BGRX para RGBA e reduz a largura máxima de `THUMB_W = 520` px (filtro Triangle), em PNG.

**`cache_current()`.** Lista até **10** janelas visíveis do workspace em foco (`bspc query -N -d focused -n .window.!hidden`), tira o snapshot de cada uma e depois **apaga** do cache os arquivos cujo id não existe mais em `bspc query -N -n .window`.

**Arrastar e soltar.** Estado `drag: Option<(id, workspace_origem, ponto_inicial, virou_arrasto)>`. No `ButtonRelease`, se virou arrasto e a célula de destino é outra, executa:

```
bspc node 0x%08X -d <nome do destino>
```

e, após 120 ms, recarrega o estado (`reload`). A janela arrastada é desenhada ao redor do cursor com 90 % de opacidade.

**Janela e entrada.** `override_redirect`, opacidade `_NET_WM_WINDOW_OPACITY` ≈ 0,97 (o picom aplica), `grab_keyboard` (até 100 tentativas × 20 ms) e `grab_pointer`. O laço dorme 8 ms por ciclo.

**Depois de fechar** (`run`): se foi clique em janela, `switcher::focus(id)`; se foi escolha de workspace, executa `/proc/self/exe ws goto NOME` (a troca animada) e, se falhar, `bspc desktop -f NOME`.

### 3.2 Alt+Tab (`switcher.rs`)

```
serp switcher
  1. bspc wm -d → parse_windows()          lista ordenada por focusHistory (mais recente primeiro)
  2. filtra classe "Eww"; < 2 janelas → sai
  3. sel = 1 (ou n-1 com --reverse)
  4. cria janela INPUT_ONLY 1×1 e faz grab_keyboard   ← só depois do grab dá para saber se o Alt está solto
  5. query_keymap: Alt (keycodes 64 e 108) apertado?
        não → "toque rápido": focus(wins[sel]) e sai, sem desenhar
        sim → continua
  6. monta cartões (título + miniatura), abre a janela, laço de eventos
  7. KeyRelease de Alt_L/Alt_R/Meta_L/Meta_R → commit; Esc → cancel
  8. focus(wins[sel].id)
```

**Ordem das janelas.** `parse_windows` percorre todos os monitores/desktops e depois ordena pela posição em `focusHistory`. O bspwm guarda a história do mais antigo para o mais novo, por isso a lista é lida **ao contrário**; ids repetidos e `nodeId = 0` são ignorados; janelas sem histórico vão para o fim.

**Miniaturas.** Janelas visíveis (`visible = workspace em foco do monitor && !hidden`) usam `snapshot` ao vivo, capturado **antes** de abrir a janela do próprio seletor (para não aparecer nas capturas). As demais usam `overview::load_thumb`. Sem miniatura, o cartão mostra a inicial da classe.

**Foco** (`focus(id)`): descobre o desktop com `bspc query -D -n ID`, vai até ele (`bspc desktop -f`), tira o estado oculto (`bspc node ID -g hidden=off`) e foca (`bspc node ID -f`). Note que isso usa o `bspc` direto, **sem** a animação de `serp ws`.

**Detecção da soltura do Alt.** Dois mecanismos: (a) o evento `KeyRelease` com keysym de Alt/Meta; (b) uma salvaguarda: depois de 400 ms, se `query_keymap` mostra o Alt solto e nenhum evento chegou, confirma sozinho (evita ficar preso se o release se perder). Os keycodes 64 (Alt_L) e 108 (Alt_R) são os do layout padrão; se `query_keymap` falhar, assume Alt apertado.

**Layout.** Largura do cartão: entre 150 e 280 px, conforme a quantidade de janelas e a largura do monitor; quando não cabem, a faixa rola suavemente (`scroll` com interpolação de 0,35) para manter o cartão escolhido à vista.

**Depuração.** `SERP_SWITCHER_DEBUG=1` imprime a lista e o resultado em stderr.

### 3.3 Troca animada (`ws.rs`)

A animação em si é do **picom**: `serp ws` apenas **marca** as janelas com a propriedade X `_PICOM_SLIDE` (`1` = avançando, `2` = voltando) antes de trocar, e as regras do picom animam na direção certa (veja `motion.rs` e o manual da sessão).

**Quando anima** (`run`):

```
animate = appearance.animations && motion.workspace && picomx::detect() == Flavor::Stock
```

O fork `picom-ftlabs` só anima "tags", então com ele a troca é direta. O mesmo teste decide se o `sxhkdrc` gerado usa `serp ws` ou `bspc` (`keybinds.rs`, variável `slide`).

**Sequência de uma troca:**

1. **Roda do mouse** (`--drop-late`): no máximo uma troca a cada `WHEEL_GAP_MS = 140` ms (arquivo `serp-wsDISPLAY.wheel` em `$XDG_RUNTIME_DIR`).
2. **Fila:** trava de arquivo exclusiva (`serp-wsDISPLAY.lock`, `File::lock`); trocas simultâneas esperam em ordem.
3. **Intervalo:** `gap` = `motion.workspace_gap_ms` se > 0; senão duração do deslize + 60 ms. `plan_wait(fired, now, invoked, gap, 500)` devolve `(espera_ms, anima?)`: a espera é sempre honrada (iniciar um deslize sobre outro o embaralharia); se o tempo na fila + espera passar de **500 ms**, a troca ocorre **sem animação**. Com `--drop-late`, o que não cabe é descartado.
4. **Destino:** `bspc query -D -d ^N | next.local | prev.local`; se vazio ou igual ao atual, nada a fazer.
5. **Marcação**, somente se os dois workspaces estão **no mesmo monitor**: coleta as janelas de ambos (`.window.!hidden.!sticky`, ou seja, ocultas e *sticky* ficam de fora) e as marca com `xprop`, em paralelo, com a direção calculada por `direction(order, cur, target)`.
6. **Pausa do wallpaper em vídeo:** se `vidwall::running()`, chama `vidwall::freeze_for(duração + 0,5 s)`.
7. **Margem** `motion.workspace_settle_ms` (limitada a 300 ms): o X entrega a marca ao picom antes do `unmap`, mas o picom só reavalia as regras depois; sem esperar, o deslize pode falhar ou sair ao contrário.
8. **Miniaturas:** se `overview.thumbnails`, `overview::cache_current()`.
9. `bspc desktop -f ALVO`; com `--move`, a janela em foco é primeiro enviada ao destino (`bspc node ID -d ALVO`) e depois refocada.
10. **Limpeza agendada** (`schedule_cleanup`): um processo `setsid sh -c` espera a duração + 0,3 s e remove `_PICOM_SLIDE` das janelas (senão janelas abertas depois também deslizariam). Só a troca **mais recente** limpa (compara um nonce no arquivo `serp-ws-pendingDISPLAY`), e limpa tudo, para rajadas não cortarem o deslize. No fim executa `pkill -CONT -x mpv`.

**Pausa do vídeo** (`vidwall.rs`): `freeze(true)` envia `SIGSTOP` aos processos `mpv` cuja linha de comando contém `-wid` (os do wallpaper); `freeze_for` agenda `SIGCONT` num processo separado, de modo que o vídeo nunca fica parado se algo falhar. Motivo (comentário no código): o vídeo competia com o picom pela GPU e a animação travava.

**Sem marcação:** se nada foi marcado e há marcas velhas, `clear_stale()` as remove antes, para a troca não herdar a direção da anterior.

**Caso especial `--move` sem deslize:** usa o movimento atômico `bspc node ID -d ALVO --follow` e retorna **sem** chamar `cache_current` (nesse caminho nenhuma miniatura nova é gravada).

## 4. Arquivos, estado e cache

| Caminho | Quem escreve | Conteúdo |
|---|---|---|
| `~/.cache/bspwm-serp/ws-thumbs/<id>.png` | `overview::save_thumb` (via `ws.rs` e a própria visão geral) | miniatura PNG (≤ 520 px de largura) de cada janela; `<id>` é o id decimal do nó do bspwm |
| `$XDG_RUNTIME_DIR/serp-overview.pid` | `overview::run` | alternância abrir/fechar |
| `$XDG_RUNTIME_DIR/serp-wsDISPLAY.lock` | `ws::run` | trava da fila de trocas |
| `$XDG_RUNTIME_DIR/serp-wsDISPLAY.fired` | `ws::run` | instante (ms) da última troca animada |
| `$XDG_RUNTIME_DIR/serp-wsDISPLAY.wheel` | `ws::run` | instante da última troca da roda |
| `$XDG_RUNTIME_DIR/serp-ws-pendingDISPLAY` | `ws::schedule_cleanup` | nonce + janelas ainda marcadas |

`DISPLAY` é normalizado (`:`, `.`, `/` viram `_`). Se `XDG_RUNTIME_DIR` não existir, usa-se `/tmp`.

**Privacidade.** O cache contém imagens do conteúdo das janelas. Para não gravá-las, desligue `overview.thumbnails`. Atenção: a **visão geral** continua gravando as miniaturas do workspace em foco ao abrir (`save_thumb` em `run_inner`), mesmo com a opção desligada; o que a opção desliga é a gravação feita por `serp ws` ao trocar. Apague a pasta quando quiser: `rm -r ~/.cache/bspwm-serp/ws-thumbs`.

**Limpeza.** Os PNGs de janelas fechadas são apagados no próximo `cache_current()`; só ele faz essa limpeza.

## 5. Configuração e personalização

### 5.1 `[overview]` (`struct Overview`, `config.rs`)

| Campo | Padrão | Faixa (schema) | Efeito |
|---|---|---|---|
| `overview.columns` | `5` | 1–10 | workspaces por linha na grade |
| `overview.thumbnails` | `true` | bool | `serp ws` guarda miniaturas ao sair do workspace |

### 5.2 `[motion]` relevantes para `serp ws`

| Campo | Padrão | Faixa (schema) | Efeito |
|---|---|---|---|
| `appearance.animations` | `true` | bool | chave geral das animações |
| `motion.workspace` | `true` | bool | liga o deslize (e as teclas passam por `serp ws`) |
| `motion.workspace_ms` | `300` | 40–1500 | duração |
| `motion.workspace_style` | `slide` | `slide`, `slidevert`, `slidefade`, `slidevertfade`, `zoom`, `fade` (conforme a descrição no schema) | estilo |
| `motion.workspace_curve` | veja `config.rs` | `follow` ou nome de curva | curva do deslize |
| `motion.workspace_gap_ms` | `0` | 0–1500 | intervalo mínimo; `0` = duração + 60 ms |
| `motion.workspace_settle_ms` | `60` | 0–300 | pausa entre marcar e trocar |

Os presets de animação alteram alguns desses valores (por exemplo `workspace_ms = 220` num deles; veja `apply_motion_preset` em `config.rs`). Os perfis de desempenho também os limitam (veja [13](13-perfis-horario-noturno.md)).

### 5.3 Modificar o código

- **Mudar quantas janelas entram no cache:** o `.take(10)` em `overview::cache_current`.
- **Mudar a resolução das miniaturas:** constante `THUMB_W` em `overview.rs`.
- **Mudar o intervalo da roda:** `WHEEL_GAP_MS` em `ws.rs`.
- **Mudar o limite de fila (500 ms):** o último argumento de `plan_wait` em `ws::run`.
- **Mudar o tamanho dos cartões do Alt+Tab:** `clamp(150.0, 280.0)` e as proporções (`card_w * 0.62`) em `switcher::run` e `switcher::draw`.
- **Mudar atalhos:** `serp/src/keybinds.rs` (binds `switcher`, `switcher_rev`, `overview`, `ws_*`), depois `serp apply`.
- **Ignorar mais classes no Alt+Tab:** o filtro `w.class != "Eww"` em `switcher::run`.

Após qualquer mudança: `cd serp && cargo build --release`.

## 6. Instalação e dependências

Estas peças fazem parte do componente **`nucleo`** (não há componente próprio). Elas precisam de:

| Programa | Para quê |
|---|---|
| `bspwm` (`bspc`) | estado (`wm -d`), foco, mover janelas |
| `picom` v13 (Stock) | o deslize animado; o fork `picom-ftlabs` não anima o `serp ws` |
| `xprop` | marcar/limpar `_PICOM_SLIDE` |
| `mpv` + `xwinwrap` | só para o wallpaper em vídeo (componente `wallpaper`) |
| servidor X com extensão RandR | monitores |

```bash
./install.sh --component nucleo --check
./install.sh --component nucleo --deps
```

Pacotes por distro: [05-instalacao.md](05-instalacao.md).

## 7. Solução de problemas

| Sintoma | Causa provável | O que fazer |
|---|---|---|
| Visão geral/Alt+Tab mostram só a letra da classe em workspaces escondidos | nunca houve troca por `serp ws` com `overview.thumbnails = true`, ou a janela foi aberta e o workspace trocado por outro meio (`bspc` direto) | troque de workspace usando as teclas do Nori; confirme `overview.thumbnails` |
| A miniatura está velha | ela é de quando você saiu do workspace | é a limitação de projeto: não há captura ao vivo de janelas desmapeadas |
| Miniatura nunca existe para a janela que moveu com `--move` sem deslize | esse caminho não chama `cache_current` | aceite ou ative a animação |
| Alt+Tab não abre / abre e some | o grab do teclado falhou (`não consegui capturar o teclado`) ou o Alt foi solto antes | repita; rode `serp switcher` num terminal com `SERP_SWITCHER_DEBUG=1` |
| Alt+Tab fica preso | release do Alt perdido | a salvaguarda de 400 ms resolve; `Esc` cancela |
| Alt+Tab só alterna entre duas janelas | toque rápido (esperado) | segure o Alt |
| Deslize não acontece | `appearance.animations` ou `motion.workspace` desligados, picom não é o v13 (fork), perfil Bateria/Apresentação ativo | `serp motion status`, `serp mode status` |
| Deslize na direção errada / falha às vezes | picom reavaliou as regras depois do `unmap` | aumente `motion.workspace_settle_ms` (máx. 300) |
| Troca "escorrega" por vários workspaces com a roda | fila acumulada | a rota `--drop-late` já descarta; aumente `motion.workspace_gap_ms` |
| Janelas abertas depois também deslizam | marca `_PICOM_SLIDE` não foi limpa | `xprop -id ID -remove _PICOM_SLIDE`; normalmente o `schedule_cleanup` limpa sozinho |
| Wallpaper em vídeo ficou parado | `SIGCONT` não chegou | `pkill -CONT -x mpv` |
| Arrastar na visão geral não move | soltou na mesma célula, ou o `bspc node -d` falhou | solte numa célula diferente |

## 8. Testes e desenvolvimento

**Testes unitários** (sem X nem bspwm):

| Módulo | Teste | Garante |
|---|---|---|
| `overview.rs` | `workspaces_do_monitor_certo_com_geometria_relativa` | `parse_desks`: monitor correto, floating usa `floatingRectangle`, hidden ignorada, workspace vazio |
| `overview.rs` | `grade_cabe_na_tela_sem_sobrepor` | `grid`: células dentro da tela, sem sobreposição, proporção do monitor |
| `switcher.rs` | `lista_as_janelas_na_ordem_de_uso` | ordem pelo `focusHistory`, sem repetição |
| `switcher.rs` | `workspace_vazio_e_historia_vazia_nao_quebram` | JSON incompleto |
| `ws.rs` | `direcao_pela_ordem_dos_workspaces` | `direction` |
| `ws.rs` | `pacing_espera_o_deslize_anterior_...` | `plan_wait` |
| `ws.rs` | `pendentes_juntam_sem_repetir_e_ignoram_o_id` | `merge_pending` |

```bash
cd serp && cargo test overview switcher ws
```

**Teste manual.** `SERP_WS_DEBUG=1 serp ws next` imprime fila, espera, anima e intervalo. `SERP_SWITCHER_DEBUG=1 serp switcher` lista as janelas e a escolha. Para inspecionar o cache: `ls ~/.cache/bspwm-serp/ws-thumbs`. Para testar `parse_desks` com dados reais: `bspc wm -d | jq '.monitors[].desktops[].name'`.

**Armadilhas**

- `bspc` devolve ids em hexadecimal (`0x00A00007`); os nomes dos PNGs usam o id **decimal**.
- Os testes de `parse_desks` e `parse_windows` usam JSON mínimo; novos campos do bspwm precisam ser tratados com `["campo"].as_*()` tolerante a `null`.
- Os keycodes 64/108 do Alt são fixos no `switcher`; layouts incomuns podem exigir ajuste.
- A visão geral e o Alt+Tab capturam o teclado: se falharem no meio, o grab é liberado quando o processo morre.

### Inconsistência de documentação no código

O comentário de cabeçalho de `switcher.rs` diz que miniaturas de outros workspaces "mostram o ícone da classe e o número do workspace"; o código atual, porém, carrega a miniatura do cache (`overview::load_thumb`) e só cai para a **inicial da classe** quando não há arquivo. O número do workspace aparece no selo do cartão.

## Veja também

- [Sessão bspwm e atalhos](06-sessao-bspwm.md)
- [Barra eww (botão direito abre a visão geral)](07-barra-eww.md)
- [Perfis, horário e modo noturno](13-perfis-horario-noturno.md)
- [Wallpaper e vídeo animado](16-wallpaper-clipboard-capturas-fetch.md)
- [Configuração (settings.toml)](03-configuracao.md)
- [Referência de arquivos](17-referencia-de-arquivos.md)
- [Solução de problemas](18-solucao-de-problemas.md)
