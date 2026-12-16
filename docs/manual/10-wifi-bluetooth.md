# Seletores de Wi-Fi e Bluetooth

Dois painéis gráficos pequenos, gerados pelo mesmo código (`serp/src/netpick.rs`), listam redes Wi-Fi e dispositivos Bluetooth e permitem conectar, desconectar, parear, esquecer e ligar/desligar o rádio. São abertos com `serp net wifi` e `serp net bt`.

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

![Seletor de Wi-Fi](../screenshots/wifi.jpg)
![Seletor de Bluetooth](../screenshots/bluetooth.jpg)

---

## 1. Visão geral

```
┌────────────────────────────────────┐
│ 󰖩  Wi-Fi                  󰑐  (●━) │  cabeçalho: título, "N encontrados" / "Procurando…",
│    5 encontrados                   │  ↻ procurar de novo, interruptor do rádio
├────────────────────────────────────┤
│ 󰤨 MinhaRede              󰆴        │  ativa (cor primária), salva (lixeira = esquecer)
│   WPA2 · salva                     │
│ 󰤢 Cafe                    󰌾        │  protegida e desconhecida (cadeado)
│   WPA2                             │
│ ┌ Senha de Cafe…  ● ● ● ┐          │  campo de senha, só aparece ao ativar uma rede nova
│ 󰤟 Aberta                          │
│   aberta                           │
│        Conectando a Cafe…          │  rodapé: status da última ação (6 s)
└────────────────────────────────────┘
```

- **Wi-Fi:** redes ao alcance com sinal e cadeado; conecta com um clique (redes salvas e abertas na hora; novas pedem a senha no próprio painel), desconecta, esquece e liga/desliga o rádio.
- **Bluetooth:** dispositivos conhecidos e os que aparecem na busca; conecta, desconecta, pareia (pareia + confia + conecta), esquece, liga/desliga o adaptador.
- Usa só `nmcli` e `bluetoothctl`. Tudo que demora roda em threads; a janela nunca trava esperando um comando.
- **Estado de teste:** a leitura/parsing tem testes unitários; **conectar e parear de verdade não foram testados de ponta a ponta pelo autor** (ver seção 8).

## 2. Como usar

Formas de abrir:

| De onde | Ação |
|---------|------|
| barra (ícone de rede / Bluetooth) | clique: `setsid -f serp net wifi` / `setsid -f serp net bt`; clique direito: liga/desliga o rádio (`scripts/toggle.sh wifi\|bt`) |
| central de controle | clique no **›** do cartão ou clique direito no cartão ([08-central-de-controle.md](08-central-de-controle.md)) |
| terminal | `serp net wifi` · `serp net bt` (aceita também `wi-fi` e `bluetooth`) |

Abrir de novo o mesmo seletor o fecha. Abrir o outro tipo fecha o primeiro (só um por vez).

Mouse e teclado:

| Entrada | Efeito |
|---------|--------|
| clique numa linha / `Enter` | **ativa**: desconecta se conectada; conecta se conhecida ou aberta; senão pede senha (Wi-Fi) ou pareia (Bluetooth) |
| clique na lixeira (últimos 40 px da linha, só em itens salvos/pareados) / `Delete` | esquece a rede / remove o dispositivo |
| interruptor (canto superior direito) | liga/desliga o rádio e, ao ligar, inicia a busca |
| ↻ | nova busca |
| `↑`/`↓`, `Tab`/`Shift+Tab` | movem a seleção (passar o mouse também seleciona) |
| roda do mouse | rola a lista (7 linhas visíveis) |
| `Esc` | fecha (ou cancela o campo de senha) |
| clique fora | fecha |

No campo de senha: digite (aparece `●`, até 28 pontos na tela), `Backspace` apaga, `Enter` conecta, `Esc` cancela. Não há colar com o mouse/teclado: só caracteres digitados.

Ordem da lista: **ativo primeiro, depois conhecidos, depois por sinal** (Wi-Fi) ou **por nome, sem distinguir maiúsculas** (Bluetooth).

