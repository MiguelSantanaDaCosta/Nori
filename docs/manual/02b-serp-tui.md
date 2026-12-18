# O configurador interativo (TUI)

O configurador é o `serp` (ou `nori`) **sem argumentos**: uma interface de terminal feita com `ratatui` que edita o `settings.toml`, mostra uma
prévia ao vivo e, ao salvar (`s`), regera todos os arquivos e recarrega o que estiver rodando. Este manual explica como usá-lo, como ele é
organizado por dentro (`serp/src/tui.rs`, `serp/src/schema.rs`, `serp/src/preview.rs`, `serp/src/mock.rs`) e como adicionar uma aba, um grupo ou
um campo novo.

**Índice**

1. [Visão geral](#1-visão-geral)
2. [Como usar](#2-como-usar)
3. [Como funciona por dentro](#3-como-funciona-por-dentro)
4. [Abas especiais](#4-abas-especiais)
5. [Personalização e extensão](#5-personalização-e-extensão)
6. [Dependências](#6-dependências)
7. [Solução de problemas](#7-solução-de-problemas)
8. [Testes e desenvolvimento](#8-testes-e-desenvolvimento)
9. [Veja também](#veja-também)

![O configurador](../screenshots/tui-barra.jpg)

---

## 1. Visão geral

O configurador é a face "visual" do serp. Tudo que ele faz também existe na linha de comando ([02 serp CLI](02-serp-cli.md)): `serp get/set`
leem e gravam as mesmas chaves. A diferença é que a TUI **sabe quais chaves existem, quais valores aceitam e como mostrá-los**, porque lê a
tabela declarativa `SECTIONS` em `serp/src/schema.rs`.

Principais características:

- **Barra lateral agrupada**: quatro grupos (**Aparência**, **Desktop**, **Sistema**, **Gerenciar**), cada aba com um ícone Nerd Font.
- **A Nori na barra lateral**, com humor: normal, dormindo (Zzz) se você ficar 45 s sem tocar em nada, brava quando uma operação falha.
  Em terminais com protocolo de imagem (kitty/ghostty) ela aparece em alta resolução; nos demais, desenhada com meios-blocos (`▀▄`).
- **Navegação estilo vim** (`hjkl`, `gg`/`G`, contagens como `5j`, `Ctrl+d/u`, linha de comando `:`) **e** setas **e** mouse.
- **Interruptores** para opções ligar/desligar (`━━● ligado` / `●━━ desligado`) e setas `◀ valor ▶` para números e escolhas.
- **Busca global** (`/`): procura em todos os rótulos, chaves e textos de ajuda e leva direto ao campo.
- **Prévia ao vivo**: uma maquete da barra/launcher/canvas que muda conforme você edita, mais demonstrações animadas (Movimento) e um
  diagrama dos monitores.
- **Salvar e aplicar com `s`**, com marcação de "alterações não salvas" e confirmação ao sair.

![Busca global](../screenshots/tui-busca.jpg)

## 2. Como usar

Abra com `nori` num terminal, ou com `Super+,` (janela flutuante pelo `scripts/settings-term.sh`).

### 2.1 Navegação (setas, vim e mouse)

O configurador tem **dois painéis com foco**: a **barra lateral** (seções) e a **lista de campos**. O painel com foco tem a borda em negrito, e o
rodapé mostra `-- SEÇÕES --` ou `-- CAMPOS --`. Setas, teclas do vim e mouse funcionam juntos.

| Tecla | Ação |
|---|---|
| `j` `k` / `↓` `↑` | desce/sobe (nas **seções** troca de seção; nos **campos** troca de campo) |
| `h` `l` / `←` `→` | nos **campos**: muda o valor (números, escolhas, interruptores). Na **lateral**: `l`/`→`/`Enter` entram nos campos |
| `Esc` / `Backspace` | dos campos volta para a lateral; na lateral, `Esc` sai |
| `5j`, `3l`, `12G` | **prefixo numérico**: repete o movimento; `12G` vai à linha 12 |
| `gg` / `G` | primeira / última linha (ou seção, com o foco na lateral) |
| `Ctrl+d` `Ctrl+u` | meia página (10 linhas) para baixo/cima; `Ctrl+f` `Ctrl+b` = 20 linhas; `PageDown`/`PageUp` = 10 |
| `H` `L` · `gt` `gT` · `Tab` `Shift+Tab` · `]` `[` | seção anterior/seguinte (aceitam contagem: `3L`, `2gt`) |
| `Espaço` | liga/desliga um interruptor (em *Autostart*, liga/desliga a entrada) |
| `Enter` | edita: abre o seletor (fonte, tema, wallpaper, ícone, preset…) ou o campo de texto |
| `/` ou `g/` | **busca global** em todos os campos; `↑` `↓` escolhem, `Enter` vai, `Esc` cancela |
| `:` | **linha de comando** (veja abaixo) |
| `gl` / `g` + `l` | lista de todas as seções (com filtro por digitação) |
| `F1`…`F12` | pula para a seção de mesmo número |
| `r` | volta o campo ao valor padrão (na aba Atalhos, o atalho ao padrão) |
| `u` · `Ctrl+R` | **desfaz** · **refaz** a última operação (só na navegação; nos campos de texto as letras são do texto; `Ctrl+U` continua rolando) |
| `p` | liga/desliga o painel de prévia |
| `s` | **salva e aplica** (o mesmo que `:w`) |
| `q` / `Ctrl+C` | sai (pergunta se houver alterações não salvas) |
| `dd` | nas listas (*Autostart*, *Regras de apps*, *Presets*), apaga o item (o `d` sozinho espera a segunda tecla, para não apagar sem querer) |

> Os dígitos agora são **contagens**, como no vim; o atalho antigo "tecla 1…9 pula para a seção" foi substituído por `gt`, `:tab nome`,
> `gl`, `F1`…`F12` e a busca. O `0` sozinho ainda vai para a 10ª seção.

**Linha de comando (`:`)** — aparece na última linha da tela:

| Comando | O que faz |
|---|---|
| `:w` | salva e aplica |
| `:q` | sai (pergunta se houver alterações) · `:q!` sai e descarta · `:wq` / `:x` salva e sai |
| `:set caminho valor` | altera qualquer chave, como `serp set` (ex.: `:set bar.position top`) |
| `:get caminho` | mostra o valor atual de uma chave |
| `:tab nome` | vai à seção cujo nome começa com/contém o texto (ex.: `:tab barra`) |
| `:N` | vai à linha N da lista atual |
| `:help` | resume os comandos |

**Mouse**

| Gesto | Efeito |
|---|---|
| clicar numa seção | escolhe a seção e passa o foco para os campos |
| clicar numa linha de campo | seleciona a linha |
| clicar em `◀` / `▶` | diminui / aumenta o valor (números e escolhas) |
| clicar no interruptor | liga/desliga |
| clicar no valor de um texto/seletor, ou **duplo clique** em qualquer linha | edita (equivale a `Enter`) |
| roda do mouse sobre os campos | move a seleção de 3 em 3 linhas |
| roda do mouse sobre a lateral | troca de seção |

No rodapé aparece, sempre, a **ajuda do campo selecionado** (o texto `help` do `Field`); abaixo dela, a última mensagem de status
(`✓` verde = deu certo, `✗` vermelho = erro), a linha de atalhos do foco atual e, entre colchetes, o **prefixo pendente** (`[5]`, `[g]`, `[d]`).

**Como funciona por dentro (navegação)** — em `serp/src/tui.rs`: `App::key_browse` trata contagem (`count`), sequências de duas teclas
(`pending`: `gg`, `gt`, `gT`, `gl`, `dd`), o foco (`focus_side`) e a linha de comando (`Mode::Cmd`, executada por `App::run_cmd`); o que não é
navegação cai em `key_browse_classic` (teclas específicas das abas especiais, como `m e x i a r` em *Monitores*). O mouse usa
`main_state`/`main_area`/`main_direct` (a lista de campos guarda o deslocamento para o clique achar a linha) e `side_rows`/`side_list` (a lateral).
Em abas cuja lista tem cabeçalhos (*Atalhos*, *Regras de apps*, *Monitores*), o clique só muda o foco; use o teclado para escolher a linha.

### 2.2 Edição de valores por tipo

| Tipo (`Kind` em `schema.rs`) | Como edita | Como aparece |
|---|---|---|
| `Bool` | `←` `→` ou `Espaço` | `━━● ligado` (verde) / `●━━ desligado` (cinza) |
| `Int { min, max, step }` | `←` `→` mudam de `step` em `step` | `◀ 28 px ▶` |
| `Choice(&[..])` | `←` `→` percorrem as opções | `◀ top ▶` |
| `Text` / `Time` / `Bezier` | `Enter` abre uma linha de texto (validada ao confirmar) | o texto |
| `Font`, `Theme`, `Wallpaper`, `IconTheme`, `Icon` | `Enter` abre um seletor filtrável | o nome atual |
| `NightPreview`, `ClipClear`, `ClipStats`, `InstallFonts` | `Enter` executa a ação | texto de ação |

Campos **dependentes** (`needs: (caminho, valor)` em `schema.rs`) aparecem esmaecidos com `(inativo)` quando a condição não vale; por exemplo,
*colunas* só vale com *estilo da lista = grade*.

### 2.3 Presets na TUI

Campos de **estilo pronto** (`bar.preset`, `notifications.preset`, `launcher.preset`, `motion.preset`) trocam vários valores de uma vez. Depois
que você muda qualquer valor coberto pelo preset, o campo mostra `(personalizado)`.

## 3. Como funciona por dentro

```
            serp/src/schema.rs                       serp/src/config.rs
   SECTIONS: &[Section{name, fields}]           struct Settings (serde, #[serde(default)])
   Field{path,label,kind,unit,help,needs}  ───►  Settings::get(path) / set(path, valor)
   GROUPS / group_of / tab_icon / search         (set aplica presets, valida, reescreve)
                  │                                              ▲
                  ▼                                              │
            serp/src/tui.rs  ─────────────────────────────────────┘
   App { s: Settings, saved: Settings, tab, sel[tab], mode, status, prev, ... }
   laço: ratatui::init → draw(Frame) → event::poll(60 ms) → on_key/on_mouse → draw …
                  │
                  ├── preview.rs : thread que renderiza fonte/wallpaper (ratatui-image: kitty ou halfblocks)
                  └── mock.rs    : maquetes (Mock, MotionDemo, MonitorsMock) desenhadas com cores da paleta
```

### 3.1 O estado (`App`)

- `s` é o `Settings` em edição; `saved` é a cópia do último salvamento. `dirty()` compara os dois: é o que acende **"● alterações não
  salvas"** e dispara a confirmação ao sair.
- `tab` é o índice da aba; `sel[tab]` guarda **a linha selecionada de cada aba** (voltar a uma aba lembra onde você estava).
- `mode` é uma máquina de estados (`enum Mode`): `Browse` (navegação), `Text` (linha de texto), `Pick` (lista filtrável), `Search` (busca
  global), `KeyFind` (busca só na aba Atalhos), `Capture` (captura de atalho de teclado), `ConfirmQuit`, `ConfirmClip` e `DisplayConfirm` (confirmação com contagem regressiva
  para mudanças de tela).
- Todo evento passa por `App::on_key`/`on_mouse`; o desenho acontece em `App::draw` → `draw_main` (lista de campos) e `draw_footer`.

### 3.2 A barra lateral agrupada

`schema.rs` define a navegação:

- `SECTIONS` é a lista de abas de configuração, **na ordem em que aparecem** (as abas de um mesmo grupo ficam juntas).
- `GROUPS: &[(nome, ícone)]` são os quatro grupos; `group_of(nome_da_aba)` diz a qual grupo cada aba pertence (as abas especiais caem em
  *Gerenciar*); `tab_icon(nome)` devolve o ícone.
- **Abas por grupo hoje**: *Aparência* (Aparência, Tema, Tema por horário, Fontes, Ícones, Temas dos apps, Movimento, Tela cheia) · *Desktop* (Barra, Canvas, Launcher, Notificações, Painel de mídia, Visão geral, Menu de energia, **Sons**, **Teclado**, **Tmux**, **Terminal / Apps**) · *Sistema* (Bloqueio, Perfis, Bateria, Modo noturno, Clipboard, Capturas, Telas, Clima, Dev) · *Gerenciar* (Atalhos, Presets, Autostart, Regras de apps, Monitores). Campos de cada aba: [03 §5](03-configuracao.md).
- `tab_count()` = `SECTIONS.len() + 5`; `tab_name(i)` resolve as 5 abas especiais finais (Atalhos, Presets, Autostart, Regras de apps, Monitores).

`App::draw` percorre `0..tab_count()`, insere uma linha de **cabeçalho** (`ÍCONE GRUPO`) cada vez que o grupo muda, e registra em
`side_rows: Vec<Option<usize>>` qual aba corresponde a cada linha (cabeçalhos = `None`). O clique do mouse usa esse mapa (`side_list` guarda
a área), então os cabeçalhos não são clicáveis. Um teste (`nav_tests::toda_aba_tem_grupo_e_icone`) garante que todas as abas têm grupo e
ícone e que **os grupos estão em ordem** (senão a lateral repetiria cabeçalhos).

### 3.3 A Nori da barra lateral

- Se a altura do terminal permite (≥ 38 linhas), a lateral reserva 12 linhas para o cartão da Nori.
- O humor vem de `mood`: `nori-grande-brava.png` se a última mensagem foi um erro; `nori-grande-sono.png` se `last_input` tem mais de 45 s;
  senão `nori-grande.png`. Esses PNG são gerados por `serp apply` em `generated/` (`apply.rs`, via `lockui/mascot.rs::render_portrait`).
- `Previews::mascot` (`preview.rs`) mostra o PNG **em resolução total** quando o terminal tem protocolo gráfico (detecção em `make_picker`:
  ghostty/kitty fora do tmux). Caso contrário, `mascot_lines` (em `tui.rs`) redimensiona a imagem e a desenha com meios-blocos (`▀`/`▄`, dois
  pixels por célula, com transparência).
- Para dormir sozinha, `App::tick` detecta a passagem dos 45 s e pede um redesenho; qualquer tecla/mouse atualiza `last_input`.

### 3.4 Busca global

`schema::search(consulta, máx)` divide a consulta em palavras (minúsculas) e devolve `(aba, campo)` para os campos em que **todas** as
palavras aparecem. A ordem é por relevância: acertos no **rótulo** primeiro; depois rótulo + nome da aba; depois o caminho (`bar.preset`); por
último o texto de ajuda. Dentro de cada nível vale a ordem das abas. `Mode::Search` desenha o popup e, no `Enter`, muda `tab` e `sel[tab]`.
Buscas vazias não listam nada.

### 3.5 Salvar e aplicar (salvamento recuperável, `txn.rs`)

Há três estados separados: o **rascunho** (`App.s`, o que você edita), o **último estado confirmado** (`App.saved`) e a configuração
**efetiva** (o plano gerado a partir do rascunho, com o perfil de desempenho e a agenda por cima). `save_apply` (`s`, `:w`, `:wq`) faz, em ordem:

1. **validação**: só erros NOVOS bloqueiam (um valor antigo fora da faixa não impede salvar outra coisa);
2. **plano sem efeitos** (`apply::plan`): paleta, arquivos gerados e a lista do que mudaria; nada é gravado (a única escrita é o cache de
   paletas do matugen, que é descartável). O wallpaper pendente entra no plano, mas só vira o atual **depois** da publicação;
3. **trava** (`flock` em `~/.local/state/bspwm-serp/save.lock`): um salvamento por vez; a base é **revalidada** com a trava na mão;
4. **conferência do `settings.toml`**: se ele mudou no disco desde que foi lido, **nada é gravado** e abre o diálogo *Edição externa*:
   `r` recarrega do disco (o seu rascunho vai para `backups/rascunho-<hora>.toml`), `d` mostra as diferenças, `s` sobrescreve (a versão do disco
   vai para o backup), `Esc` cancela;
5. **backup conferido** do `settings.toml` (se não der para copiar e reler, não salva) e dos arquivos que serão substituídos;
6. **publicação**: cada arquivo é gravado num temporário **na mesma pasta do destino** (permissão preservada, link simbólico válido mantido, link
   quebrado recusado), relido e publicado com `rename`; o `settings.toml` vai por último. Cada publicação entra num registro. Não se alega
   atomicidade entre pastas;
7. **se algo falhar** (preparo, backup, 2ª substituição, wallpaper): o registro é desfeito em ordem inversa, **sem sobrescrever** arquivo que
   foi editado por fora depois; o rascunho e o wallpaper pendente **ficam**, a mensagem diz a etapa e o caminho, e dá para tentar de novo. Se a
   reversão não conseguir restaurar algo, a mensagem lista os itens e a pasta `backups/txn-*` com as cópias é mantida;
8. só então **integrações e recarga** (`apply::finish`): sons, retratos, temas dos apps, serviços. Três resultados distintos na barra de status:
   *Salvo e aplicado*, *Salvo, mas a recarga falhou* (o disco está certo; `:w` repete **só** a recarga) e *NÃO salvo — falha na etapa «…»*;
9. relê a paleta (`load_palette`); se os monitores mudaram, passa pelo fluxo de confirmação de tela (`apply_display` → `Mode::DisplayConfirm`, 15 s).

Salvar de novo sem mudanças não regrava, não faz backup e não recarrega ("Nada a salvar"). Os atalhos de monitor (`m e x i a` na aba Monitores)
**não gravam nada antes**: aplicam e conferem pelos mesmos `display::apply`/`mismatches` da CLI e abrem a confirmação de 15 s; **Enter/s** persiste
só os monitores (o resto do rascunho continua sem salvar), **Esc/n** ou o prazo revertem só a tela e o disco nunca chegou a mudar. Se a gravação
falhar na confirmação, a tela volta ao estado anterior. Um `:w` com monitores alterados grava primeiro as outras edições com os monitores antigos e
só persiste os monitores ao confirmar a tela. O vigia independente (`display::start_confirm`) continua a contagem mesmo se a TUI for fechada ou morta,
e um temporizador antigo não desfaz um layout novo (token). `:wq` espera a conclusão e a confirmação de tela antes de sair e **não sai** se algo falhou.

### 3.5b Revisar e desfazer

Cada tecla ou clique que muda o rascunho (ou o wallpaper pendente) vira **uma** entrada do histórico (`edits.rs`; limite de **100** operações;
uma escolha de preset, a restauração de uma seção ou a troca de dois atalhos é uma operação só; navegar, rolar e cancelar não criam entradas).
`u` desfaz, `Ctrl+R` refaz; uma edição nova depois de desfazer limpa só a sequência de refazer. O rodapé mostra **N alteração(ões) não salva(s)**.

| Comando | O que faz |
|---|---|
| `:diff` | lista seção · propriedade · valor anterior → novo e os arquivos que o salvamento tocaria; `x`/`Enter` desfaz **só o item** selecionado |
| `:check` | valida tipos, faixas, dependências (campo alterado mas inativo, com o que ligar), conflitos de atalhos e programas que faltam, **sem** gravar nem executar nada |
| `:history` · `:history N` | lista os backups do `settings.toml` com a idade; `N` compara com o rascunho antes de carregar |
| `:restore N` | carrega o backup N (validado) **no rascunho**; só `:w` confirma e `u` desfaz |
| `:defaults` | restaura a seção atual ao padrão, mediante confirmação; as outras seções ficam |
| `:q` · `:q!` · `:wq` | sair (pergunta se há alterações) · descartar e sair · salvar, esperar e sair |

Campos privados (chave de API, localização, autostart, hooks) aparecem como «•••» no diff e nos rótulos do histórico.

### 3.6 Prévias

- `mock.rs::Mock` desenha uma maquete da barra, do launcher ou do canvas **com a paleta atual** e as opções em edição (posição, estilo,
  largura...).
- `mock.rs::MotionDemo` anima uma janela com as curvas da aba *Movimento* (a tela redesenha a cada quadro enquanto essa aba está aberta).
- `mock.rs::MonitorsMock` mostra o diagrama de monitores (aba *Monitores*), a partir de `display::plan`.
- Na aba *Presets*, a prévia é a do preset sob o cursor, com as cores do próprio preset.
- `preview.rs::Previews` renderiza em segundo plano (uma thread, canal `mpsc`) a amostra de **fontes** e de **wallpapers** (aplica o matugen
  para mostrar a paleta resultante) e as exibe via `ratatui-image`.

## 4. Abas especiais

| Aba | O que é | Teclas próprias |
|---|---|---|
| **Atalhos** | todos os atalhos do `keybinds::BINDS`, por grupo; mostra conflitos (`⚠ conflito`) e os que você alterou | `Enter` abre o diálogo de captura em **um passo só**: `1`–`4` ligam Super/Ctrl/Alt/Shift, a primeira tecla pressionada fecha o atalho (Ctrl/Alt/Shift informados pelo terminal entram sozinhos), `Backspace` limpa os modificadores, `Ctrl+E` digita a combinação à mão (sintaxe sxhkd). O diálogo mostra atual/padrão e o resultado; teclas comuns sem modificador são recusadas. O rodapé nomeia o atalho em conflito. `/` busca atalhos por ação, grupo ou combinação (`Enter` vai até ele). `r` restaura o padrão |
| **Presets** | presets de visual e perfis completos (embutidos + os seus) | `Enter` carrega (sem salvar), `n` salva o visual como preset, `N` salva TUDO como perfil, `d` apaga os seus |
| **Autostart** | comandos que rodam no login do bspwm | `n` novo, `Enter` edita, `d` apaga, `Espaço` liga/desliga |
| **Regras de apps** | opacidade/estado/workspace por classe de janela | `n` nova, `Enter` edita, `d` apaga (formato `Classe \| opacidade \| estado \| workspace`) |
| **Monitores** | layout de telas e projetor | `Enter` edita um monitor, `m` espelha, `e` estende, `x` só externo, `i` só interna, `a` aplica, `r` detecta de novo |

Mudanças de tela passam por `Mode::DisplayConfirm`: se você não confirmar em alguns segundos (`s`), a configuração anterior volta sozinha,
para não deixar a tela inutilizável.

## 5. Personalização e extensão

### 5.1 Adicionar um campo a uma aba existente

1. `serp/src/config.rs`: adicione o campo à struct da seção (as structs já têm `#[serde(default)]`) e ao `Default`.
2. `serp/src/schema.rs`: acrescente um `f!("secao.campo", "Rótulo", Tipo, "unidade", "ajuda"[, ("outra.chave", "valor")])` na `Section`
   correspondente. O sexto argumento opcional é a dependência (`needs`).
3. Use o valor onde precisar (`render.rs`, o módulo da funcionalidade).
4. `cargo build --release && cargo test --release`; abra `nori`, o campo já aparece (e já é achado pela busca).

### 5.2 Criar uma aba nova

1. Crie a struct de configuração e o campo em `Settings` (como acima).
2. Em `schema.rs`, adicione `Section { name: "Minha aba", fields: &[ ... ] }` na posição desejada de `SECTIONS` (as abas do mesmo grupo devem ficar
   seguidas).
3. Declare o grupo em `group_of` (por nome) e o ícone em `tab_icon`. Sem isso o teste `toda_aba_tem_grupo_e_icone` falha.
4. Documente a aba em [03 Configuração](03-configuracao.md).

### 5.3 Criar um grupo novo

Acrescente `(nome, ícone)` a `GROUPS` e devolva o novo índice em `group_of`. Lembre que **a ordem dos grupos em `SECTIONS` precisa ser
crescente** (o teste confere).

### 5.4 Mudar o visual da TUI

- Interruptor: `value_text` em `tui.rs` (ramo `Kind::Bool`).
- Largura da lateral e altura da Nori: em `App::draw` (`Constraint::Length(30)` e `art_h`).
- Tamanho/estilo da Nori: `mascot_lines(arquivo, colunas, linhas)` e `Previews::mascot`.
- Humores: a escolha de `mood` em `App::draw` e o limite de 45 s em `App::tick`.

## 6. Dependências

A TUI não exige nada além do próprio `serp`. Opcionais:

- **Terminal com protocolo de imagem** (ghostty, kitty) para a Nori e as prévias de wallpaper em alta resolução; nos demais, usa meios-blocos.
- **Nerd Font** para os ícones das abas.
- `xrandr` para a aba *Monitores*; `matugen` para a prévia de cores de wallpapers.

Instalação: nenhuma etapa própria (`./install.sh` já compila o serp). Veja [05 Instalação](05-instalacao.md).

## 7. Solução de problemas

| Sintoma | Causa provável | O que fazer |
|---|---|---|
| Quadrados estranhos no lugar da Nori | terminal sem suporte ao protocolo gráfico, mas detectado como kitty/ghostty (por exemplo, variáveis `GHOSTTY_*` herdadas) | abra num terminal compatível ou rode com `env -u GHOSTTY_RESOURCES_DIR -u TERM_PROGRAM nori` |
| Ícones das abas viram retângulos | falta uma Nerd Font | instale `ttf-jetbrains-mono-nerd` / `ttf-nerd-fonts-symbols-mono` |
| `s` salva mas "sem sessão bspwm ativa" | o serp está rodando fora de uma sessão bspwm (SSH, TTY) | os arquivos são gerados; o recarregamento de processos é pulado fora da sessão |
| Tela escura depois de mudar monitores | resolução/posição inválida | espere a contagem regressiva: a configuração anterior volta sozinha; ou `serp display internal` |
| Aba "nova" não aparece | faltou registrar em `SECTIONS`/`group_of`/`tab_icon` | veja a receita 5.2; rode `cargo test` |

## 8. Testes e desenvolvimento

- `schema.rs::nav_tests`: toda aba tem grupo e ícone; grupos em ordem; busca (rótulo, caminho, ajuda, várias palavras, limites, consulta vazia).
- `config.rs`: testes de presets (`launcher_preset_tests`, `bar_notif_preset_tests`).
- `txn.rs`: injeção de falhas em cada passo (backup, preparo, 2ª substituição, reversão, wallpaper, recarga), edição externa, link simbólico, trava.
- `tui/regressoes.rs` (`cargo test tui::regressoes`): comandos, eventos e persistência direto no `App`, em perfis temporários, sem `DISPLAY`
  (obstáculo em `generated/`, edição externa, `:wq`, reversão de tela sem gravar o resto, atalhos, busca, histórico, `:diff`, `:check`, `:history`).
  Não medem o desenho das telas.
- `keybinds.rs`/`edits.rs`: análise de combinações (ordem dos modificadores, `{1-9,0}`, limite de expansão, sintaxe avançada), busca, troca, diff e histórico.
- Para conferir o desenho à mão num X isolado:

```bash
Xvnc :9 -geometry 1700x1000 -depth 24 -SecurityTypes None -localhost yes -rfbport 5969 &
DISPLAY=:9 SERP_NO_RELOAD=1 alacritty -e ./bin/serp &      # SERP_NO_RELOAD=1: nenhum processo é recarregado
DISPLAY=:9 import -window root tui.png
```

Armadilhas: `SERP_NO_RELOAD=1` evita reiniciar serviços da sessão real ao salvar durante testes; sem um gerenciador de janelas no X de teste o
teclado não tem foco (use `xdotool windowfocus`).

## Veja também

- [02 serp (CLI)](02-serp-cli.md) — os mesmos campos pela linha de comando
- [03 Configuração](03-configuracao.md) — todas as chaves
- [04 Desenvolvimento](04-desenvolvimento.md) — receitas para estender o serp
- [01 Arquitetura](01-arquitetura.md)
