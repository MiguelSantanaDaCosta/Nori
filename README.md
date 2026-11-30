# bspwm-serp

## Instalação

Requisitos: `bspwm sxhkd picom eww rofi dunst feh xrandr xprop xclip jq` e uma Nerd Font. Opcionais: `matugen` (cores do
wallpaper), `redshift`, `maim satty zbarimg gpu-screen-recorder` (capturas), `docker`/`podman`, `udisks2`, `playerctl pamixer`
`brightnessctl`. Rode `serp doctor` depois de instalar para ver o que falta.

```bash
git clone https://github.com/MiguelSantanaDaCosta/-bspwm-serp.git ~/.config/bspwm-serp
cd ~/.config/bspwm-serp/serp && cargo build --release         # Rust (stable)
cp target/release/serp ../bin/serp && ln -sf ~/.config/bspwm-serp/bin/serp ~/.local/bin/serp
cd .. && ./install.sh                                          # liga o bspwmrc (faz backup do anterior)
serp                                                           # abre o configurador; `s` salva e aplica
```

Escolha "bspwm" na tela de login (o `bspwmrc` é executável e gera todas as configs a partir do `settings.toml`).
O `settings.toml` é pessoal e fica fora do git: veja `settings.example.toml`.


Rice de bspwm inspirado no Serpantinum (barra eww, picom, rofi, dunst, cores do wallpaper via matugen).
Tudo é gerado a partir de `settings.toml` pelo `serp`.

## Uso
    serp                      # abre o configurador (TUI)
    serp apply                # regenera os arquivos e recarrega o que estiver rodando
    serp set bar.position top # altera uma opção (serp get <caminho> para ler)
    serp theme list|set nord  # temas fixos (desliga o matugen)
    serp wallpaper set|random # wallpaper (regera as cores se o matugen estiver ligado)
    serp preset list|load|save|delete NOME [--full|--all]  # --all salva todas as configurações
    serp keys list|set ID "super + Return"|reset ID
    serp fonts list|install   # fontes extras -> ~/.local/share/fonts/bspwm-serp
    serp display list|mirror|extend|external|internal|set NOME CAMPO VALOR|apply [--dry-run]
    serp night status|toggle|preview      # modo noturno (usa o redshift)
    serp clip list|pick|clear|copy N|stats # histórico do clipboard
    serp weather              # JSON do widget de clima (desligado por padrão)

Na TUI também: **Notificações**, **Autostart** (apps iniciados com o bspwm) e **Regras de apps**
(opacidade, flutuante e workspace por classe WM_CLASS — descubra com `xprop WM_CLASS`).

Mais na TUI: **Ícones** (pacotes material/fontawesome/minimal/ascii + qualquer ícone individual),
**Canvas** (relógio e estatísticas fixos na área de trabalho, atrás das janelas) e **Presets** (visual)
e **perfis completos** (`N`: guardam TODAS as configurações, incluindo atalhos e wallpaper).
`SERP_NO_RELOAD=1` impede qualquer reload de processos (testes e scripts).

Também: **Monitores** (layout, resolução, escala, rotação, espelhamento para projetor, com confirmação
que reverte sozinha em 15 s), **Modo noturno** (horário, temperatura e brilho; Super+N liga/desliga)
e **Clipboard** (Super+V: histórico em lista por 3 dias, texto e imagens; Alt+Del apaga o item).
`Super+Shift+P` abre o menu rápido de projetor (duplicar / estender / só externo / só interna).

**Movimento** (animações do picom): presets `nenhuma/sutil/suave/elastica/rapida`, velocidade global,
curva (ou Bézier própria), e por animação: abrir, fechar, mover/redimensionar, foco, deslize de workspace
e popups. `Super+Ctrl+A` liga/desliga tudo na hora. A TUI mostra a curva e janelas de demonstração animadas.
`serp motion preset|toggle|status`, `serp ws goto|next|prev` (usado pelas teclas quando o deslize está ligado).

**Capturas** (como no Serpantinum): `Super+Shift+S` ou `Print` congela a tela e abre o overlay: arraste para
selecionar, mova/redimensione pelas alças, duplo clique = tela toda, `Enter` captura, `Esc` cancela, setas ajustam
(Shift = 10 px). A barra oferece **Foto / Vídeo / Editar (satty) / QR**. `Shift+Print` já abre o editor,
`Super+Print` tela inteira, `Super+Alt+Print` janela, `Super+Ctrl+Print` grava vídeo da área (chame de novo para
parar). Salva, copia e notifica (clicar abre a pasta). Opções na seção Capturas; ganchos `screenshot`,
`recording-start`, `recording-stop`.

**Dev** (módulos opcionais da barra, ligue em Barra → módulos; todos desligados por padrão): estado do **git** do
terminal em foco (branch, ●staged ✚modificado ?novo ↑↓), **containers** Docker/Podman (iniciar/parar/reiniciar/logs),
**portas** abertas com botão de encerrar, **VPN/proxy**, **discos** removíveis (montar/ejetar) e **recursos**
(CPU/RAM/disco/rede + processos). Clique no ícone ou use `Super+Ctrl+` `G/D/O/V/U/M`. `serp dev menu <tipo>`,
`serp dev bar` (JSON), `serp doctor --perf` mede o consumo de cada processo do rice.

**Temas dos apps**: `Super+Ctrl+T` (ou `serp theme mode dark|light|toggle`) alterna claro/escuro em tudo: paleta do rice
(matugen ou o par claro/escuro do tema embutido), GTK/libadwaita e navegadores (gsettings), Qt (qt5ct/qt6ct), nvim e VS Code.
O nvim ganha `:colorscheme serp` (recarrega sozinho quando a paleta muda); o VS Code, a extensão "Serp" (selecione-a ou
ligue "usar o tema Serp"; se não atualizar na hora, rode *Developer: Reload Window*). Arquivos que já existem só recebem as
chaves do `serp`, com backup `.serp-bak`. **Fontes de código**: só monoespaçadas, marca ✔lig e prévia com ligaduras reais;
vale para ghostty, kitty e VS Code.

## TUI
Setas/Tab navegam, ←/→ mudam valores, Enter edita/abre seletor, `r` volta ao padrão,
`g` vai a qualquer seção, `p` liga/desliga a prévia, `s` salva e aplica, `q` sai.
Os seletores de fonte, tema e wallpaper mostram uma prévia (imagem de verdade no ghostty/kitty).

## Estrutura
- `serp/`       código Rust (cargo build --release); templates em `serp/templates/`
- `presets/`    presets de visual (só mexem no visual; atalhos e apps não mudam)
- `fonts/`      coloque .ttf/.otf aqui para `serp fonts install`
- `bspwm/ sxhkd/ picom/ eww/ rofi/ dunst/ generated/`  arquivos GERADOS — edite pelo serp/templates
- `install.sh`  compila, linka `bin/serp` e `~/.local/bin/serp`, e liga o bspwmrc