## 3. Como funciona por dentro

### 3.1 Módulo e tipos

| Item | Função |
|------|--------|
| `Kind { Wifi, Bt }` | qual seletor |
| `Item` | linha da lista: `id` (SSID ou MAC), `name`, `sub`, `icon`, `active`, `known`, `secure` |
| `Ev` | mensagens das threads para a janela: `List(items, ligado)`, `Status(texto)`, `Scanning(bool)` |
| `Hit` | `Power`, `Scan`, `Row(i)`, `Forget(i)` |
| `App` | janela X11, superfície, lista, seleção, rolagem, `pw_row`/`pw` (campo de senha), canais |

Constantes: `W = 380`, `HEAD_H = 62`, `ROW_H = 54`, `ROWS = 7`, `FOOT_H = 34`.

### 3.2 Leitura

Uma thread chama `read(kind)` imediatamente e depois a cada **2500 ms**, enviando `Ev::List`.

**Wi-Fi (`read_wifi`)**

| Comando | Para quê |
|---------|----------|
| `nmcli radio wifi` | rádio ligado se `enabled` (desligado → lista vazia) |
| `nmcli -t -f IN-USE,SSID,SIGNAL,SECURITY dev wifi list` | redes |
| `nmcli -t -f NAME,TYPE con show` | conexões salvas |

