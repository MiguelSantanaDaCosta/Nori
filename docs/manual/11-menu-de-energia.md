# Menu de energia

O menu de energia é um painel gráfico próprio do Nori (`serp power`) com seis cartões: bloquear, suspender, hibernar, encerrar a sessão, reiniciar e desligar. A mascote Nori reage ao que você escolhe. Ações destrutivas pedem uma segunda confirmação, que expira sozinha em 5 segundos.

Código-fonte: `serp/src/powerpanel.rs`. Plano B: `scripts/power.sh`.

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

![Menu de energia](../screenshots/power.jpg)

---

## 1. Visão geral

| Item | Valor |
|---|---|
| Comando | `serp power` (alias `nori power`) |
| Atalho | `Super + Shift + E` (`b!("power", ...)` em `serp/src/keybinds.rs`) |
| Botão da barra | o botão de energia da barra eww roda `setsid -f $HOME/.config/bspwm-serp/bin/serp power` (`serp/templates/eww.yuck.tpl`, linha do `power-btn`) |
| Janela | X11 `override_redirect`, 456 px de largura, centralizada no monitor onde está o ponteiro |
| Classe WM | `serp-power` / `SerpPower` |
| Plano B | `scripts/power.sh` (menu rofi com 4 opções) |

O painel usa o mesmo estilo visual da central de controle (Super+C): cores vindas da paleta ativa (`palette::resolve`) e a fonte `fonts.ui` das configurações.

Cabeçalho do painel: avatar redondo da Nori, o texto "Até logo, USUÁRIO?" (usa `$USER`, ou "você" se ausente), o tempo ligado lido de `/proc/uptime` e a contagem de janelas abertas (`bspc query -N -n .window`).

## 2. Como usar

**Abrir e fechar.** `Super+Shift+E` abre. Rodar o mesmo comando de novo com o menu aberto o fecha (veja a seção 3.4).

**Mouse**

- Passar o mouse sobre um cartão o seleciona (e desarma uma confirmação pendente em outro cartão).
- Clique esquerdo num cartão escolhe a ação.
- Clique fora da janela fecha o menu.

**Teclado**

| Tecla | Efeito |
|---|---|
| `←` `→` / `Tab` | percorre os cartões (circular) |
| `↑` `↓` | sobe/desce uma linha (a grade tem 3 colunas); não é circular |
| `Enter` / `Enter` do teclado numérico | escolhe o cartão selecionado |
| `L` `S` `H` `E` `R` `P` | escolhe direto: **L**ock (Bloquear), **S**uspender, **H**ibernar, **E** (Encerrar sessão), **R**einiciar, **P**oweroff (Desligar) |
| `Esc` | se há uma ação armada, desarma; senão fecha o menu |

**Ações**

| Ação (`enum Act`) | Rótulo | Tecla | Pede confirmação? | Nori dorme? | Comando executado |
|---|---|---|---|---|---|
| `Act::Lock` | Bloquear | L | não | não | `scripts/lock.sh` |
| `Act::Suspend` | Suspender | S | não | sim | `systemctl suspend` |
| `Act::Hibernate` | Hibernar | H | **sim** | sim | `systemctl hibernate` |
| `Act::Logout` | Encerrar sessão | E | **sim** | não | `bspc quit` |
| `Act::Reboot` | Reiniciar | R | **sim** | não | `systemctl reboot` |
| `Act::Poweroff` | Desligar | P | **sim** | sim | `systemctl poweroff` |

**Confirmação em duas etapas.** Com `power.confirm = true` (padrão), o primeiro toque numa ação destrutiva a "arma": o cartão fica na cor de erro, mostra "Confirmar", o título vira "NOME? Tem certeza?" e uma barra no rodapé do cartão encolhe ao longo de 5 s (`ARM_SECS`). Um segundo toque no mesmo cartão (Enter ou clique) executa. Passados 5 s sem confirmar, a ação desarma sozinha. Navegar para outro cartão também desarma.

**Humor da Nori** (função `App::mood_file`):

| Situação | Imagem (em `generated/`) |
|---|---|
| há uma ação armada | `nori-brava.png` |
| o cartão selecionado é "sonolento" (`Act::sleepy`: suspender, hibernar, desligar) | `nori-sono.png` |
| demais casos | `nori.png` |

