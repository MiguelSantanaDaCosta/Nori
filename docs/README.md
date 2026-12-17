# Documentação do Nori

Bem-vindo ao manual do **Nori** — o rice de bspwm que se pinta com o seu wallpaper e é configurado por um único programa em Rust, o `serp`
(também chamado `nori`). Esta pasta reúne o **manual profissional** (um documento por assunto, com o funcionamento interno, como instalar, como
configurar e como modificar) e a galeria de capturas de tela.

> Atalho: se você só quer **usar**, leia o [README principal](../README.md). Se quer **entender e modificar**, comece pela
> [Arquitetura](manual/01-arquitetura.md).

## Trilhas de leitura

| Você quer… | Leia, nesta ordem |
|---|---|
| Instalar e começar | [README](../README.md) → [05 Instalação](manual/05-instalacao.md) → [02b Configurador](manual/02b-serp-tui.md) |
| Personalizar o visual | [03 Configuração](manual/03-configuracao.md) → [07 Barra](manual/07-barra-eww.md) → [15 Notificações e launcher](manual/15-notificacoes-e-launcher.md) |
| Entender como tudo funciona | [01 Arquitetura](manual/01-arquitetura.md) → [17 Referência de arquivos](manual/17-referencia-de-arquivos.md) |
| Programar/estender o Nori | [04 Desenvolvimento](manual/04-desenvolvimento.md) → o manual do componente que vai mexer |
| Resolver um problema | [18 Solução de problemas](manual/18-solucao-de-problemas.md) → o manual do componente |

## Os manuais

### Base

| # | Manual | Conteúdo |
|---|---|---|
| 01 | [Arquitetura](manual/01-arquitetura.md) | visão geral, mapa do repositório, fluxo `settings.toml` → serp → arquivos gerados, processos em segundo plano, padrão dos painéis gráficos |
| 02 | [serp: linha de comando](manual/02-serp-cli.md) | todos os subcomandos, o alias `nori`, como a raiz do projeto é encontrada |
| 02b | [serp: configurador (TUI)](manual/02b-serp-tui.md) | teclas, abas agrupadas, busca global, a Nori, como estender |
| 03 | [Configuração](manual/03-configuracao.md) | referência completa de todas as chaves do `settings.toml`, presets, perfis, backups, ganchos |
| 04 | [Desenvolvimento](manual/04-desenvolvimento.md) | compilar, testar e receitas para adicionar configurações, comandos, atalhos e painéis |
| 05 | [Instalação](manual/05-instalacao.md) | o `install.sh` por dentro, componentes, distribuições, instalar à mão |

### Sessão e desktop

| # | Manual | Conteúdo |
|---|---|---|
| 06 | [Sessão bspwm](manual/06-sessao-bspwm.md) | `bspwmrc`, sxhkd e atalhos, picom e animações, regras, autostart, monitores |
| 07 | [Barra (eww)](manual/07-barra-eww.md) | a barra em ilhas, módulos, estilos, como criar um módulo |
| 15 | [Notificações e launcher](manual/15-notificacoes-e-launcher.md) | dunst, rofi, estilos prontos, modos extras, calculadora |
| 16 | [Wallpaper, clipboard, capturas, fetch](manual/16-wallpaper-clipboard-capturas-fetch.md) | seletor de wallpapers, vídeo animado, histórico do clipboard, capturas e OCR, `nori fetch` (a Nori em ASCII, outros logos e imagens suas) |

### Painéis próprios (Rust)

| # | Manual | Painel |
|---|---|---|
| 08 | [Central de controle](manual/08-central-de-controle.md) | `Super+C` |
| 09 | [Áudio, mídia e equalizador](manual/09-audio-equalizador.md) | módulo de áudio, painel do player, EQ de 10 bandas |
| 10 | [Wi-Fi e Bluetooth](manual/10-wifi-bluetooth.md) | seletores abertos pelos ícones da barra |
| 11 | [Menu de energia](manual/11-menu-de-energia.md) | `Super+Shift+E` |
| 12 | [Visão geral e Alt+Tab](manual/12-visao-geral-e-alt-tab.md) | `Super+Ctrl+Tab`, `Alt+Tab`, troca de workspace |
| 13 | [Perfis, horário e noturno](manual/13-perfis-horario-noturno.md) | perfis de desempenho, tema por horário, luz noturna |
| 14 | [Tela de bloqueio](manual/14-tela-de-bloqueio.md) | bloqueio próprio com a Nori e PAM |

### Referência

| # | Manual |
|---|---|
| 19 | [tmux](manual/19-tmux.md) | tema gerado, sessão por terminal, visão geral, instalação segura com backup |
| 20 | [Validação manual](manual/20-validacao-manual.md) | o que os testes automáticos não provam (hardware, suspensão, dois monitores) |
| 21 | [Sons de eventos](manual/21-sons.md) | notificação, bloqueio, launcher…; adicionar e trocar sons |
| 22 | [Instalador](manual/22-instalador.md) | menu de texto, atualização que preserva as suas edições, diff, patch |
| 17 | [Referência de arquivos](manual/17-referencia-de-arquivos.md) — todos os arquivos de estado, cache, runtime e gerados |
| 18 | [Solução de problemas](manual/18-solucao-de-problemas.md) |

## Instalar só uma parte

Cada parte do Nori é um **componente** com as dependências próprias:

```bash
./install.sh --components                 # lista, com o estado de cada dependência
./install.sh --component audio --check    # confere só o áudio/equalizador
./install.sh --component rede --deps      # instala só o que os seletores de Wi-Fi/Bluetooth precisam
```

A tabela completa (componentes, comandos e pacotes por distribuição) está em [05 Instalação](manual/05-instalacao.md).

## Galeria

As capturas ficam em [`screenshots/`](screenshots/README.md). Os painéis foram fotografados com o modo de demonstração (`NORI_DEMO=1`): redes,
dispositivos e músicas são de exemplo.

| | | |
|:--:|:--:|:--:|
| ![Central](screenshots/control-center.jpg) | ![Player e EQ](screenshots/media-eq.jpg) | ![Energia](screenshots/power.jpg) |
| ![Visão geral](screenshots/overview.jpg) | ![Alt+Tab](screenshots/switcher.jpg) | ![Notificações](screenshots/notifications.jpg) |

## Convenções deste manual

- Caminhos são relativos à raiz do projeto (`~/.config/bspwm-serp`), salvo quando começam com `~` ou `/`.
- `serp` e `nori` são o mesmo programa.
- "Não testado" significa exatamente isso: o autor desenvolveu e testou no **Arch Linux**; Debian e Fedora estão suportados pelo instalador mas **nunca
  foram executados de verdade**.
- O código é a fonte da verdade: quando o manual e o código divergirem, vale o código — e vale abrir uma issue.