O modo terso (`-t`) separa campos por `:` e escapa `:` e `\` com barra invertida; `devtools::split_nm` desfaz o escape (por exemplo `Casa\: 5G` → `Casa: 5G`). `parse_wifi`:

- ignora linhas com menos de 4 campos ou SSID vazio;
- **uma linha por SSID**: SSIDs repetidos (vários pontos de acesso) colapsam, mantendo o sinal mais forte e marcando ativo se algum for `*`;
- `secure` = coluna de segurança não vazia e diferente de `--`; o subtítulo mostra o último termo da segurança (por exemplo `WPA2`) ou "aberta", mais " · salva";
- "salva" = existe conexão cujo **nome** é igual ao SSID e cujo tipo contém `wireless` ou é `wifi`. Limitação: perfis renomeados (nome ≠ SSID) são tratados como desconhecidos;
- ícone por faixa de sinal (`signal_icon`: 0–19, 20–39, 40–59, 60–79, 80+).

**Bluetooth (`read_bt`)**

| Comando | Para quê |
|---------|----------|
| `bluetoothctl show` | adaptador ligado se contém `Powered: yes` |
| `bluetoothctl devices` | todos os dispositivos conhecidos pelo BlueZ (inclui os descobertos na busca) |
| `bluetoothctl info MAC` (um por dispositivo) | `Paired`, `Connected`, `Icon`, `Battery Percentage` (`parse_bt_info`) |

Dispositivos "anônimos" (o nome é só o MAC com `-` no lugar de `:`) são escondidos, a não ser que já estejam pareados. Subtítulo: `Conectado · 80%` (com bateria), `Conectado`, `Pareado` ou `Disponível`. Ícone por `Icon` (`bt_icon`: headset/headphone, mouse, keyboard, phone, speaker/audio, gaming/joystick, computer). Observação de custo: cada atualização executa `1 + N` processos `bluetoothctl info`.

### 3.3 Ações (`activate`, `forget`, `toggle_power`, `submit_password`)

Todas passam por `run_status`: uma thread envia `Status("<rótulo>…")`, executa o comando (stdout/stderr capturados), mostra `"<rótulo>: ok"` ou a **primeira linha** do erro (60 caracteres) e, após 500 ms, relê a lista.

| Situação | Comando |
|----------|---------|
| Wi-Fi ativo → desconectar | `nmcli con down id SSID` |
| Wi-Fi salvo → conectar | `nmcli con up id SSID` |
| Wi-Fi aberto novo → conectar | `nmcli dev wifi connect SSID` |
| Wi-Fi protegido novo | abre o campo de senha; ao `Enter`: `nmcli --ask dev wifi connect SSID` com `senha\n` na **entrada padrão** |
| Wi-Fi esquecer | `nmcli con delete id SSID` |
| Wi-Fi ligar/desligar | `nmcli radio wifi on\|off` |
| Wi-Fi procurar | `nmcli dev wifi rescan` e espera 4 s |
| BT ativo → desconectar | `bluetoothctl disconnect MAC` |
| BT pareado → conectar | `bluetoothctl connect MAC` |
| BT novo → parear | `sh -c "bluetoothctl --timeout 25 pair M && bluetoothctl trust M && bluetoothctl --timeout 15 connect M"` |
| BT esquecer | `bluetoothctl remove MAC` |
| BT ligar/desligar | `bluetoothctl power on\|off` |
| BT procurar | `bluetoothctl --timeout 10 scan on` |

**Senha por stdin.** A senha nunca vai nos argumentos do processo (qualquer usuário a veria em `ps`): `submit_password` usa `nmcli --ask` e escreve `senha\n` no stdin do processo (`run_status` com `stdin: Some(..)`), fechando o stdin em seguida. A variável `pw` é movida (`mem::take`) e não é registrada em log. Que o `nmcli --ask` aceite a senha por um pipe (sem terminal) é uma premissa do código que **não foi validada de ponta a ponta**.

Pareamento: o código **não registra um agente** (`bluetoothctl agent`/`default-agent`); dispositivos que exigem confirmação de PIN/passkey podem falhar ou depender de um agente já ativo (por exemplo o do ambiente). Também, o MAC é interpolado em uma linha de `sh -c`; ele vem da saída do próprio `bluetoothctl`, mas vale sabê-lo ao modificar o código.

### 3.4 Busca (scan)

`start_scan(kind, tx)` roda em thread: envia `Scanning(true)`, executa o comando de busca (acima) e `Scanning(false)`. É chamado ao abrir, no botão ↻ e ao ligar o rádio. O texto do cabeçalho vira "Procurando…" durante a busca. No Bluetooth, `scan on` com `--timeout 10` dura 10 s; os dispositivos descobertos aparecem pela leitura periódica (a cada 2,5 s).

### 3.5 Redimensionamento automático (`fit`)

A janela é criada com a altura máxima (`HEAD_H + 7·ROW_H + FOOT_H + 4 + 44` = 522 px) e, a cada redesenho, `fit` ajusta para `HEAD_H + clamp(n, 3, 7)·ROW_H + FOOT_H + 4` (+ 44 px quando o campo de senha está aberto): recria a superfície cairo e chama `configure_window` com a nova altura. Com poucas redes a janela encolhe até o mínimo de 3 linhas.

### 3.6 Por que o painel abre com `setsid -f` a partir do eww

Quando o painel era filho direto do processo do eww, o eww encerrava o processo filho de longa duração (a janela abria e sumia). A correção está no commit `551e812` ("seletores de rede: abrem destacados do eww (setsid) e registram o motivo de fechar; confere cmdline antes de fechar outro painel"). Por isso as entradas em `eww/eww.yuck` e `serp/templates/eww.yuck.tpl` usam:

```
:onclick "setsid -f $HOME/.config/bspwm-serp/bin/serp net wifi"
```

`setsid -f` cria uma nova sessão e faz *fork*, de modo que o painel não pertence mais ao grupo de processos do eww. O mesmo padrão é usado nos painéis de energia, visão geral e mídia da barra. A central de controle abre os seletores com `Command::spawn` direto de `/proc/self/exe` e depois sai; o filho é adotado pelo `init` (não passou por esse problema por não ser filho do eww).

### 3.7 Instância única e janela

- Arquivos `$XDG_RUNTIME_DIR/serp-net-wifi.pid` e `serp-net-bt.pid` (ou `/tmp`). Na abertura, para `Kind::Wifi` e `Kind::Bt`, se o PID existe, `comm == "serp"` e a `cmdline` contém `net`, envia `SIGTERM`; se era o mesmo tipo, sai (alternância abre/fecha).
- Janela `override_redirect`, `WM_CLASS = serp-net / SerpNet`, monitor **primário** (ou o primeiro). Posição: ao lado da barra (`bar.position` = `left`/`right`, `y = my + 16`), ou no canto superior/inferior direito (`top`/`bottom`, `x = mx + mw − 380 − 14`), com deslocamento `bar.width + bar.margin + 10`.
- Captura teclado (até 100 tentativas de 20 ms) e ponteiro (apenas `BUTTON_PRESS` e `POINTER_MOTION`; não trata soltar de botão).

### 3.8 Log (`log`)

`~/.cache/bspwm-serp/net.log`, uma linha `HH:MM:SS mensagem` por evento. Se o arquivo passa de 32 768 bytes, é apagado e recomeça. Mensagens: `abriu Wifi|Bt`, `fechou: Esc`, `fechou: clique fora em X,Y (janela WxH)`, `outra chamada (Kind) fechou o painel Kind pid N`, `PÂNICO: …` (via `panic::set_hook`), `erro: …` e `saiu do laço`. Serve para entender por que o painel fechou sozinho.

## 4. Arquivos, estado e cache

| Caminho | Conteúdo |
|---------|----------|
| `~/.cache/bspwm-serp/net.log` | registro de abrir/fechar/erros (máx. ~32 KB) |
| `$XDG_RUNTIME_DIR/serp-net-wifi.pid`, `serp-net-bt.pid` | instância única |
| (NetworkManager / BlueZ) | perfis de Wi-Fi e pareamentos ficam com eles, não com o serp |

Nada é gravado em `settings.toml` nem em `~/.local/state/bspwm-serp`.

## 5. Configuração e personalização

Não há campos próprios no `settings.toml`. Dependências indiretas: `bar.position` (padrão `left`), `bar.width` (44), `bar.margin` (8), `fonts.ui` e a paleta do tema (`bg`, `surface`, `surface_hi`, `text`, `subtext`, `primary`, `on_primary`).

Como modificar (arquivo `serp/src/netpick.rs`, depois `cargo build --release` em `serp/`):

- **Tamanho:** `W` (largura), `ROWS` (linhas visíveis, também usado em `fit` e rolagem), `ROW_H`.
- **Intervalo de leitura:** `Duration::from_millis(2500)` na thread leitora de `run_inner`.
- **Duração da busca:** `sleep(4 s)` (Wi-Fi) e `--timeout 10` (Bluetooth) em `start_scan`.
- **Novo ícone de dispositivo Bluetooth:** acrescente um ramo em `bt_icon` (mapeia o campo `Icon:` do `bluetoothctl info`).
- **Nova ação (por exemplo "confiar"):** crie o método em `App` chamando `run_status(&self.tx, self.kind, "rótulo", "programa", args, None)` e ligue a uma tecla em `key` ou a um novo `Hit`.
- **Posição:** o `match s.bar.position.as_str()` em `run_inner`.

## 6. Instalação e dependências

Componente: **`rede`** ("seletores de Wi-Fi e Bluetooth"); comandos verificados: `nmcli bluetoothctl`.

```
./install.sh --components
./install.sh --component rede --deps
./install.sh --component rede --check
```

| Comando | Arch | Debian/Ubuntu | Fedora |
|---------|------|---------------|--------|
| `nmcli` | `networkmanager` | `network-manager` | `NetworkManager` |
| `bluetoothctl` | `bluez-utils` | `bluez` | `bluez` |

Também é preciso que os **serviços** estejam ativos (`NetworkManager.service`, `bluetooth.service`); o instalador não os habilita (não verificado em `install.sh` por esta documentação). A fonte `Symbols Nerd Font Mono` é necessária para os ícones.

## 7. Solução de problemas

| Sintoma | Causa | O que fazer |
|---------|-------|-------------|
| O painel abre e some | foi aberto como filho do eww (sem `setsid`), ou outra chamada fechou | confira `~/.cache/bspwm-serp/net.log`; a barra deve usar `setsid -f` (já usa nos arquivos gerados — rode `serp apply` se o `eww.yuck` estiver antigo) |
| `net.log` com "clique fora" logo após abrir | o clique que abriu foi entregue de novo à janela | use o log para ver as coordenadas; reabra |
| "Desligado" / "Ligue para ver os dispositivos" | rádio desligado | use o interruptor do painel |
| Lista de Wi-Fi vazia com rádio ligado | `nmcli` sem dispositivo Wi-Fi, ou busca em andamento | `nmcli dev wifi list` no terminal |
| Rede salva aparece sem "· salva" | nome do perfil ≠ SSID | renomeie o perfil (`nmcli con modify ... connection.id`) ou ajuste `parse_wifi` |
| Senha rejeitada ("Secrets were required"/mensagem do `nmcli`) | senha errada ou `nmcli --ask` não aceitou o pipe | veja a mensagem no rodapé; tente `nmcli dev wifi connect SSID --ask` à mão |
| Bluetooth não pareia | exige PIN/passkey (sem agente), dispositivo fora do modo de pareamento | ponha o aparelho em modo de pareamento; use `bluetoothctl` interativo para casos com PIN |
| Dispositivo some da lista | é anônimo (só MAC) e não pareado | aguarde o nome aparecer ou pareie pelo `bluetoothctl` |
| Rodapé mostra erro truncado | só a 1ª linha (60 caracteres) é exibida | repita o comando no terminal para ver a mensagem completa |
| Seletor não abre ("não consegui capturar o teclado") | outro painel com o teclado | feche-o |
| Barra: ícone de rede não muda | estado vem de `serp`/scripts da barra | veja [07-barra-eww.md](07-barra-eww.md) |

## 8. Testes e desenvolvimento

Testes unitários (`cargo test netpick` em `serp/`):

- `redes_wifi_sem_repetir_e_na_ordem`: usa saída `-t` do nmcli com escapes (`Casa\: 5G`), SSID repetido, SSID vazio, rede aberta e uma conexão VPN; confere ordem (ativa → salvas → sinal), `secure`, `known`, subtítulo "aberta".
- `dispositivos_bluetooth`: `parse_bt_info` (pareado, conectado, `Icon`, bateria `0x50 (80)` → 80), `bt_icon`, `signal_icon`.

Teste manual sem alterar o sistema: abra `serp net wifi`, observe a lista e feche com `Esc` (leitura e busca não mudam configuração). Para conferir o parsing, rode os comandos da seção 3.2 no terminal e compare.

**O que não foi testado de ponta a ponta pelo autor:** conectar a uma rede nova com senha (`nmcli --ask` por stdin), conectar/desconectar redes salvas, esquecer redes, pareamento Bluetooth real e remoção. O comportamento descrito para essas ações vem da leitura do código.

Armadilhas ao mexer:

- `known` usa o nome da conexão = SSID; mudar isso afeta ordenação e a lixeira.
- `hit` testa a lixeira (`x > W − PAD − 40`) antes da linha; mover o ícone exige mudar ali e no `draw`.
- O mouse só gera `BUTTON_PRESS`: botões que dependam de soltar não funcionam aqui.
- Qualquer `Command` síncrono na thread principal trava a janela; use `run_status`.

## Veja também

- [08-central-de-controle.md](08-central-de-controle.md) — cartões Wi-Fi/Bluetooth e o ›
- [07-barra-eww.md](07-barra-eww.md) — ícones de rede e `setsid -f`
- [09-audio-equalizador.md](09-audio-equalizador.md) — saída de áudio Bluetooth
- [05-instalacao.md](05-instalacao.md), [17-referencia-de-arquivos.md](17-referencia-de-arquivos.md), [18-solucao-de-problemas.md](18-solucao-de-problemas.md)