Essas imagens são geradas por `apply.rs` (veja `docs/manual/03-configuracao.md`) e acompanham as cores do tema.

## 3. Como funciona por dentro

### 3.1 Fluxo geral

```
Super+Shift+E ──► serp power ──► powerpanel::run()
                                   │  1. Settings::load()
                                   │  2. alterna via pid-file (fecha se já aberto)
                                   │  3. run_inner(): janela, grabs, laço de eventos
                                   │        └─► devolve Option<Act> escolhida
                                   │  4. apaga o pid-file
                                   └─► perform(act, lock_before_suspend)   ← só DEPOIS da janela fechar
```

A janela é fechada (e os grabs de teclado e ponteiro liberados) **antes** de `perform` executar a ação. Assim a tela de bloqueio ou o `systemctl` nunca disputam o teclado com o painel.

### 3.2 `run_inner`

1. Conecta ao X com `RustConnection::connect(None)`; falha com a mensagem "não consegui conectar ao X (DISPLAY?)".
2. Descobre o monitor sob o ponteiro (`query_pointer` + `randr_get_monitors`); se nenhum contém o ponteiro, usa o primeiro.
3. Consulta `systemctl can-hibernate`. Só se a saída for exatamente `yes` a hibernação entra na lista (`actions(can_hibernate)`). Com 5 ações a grade fica 3+2; com 6, 3+3.
4. Resolve a paleta e cria a janela `override_redirect` (sem decoração, ignorada pelo bspwm) com eventos de teclado, botão, movimento e exposição.
5. Captura o teclado (`grab_keyboard`) com até 100 tentativas espaçadas de 20 ms; se falhar, aborta com "não consegui capturar o teclado". O ponteiro também é capturado (`grab_pointer`), sem tratar falha como fatal.
6. Monta o mapa de teclas com xkbcommon a partir do layout real (`lockui::kb_names`), com plano B `us`.
7. Laço: processa eventos, expira a confirmação, redesenha quando `dirty`, dorme 15 ms.

Desenho: cairo em uma `ImageSurface` BGRX enviada ao X com `put_image` em faixas que respeitam `maximum_request_bytes`. Geometria: `W = 456`, `PAD = 20`, `HEAD_H = 92`, `TILE_H = 96`, `GAP = 10`, `FOOT_H = 44`; cartões em 3 colunas (`tile_rect`), altura total em `height(n)`. Ícones são glifos da fonte `Symbols Nerd Font Mono` (constante `ICONS`).

### 3.3 Execução das ações (`perform`)

```rust
Lock                → spawn scripts/lock.sh (stdin nulo)
Suspend | Hibernate → se lock_before_suspend: spawn lock.sh, dorme 900 ms;
                      depois systemctl suspend|hibernate (espera terminar)
Logout              → bspc quit
Reboot / Poweroff   → systemctl reboot / poweroff
```

**Bloqueio antes de suspender.** Com `power.lock_before_suspend = true` (padrão) a tela é travada 900 ms antes do `systemctl`, de modo que, ao acordar, o sistema já mostra a tela de bloqueio em vez de expor a sessão por um instante. O mesmo vale para hibernar. O atraso de 900 ms é fixo no código (`std::thread::sleep(Duration::from_millis(900))`), não é configurável.

**Hibernação só se suportada.** `systemctl can-hibernate` retorna `yes` apenas com swap/resume configurados. Qualquer outra resposta (`no`, `challenge`, erro, `systemctl` ausente) esconde o cartão. Isso não é um defeito: significa que o sistema não está preparado.

### 3.4 Alternância abrir/fechar (pid-file)

`pid_file()` = `$XDG_RUNTIME_DIR/serp-power.pid` (ou `/tmp/serp-power.pid`). Ao iniciar, `run` lê o PID guardado e só envia `SIGTERM` se, em `/proc/PID`, `comm` for `serp` e `cmdline` contiver `power`. Isso evita matar um processo qualquer que tenha reutilizado o PID. Depois grava o próprio PID e o remove ao terminar normalmente.

### 3.5 Plano B: `scripts/power.sh`

```bash
"$SERP/bin/serp" power && exit 0          # tenta o painel
# se falhar: menu rofi com tema rofi/power.rasi
Bloquear → scripts/lock.sh · Sair → bspc quit · Reiniciar → systemctl reboot · Desligar → systemctl poweroff
```

