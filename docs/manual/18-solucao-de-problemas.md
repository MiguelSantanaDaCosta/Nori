# Solução de problemas

Guia consolidado dos problemas que realmente apareceram durante o desenvolvimento do Nori, com a causa e o que fazer. Os manuais de cada
componente têm uma seção "Solução de problemas" mais específica; aqui ficam os sintomas que atravessam vários componentes.

**Índice**

1. [Primeiros socorros](#1-primeiros-socorros)
2. [Barra](#2-barra)
3. [Painéis (central, mídia, rede, energia…)](#3-painéis)
4. [Áudio e equalizador](#4-áudio-e-equalizador)
5. [Tela de bloqueio](#5-tela-de-bloqueio)
6. [Notificações](#6-notificações)
7. [Launcher e rofi](#7-launcher-e-rofi)
8. [Wi-Fi e Bluetooth](#8-wi-fi-e-bluetooth)
9. [Desempenho e animações](#9-desempenho-e-animações)
10. [Serviços que acordam sozinhos](#10-serviços-que-acordam-sozinhos)
11. [Instalação e distribuições](#11-instalação-e-distribuições)
12. [Zerar tudo](#12-zerar-tudo)
13. [Onde olhar os registros](#13-onde-olhar-os-registros)

---

## 1. Primeiros socorros

```bash
serp doctor            # confere dependências, processos e arquivos gerados
serp doctor --perf     # amostra de uso de CPU dos processos do rice
serp apply             # regenera TUDO a partir do settings.toml e recarrega
serp backup list       # backups automáticos do settings.toml
serp backup restore    # volta a um deles
serp safe-boot         # modo de emergência (veja 02-serp-cli.md)
SERP_NO_RELOAD=1 serp apply   # gera os arquivos sem recarregar nenhum processo (para testes)
```

Se o `settings.toml` quebrar (TOML inválido), o serp recupera sozinho de um backup — veja [03 Configuração](03-configuracao.md#9-recuperação-de-settingstoml-quebrado).

## 2. Barra

| Sintoma | Causa | O que fazer |
|---|---|---|
| A barra sumiu depois de `serp apply` rodado **dentro de um terminal/ferramenta que fecha em seguida** | o recarregamento abre o `eww` como filho do processo que chamou o `apply`; se esse processo termina e leva o grupo junto, o `eww` morre | rode pelo atalho (`Super+Shift+R`) ou separado do terminal: `setsid -f serp apply` |
| Duas barras empilhadas, cliques duplicados, tudo pesado | **mais de um daemon do `eww`** rodando (acontece quando a barra é aberta à mão enquanto outra já existe) | `pkill -x eww; sleep 1; setsid -f ~/.config/bspwm-serp/scripts/bar.sh` — confira com `pgrep -ax eww` (deve haver **um**) |
| `eww: Failed to connect to daemon` | o daemon não está rodando | `scripts/bar.sh` (ele espera o daemon responder antes de abrir) |
| A barra não some em tela cheia | `barfs` não está rodando | `pgrep -ax serp \| grep barfs`; o `serp apply` o inicia |
| Só a barra de um monitor aparece | `bar.monitor` | em *Barra → Monitor* escolha `all` ou o índice; `xrandr --listmonitors` mostra a numeração |
| O título da janela demora a mudar | `eww/scripts/focus.sh` relê a cada 1 s para pegar mudança de aba | normal; a troca de foco em si é instantânea (evento do bspwm) |

## 3. Painéis

Vale para a central (`Super+C`), o painel de mídia, os seletores de Wi-Fi/Bluetooth, o menu de energia e a visão geral.

| Sintoma | Causa | O que fazer |
|---|---|---|
| O painel **abre e fecha na hora** ao clicar na barra | o `eww` encerra processos filhos de longa duração iniciados por um clique | o clique deve chamar `setsid -f serp <painel>` (já é assim nos templates); se você editou o `eww.yuck.tpl`, mantenha o `setsid -f` |
| `não consegui capturar o teclado (ALREADY_GRABBED)` | outro painel ou o bloqueio ainda segura o teclado | `pgrep -ax serp` e feche o que sobrou (`kill PID`); se for um `i3lock`/`serp lock` de teste, encerre-o |
| O atalho "não faz nada" na segunda vez | o mesmo atalho **fecha** o painel aberto (toggle) | normal |
| O painel não fecha | processo antigo com arquivo de PID velho em `$XDG_RUNTIME_DIR/serp-*.pid` | `rm $XDG_RUNTIME_DIR/serp-*.pid` e mate o processo (`pgrep -ax serp`) |
| Painel no monitor errado | os painéis abrem no monitor do ponteiro (mídia, áudio, energia, visão geral) ou no primário (central, rede) | mova o mouse para o monitor desejado antes de abrir |
| Ícones aparecem como quadrados | falta Nerd Font | `./install.sh --deps` ou instale `ttf-jetbrains-mono-nerd` |
| Painel de rede não abre e `~/.cache/bspwm-serp/net.log` mostra "erro" | falha ao criar a janela/ler o X | leia o log; rode `serp net wifi` num terminal para ver o erro |

## 4. Áudio e equalizador

| Sintoma | Causa | O que fazer |
|---|---|---|
| O ícone de volume mostra 100 % e o volume real parece estranho | **o EQ está ligado**: a saída padrão é o sink virtual `nori_eq_sink` (entra em 100 %; o volume do dispositivo real continua separado) | `serp audio eq status`; `serp audio eq off` volta à saída original |
| O EQ ficou ligado depois de um teste | o estado (`eq.json`) é restaurado no login | `serp audio eq off` (grava `enabled = false`) |
| `Failure: No such entity` ao desligar o EQ | o dispositivo que era a saída antes (ex.: um fone Bluetooth) não existe mais | normal: o PipeWire volta para outra saída; confira com `pactl get-default-sink` |
| Ligou o EQ mas o som não mudou | o programa está **fixado** num dispositivo (stream com `target.object`) e não migrou para o sink virtual | `pactl list short sink-inputs` mostra para onde cada programa toca; reinicie o programa ou mova o stream (`pactl move-sink-input ID nori_eq_sink`) |
| Trocou de fone/caixa com o EQ ligado e o som sumiu | o `filter-chain` aponta para a saída antiga (`target.object` fixo) | desligue e ligue o EQ (ele recria a configuração com a saída atual) |
| `o sink do equalizador não apareceu` | falta o módulo `filter-chain` do PipeWire/binário `pipewire` | instale o pacote do PipeWire completo; `./install.sh --component audio --check` |
| Espectro parado ("respirando") | a captura (`pw-cat`/`parec`) não abriu ou não há som | `which pw-cat parec`; toque algo |

## 5. Tela de bloqueio

| Sintoma | Causa | O que fazer |
|---|---|---|
| **A senha certa é recusada** (versões antigas) | o serp foi recompilado com o bloqueio aberto: o caminho do binário virava `…/serp (deleted)` e o verificador de senha não abria | corrigido: o verificador usa `/proc/self/exe`; se a tela travada não aceitar nada, vá a um TTY (`Ctrl+Alt+F3`), `pkill -x serp` (cai no i3lock) ou `pkill -x i3lock` |
| Bloqueada demais depois de várias tentativas | `faillock` do PAM contou as falhas | `faillock --user $USER --reset` (num TTY) |
| A tela não aceita nada e há "falha interna" no log | o verificador não rodou; depois de 3 falhas seguidas o serp entrega o bloqueio ao `i3lock` | veja `~/.cache/bspwm-serp/lock.log` (nunca guarda senha) e use a senha no i3lock |
| Quer testar sem se trancar | `serp lock-demo --seconds 10` mostra a tela sem travar nada | — |

## 6. Notificações

| Sintoma | Causa | O que fazer |
|---|---|---|
| `Invalid config file` do dunst depois de mexer no template | no `dunstrc` o `%` é caractere especial (`%'` desconhecido), e `\n` precisa ser escapado | use `%%` para um `%` literal no `format`; recarregue com `dunstctl reload` |
| Mudei a posição e nada mudou | o dunst não foi recarregado | `serp apply` (ou `dunstctl reload`) |
| Fundo sem transparência | `notifications.opacity = 100` ou sem compositor | reduza a opacidade; o picom precisa estar rodando |
| Avatar da Nori não aparece | os PNG não foram gerados | `serp apply` (gera `generated/nori*.png`) |
| Não perturbe ficou ligado | `dunstctl is-paused` | `dunstctl set-paused false` ou o cartão da central |

## 7. Launcher e rofi

| Sintoma | Causa | O que fazer |
|---|---|---|
| `Failed to parse theme` / o launcher não abre | erro de sintaxe no `rofi/launcher.rasi` gerado (por exemplo `\n` dentro de uma string, ou widget customizado sem prefixo `textbox-`) | `rofi -theme ~/.config/bspwm-serp/rofi/launcher.rasi -dump-theme` mostra o erro; corrija o **template** (`serp/templates/launcher.rasi.tpl`) e rode `serp apply` |
| Os botões dos modos mostram nomes crus | os modos de script sobrescrevem o nome com o `\0prompt` que imprimem | ajuste o prompt em `serp/src/launch.rs` / `calc.rs` |
| `fd` não encontrado no modo arquivos | no Debian o binário se chama `fdfind` | `./install.sh --component launcher --deps` (o instalador reconhece `fdfind`) |
| Atalho do launcher abre e fecha | `launcher.sh` faz toggle (`pkill -x rofi`) | normal |

## 8. Wi-Fi e Bluetooth

| Sintoma | Causa | O que fazer |
|---|---|---|
| Lista vazia | rádio desligado ou `nmcli`/`bluetoothctl` ausentes | ligue o interruptor do painel; `./install.sh --component rede --check` |
| Rede nova com senha não conecta | senha errada ou segurança não suportada pelo `nmcli` | a mensagem do `nmcli` aparece na linha de status do painel; teste `nmcli dev wifi connect SSID --ask` no terminal |
| Pareamento Bluetooth falha | o aparelho exige PIN/confirmação e o painel não registra agente | pareie uma vez com `bluetoothctl` (comando `agent on`, `pair MAC`); depois o painel conecta |
| Conectar/pareamento reais **não foram validados de ponta a ponta** pelo autor | — | reporte problemas com a mensagem de status |

## 9. Desempenho e animações

| Sintoma | Causa | O que fazer |
|---|---|---|
| Troca de workspace "atrasada" | duração longa em *Movimento → workspace* (o preset hyprland usa ~1,1 s) e o intervalo entre deslizes | reduza `motion.workspace_ms` (ex.: 320) ou use o preset `fluida`/`rapida` |
| Animações travando com **wallpaper em vídeo** | o `mpv` competia com o picom pela GPU | já é tratado: o serp congela o vídeo durante o deslize (`vidwall::freeze_for`); se ainda travar, use o perfil **Bateria/Apresentação** (vídeo parado) |
| Tudo pesado em notebook | blur e sombras | perfil **Rápido** ou **Bateria** (`Super+Ctrl+P`), ou desligue o blur em *Aparência* |
| A bolinha do workspace na barra demora | animação própria da barra | *Barra → Animação dos workspaces na barra* (padrão 140 ms; 0 = instantâneo) |
| Picom sem animações | picom < 12 ou o fork `picom-ftlabs` | veja [06 Sessão](06-sessao-bspwm.md); `serp doctor` informa a versão |

## 10. Serviços que acordam sozinhos

- **Docker sobe sozinho**: o módulo de containers chamava `docker ps`, e com o `docker.socket` habilitado isso aciona o serviço. Hoje o serp só consulta
  o docker se o processo `dockerd` já existe (`devtools::docker_daemon_running`). Para impedir de vez: `sudo systemctl disable --now docker.socket`.
- **Equalizador no login**: se `eq.json` diz `enabled = true`, o `serp apply` o restaura. `serp audio eq off` desfaz.
- **Vigias em segundo plano** (`clip daemon`, `battery watch`, `barfs`, `display watch`, `schedule watch`): são iniciados pelo `serp apply`; veja a lista em
  [01 Arquitetura](01-arquitetura.md). Cuidado ao usar `pkill -f` com padrões amplos — ele pode derrubá-los (e o seu próprio shell).

## 11. Instalação e distribuições

| Sintoma | O que fazer |
|---|---|
| `./install.sh --check` aponta falta de `eww` ou `matugen` | `./install.sh --deps` (compila com cargo fora do Arch; AUR no Arch) |
| Rust antigo (`< 1.85`) | `./install.sh --deps` instala pelo `rustup` |
| Quer só um componente | `./install.sh --components` (lista) e `./install.sh --component NOME --deps` |
| Debian/Ubuntu/Fedora: nome de pacote diferente | **essas distribuições nunca foram testadas de verdade**; o instalador avisa e você instala à mão; abra uma issue com a saída do `--check` |
| `picom` antigo no Debian | animações exigem picom ≥ 12; o resto funciona |

## 12. Zerar tudo

```bash
# 1. volta o settings.toml a um backup
serp backup list && serp backup restore

# 2. ou recomeça do padrão (guarde o atual antes)
mv ~/.config/bspwm-serp/settings.toml ~/settings.toml.meu
serp apply

# 3. reinstala os links e recompila
cd ~/.config/bspwm-serp && ./install.sh

# 4. desfaz os links do instalador (configs e backups ficam)
./install.sh --uninstall
```

## 13. Onde olhar os registros

| Arquivo | O que registra |
|---|---|
| `~/.cache/bspwm-serp/lock.log` | verificação de senha do bloqueio (nunca a senha) |
| `~/.cache/bspwm-serp/net.log` | abertura/fechamento e erros dos seletores de rede |
| `$XDG_RUNTIME_DIR/serp-*.pid` | PIDs dos painéis e vigias abertos |
| `~/.local/state/bspwm-serp/` | estado: wallpaper, EQ (`eq.json`), troca manual do noturno, perfil… ([17 Referência](17-referencia-de-arquivos.md)) |

Ao relatar um problema, inclua a saída de `serp doctor`, o trecho do log relevante e a distribuição (`cat /etc/os-release`).

## Veja também

- [01 Arquitetura](01-arquitetura.md) · [05 Instalação](05-instalacao.md) · [17 Referência de arquivos](17-referencia-de-arquivos.md)
- Os manuais de cada componente (08 a 16) têm solução de problemas própria.
