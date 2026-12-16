# Capturas de tela

Imagens usadas no README e no manual. Os painéis foram capturados num servidor X isolado (Xvnc) com `NORI_DEMO=1`, que troca os dados do sistema
(redes, dispositivos, músicas, notificações) por dados de exemplo.

| Arquivo | O que mostra | Manual |
|---|---|---|
| `control-center.jpg` | central de controle (`Super+C`) | [08](../manual/08-central-de-controle.md) |
| `media-eq.jpg` | painel do player com o equalizador | [09](../manual/09-audio-equalizador.md) |
| `audio-panel.jpg` | painel de áudio (`nori audio panel`) | [09](../manual/09-audio-equalizador.md) |
| `wifi.jpg`, `bluetooth.jpg` | seletores de rede | [10](../manual/10-wifi-bluetooth.md) |
| `power.jpg` | menu de energia | [11](../manual/11-menu-de-energia.md) |
| `overview.jpg`, `switcher.jpg` | visão geral dos workspaces, Alt+Tab | [12](../manual/12-visao-geral-e-alt-tab.md) |
| `lock.jpg`, `lock-typing.jpg`, `lock-sleep.jpg`, `lock-angry.jpg` | tela de bloqueio e os humores da Nori | [14](../manual/14-tela-de-bloqueio.md) |
| `notifications.jpg` | notificações (normal, baixa e crítica) | [15](../manual/15-notificacoes-e-launcher.md) |
| `launcher*.jpg` | o launcher nos sete estilos prontos | [15](../manual/15-notificacoes-e-launcher.md) |
| `picker.jpg`, `clip.jpg`, `fetch.jpg`, `fetch.gif` | seletor de wallpapers, clipboard, `nori fetch` | [16](../manual/16-wallpaper-clipboard-capturas-fetch.md) |
| `tui.jpg`, `tui-barra.jpg`, `tui-busca.jpg`, `tui-notificacoes.jpg` | o configurador | [02b](../manual/02b-serp-tui.md) |
| `desktop.jpg` | o desktop completo | — |

## Como gerar de novo

```bash
Xvnc :9 -geometry 1920x1080 -depth 24 -SecurityTypes None -localhost yes -rfbport 5969 &
export DISPLAY=:9 SERP_NO_RELOAD=1 NORI_DEMO=1 NORI_DEMO_COVER=/caminho/capa.png
bspwm -c um_bspwmrc_de_teste &                 # só para ter foco de teclado, workspaces e janelas
serp center &   sleep 3
import -window "$(xdotool search --class SerpCC | head -1)" control-center.png
```

Classes das janelas: `SerpCC` (central), `SerpMedia`, `SerpAudio`, `SerpNet` (Wi-Fi/Bluetooth), `SerpPower`, `SerpOverview`, `SerpSwitcher`.
Converta para JPG (`magick x.png -resize '1600x>' -strip -quality 86 x.jpg`) para manter o repositório leve.