Se `serp power` sair com erro (sem X, falha no grab de teclado etc.), o script abre um menu rofi simples. **Diferenças do plano B:** apenas 4 opções (sem suspender nem hibernar), **sem confirmação** e sem a opção `lock_before_suspend`. Note que o atalho `Super+Shift+E` chama `bin/serp power` direto (`keybinds.rs`), não o script. O `power.sh` só é usado por quem o chamar manualmente ou de outros pontos de integração.

## 4. Arquivos, estado e cache

| Caminho | Função |
|---|---|
| `serp/src/powerpanel.rs` | todo o painel |
| `scripts/power.sh` | plano B em rofi |
| `rofi/power.rasi` | tema do plano B |
| `scripts/lock.sh` | bloqueio chamado por Lock e pelo "bloquear antes de suspender" |
| `$XDG_RUNTIME_DIR/serp-power.pid` | PID para a alternância abrir/fechar |
| `generated/nori.png`, `nori-sono.png`, `nori-brava.png` | avatares da Nori (gerados por `apply.rs`, 128 px) |
| `~/.config/bspwm-serp/settings.toml` seção `[power]` | `confirm`, `lock_before_suspend` |

O painel **não** grava estado persistente nem cache.

## 5. Configuração e personalização

### 5.1 Campos de `[power]` (`struct PowerMenu` em `serp/src/config.rs`)

| Campo | Tipo | Padrão | Efeito |
|---|---|---|---|
| `power.confirm` | bool | `true` | encerrar, reiniciar, desligar e hibernar pedem um segundo toque |
| `power.lock_before_suspend` | bool | `true` | bloqueia a tela antes de suspender/hibernar |

Ambos aparecem no `serp` TUI (schema em `serp/src/schema.rs`: "Pedir confirmação" e "Bloquear antes de suspender"). Exemplo em `settings.toml`:

```toml
[power]
confirm = true
lock_before_suspend = true
```

O botão de energia da barra pode ser ocultado por `bar.modules.power` (e seu ícone trocado em `icons.power`); isso não afeta o atalho.

### 5.2 Como adicionar uma ação

Exemplo: "Suspender híbrido". Todos os passos são em `serp/src/powerpanel.rs`.

1. **Variante do enum** `Act`: adicione `Hybrid`.
2. **Em `impl Act`**, complete cada `match` (o compilador obriga): `label()` (texto), `icon()` (glifo Nerd Font), `key()` (letra de atalho **única**; o teste `acoes_com_e_sem_hibernacao` falha se houver repetição), `needs_confirm()` (inclua em `matches!` se for destrutiva) e `sleepy()` (se a Nori deve dormir).
3. **Em `actions()`**, insira a variante na ordem desejada (ex.: `v.push(Act::Hybrid)`; se depender de capacidade do sistema, receba um parâmetro como `can_hibernate`).
4. **Em `perform()`**, adicione o braço do `match` com o comando.
5. **Layout.** A grade tem 3 colunas fixas (`tile_rect`); `height(n)` já calcula as linhas. Com 7 ou mais ações surgem linhas novas sem outras mudanças. As setas `↑`/`↓` assumem passo 3.
6. **Atualize os testes** (`acoes_com_e_sem_hibernacao`, `geometria_dos_cartoes`: o laço `for n in [5usize, 6]` cobre só 5 e 6 itens) e rode `cargo test powerpanel`.
7. **Plano B:** se quiser a ação também no rofi, edite `scripts/power.sh` (lista `opts` e `case`).

### 5.3 Alterar tempo de confirmação, tamanho ou estilo

Não há campo no `settings.toml`: o tempo é a constante `ARM_SECS` (5), e o tamanho vem de `W`, `TILE_H` etc. Altere no código e recompile (`cargo build --release` em `serp/`, ou `./install.sh bspwm`).

## 6. Instalação e dependências

Componente do instalador: **`energia`** ("menu de energia, perfis de desempenho"), que verifica `powerprofilesctl`.

```bash
./install.sh --components                 # lista os componentes
./install.sh --component energia --check  # só confere
./install.sh --component energia --deps   # instala o que faltar
```

Dependências reais do menu:

| Item | Para quê | Obrigatório? |
|---|---|---|
| `bspwm` (`bspc`) | "Encerrar sessão" e contagem de janelas | sim |
| `systemd` (`systemctl`) | suspender, hibernar, reiniciar, desligar, `can-hibernate` | sim (sem ele, só Bloquear e Encerrar funcionam) |
| `scripts/lock.sh` e a tela de bloqueio | Bloquear e bloqueio antes de suspender | veja o manual 14 |
| `Symbols Nerd Font Mono` | glifos dos ícones | recomendado (sem ela os cartões ficam sem ícone) |
| `rofi` | só o plano B | opcional |
| `powerprofilesctl` | não é do menu: é do perfil Bateria | opcional aqui |

Os pacotes específicos por distro estão no manual de instalação ([05-instalacao.md](05-instalacao.md)).

## 7. Solução de problemas

| Sintoma | Causa provável | O que fazer |
|---|---|---|
| Não aparece "Hibernar" | `systemctl can-hibernate` não devolve `yes` (sem swap/`resume=`) | Confira `systemctl can-hibernate`; configure swap e `resume` no kernel. Não há opção para forçar o cartão |
| Menu abre rofi simples em vez do painel (via `power.sh`) | `serp power` falhou (sem X, grab de teclado negado por outro programa) | Rode `serp power` num terminal e leia o erro |
| Erro "não consegui capturar o teclado" | outro cliente mantém grab (ex.: outro painel do serp, gerenciador de senhas) | feche o outro painel e tente de novo (há 100 tentativas, ≈2 s) |
| Segundo `Super+Shift+E` não reabre | o primeiro processo enviou SIGTERM e o novo saiu; é o comportamento de alternar | aperte de novo para abrir |
| Ficou com pid-file velho | processo morto à força | o próximo uso o sobrescreve; ou apague `$XDG_RUNTIME_DIR/serp-power.pid` |
| Ao acordar a tela não está travada | `power.lock_before_suspend = false`, ou `lock.sh` falhou | ative a opção; teste `scripts/lock.sh` |
| Suspender dá a impressão de atraso de ~1 s | o atraso de 900 ms do bloqueio | comportamento esperado; desligue `lock_before_suspend` se não quiser |
| Cartões sem ícone | falta a fonte `Symbols Nerd Font Mono` | instale a fonte |
| Nori não aparece no cabeçalho | `generated/nori*.png` ausentes (o `apply` nunca rodou) | rode `serp apply` |

## 8. Testes e desenvolvimento

Testes unitários em `powerpanel.rs` (`mod tests`), sem X nem systemd:

| Teste | Garante |
|---|---|
| `acoes_com_e_sem_hibernacao` | 5 ações sem hibernação, 6 com; letras de atalho sem repetição |
| `confirmacao_so_nas_destrutivas` | `needs_confirm`/`sleepy` corretos |
| `textos` | `uptime_text` e `windows_text` |
| `geometria_dos_cartoes` | cartões dentro da janela, para 5 e 6 itens |

```bash
cd serp && cargo test powerpanel
```

**Teste manual seguro.** Abra o menu, navegue, arme uma ação e deixe expirar; feche com `Esc`. Para validar `perform` sem consequências, evite confirmar Encerrar/Reiniciar/Desligar; teste "Bloquear". Para suspender, só o faça sabendo que a máquina dormirá.

**Armadilhas**

- A ação roda **depois** de fechar a janela: se `perform` falhar (por exemplo, `systemctl` sem permissão), o erro é ignorado (`let _ =`) e o painel já fechou sem aviso.
- `run_inner` devolve erro se não houver X; `run` então propaga o erro ao terminal e `power.sh` cai no rofi.
- `needs_confirm` e `power.confirm` são independentes: com `confirm = false` nenhuma ação pede confirmação.
- O `Esc` com ação armada só desarma; é preciso um segundo `Esc` para fechar.

## Veja também

- [Central de controle (Super+C)](08-central-de-controle.md)
- [Tela de bloqueio](14-tela-de-bloqueio.md)
- [Perfis, horário e modo noturno](13-perfis-horario-noturno.md)
- [Configuração (settings.toml)](03-configuracao.md)
- [Instalação e dependências](05-instalacao.md)
- [Referência de arquivos](17-referencia-de-arquivos.md)
- [Solução de problemas](18-solucao-de-problemas.md)
