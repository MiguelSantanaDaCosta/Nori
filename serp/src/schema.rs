// SPDX-License-Identifier: MIT
// Copyright (c) 2026 Nori contributors
use crate::config::Settings;
use std::collections::BTreeSet;
use std::process::Command;

#[derive(Clone, Copy)]
pub enum Kind {
    Bool,
    Int { min: u32, max: u32, step: u32 },
    Choice(&'static [&'static str]),
    Text,
    Font,
    /// só fontes monoespaçadas (com marca de ligaduras)
    MonoFont,
    Theme,
    IconTheme,
    /// Programa: sugere os instalados entre estes candidatos, aceita texto livre.
    Program(&'static [&'static str]),
    Wallpaper,
    InstallFonts,
    /// som de evento: seletor com prévia (ouve ao navegar), vazio = mudo
    Sound,
    /// copia um arquivo de som seu para a pasta de sons
    AddSound,
    CursorTheme,
    /// Ícone da barra (papel em icons::ROLES): seletor com catálogo + texto livre.
    Icon(&'static str),
    /// horário "HH:MM" (validado)
    Time,
    /// "x1,y1,x2,y2" da curva de Bézier
    Bezier,
    NightPreview,
    ClipClear,
    ClipStats,
}

pub struct Field {
    pub path: &'static str,
    pub label: &'static str,
    pub kind: Kind,
    pub unit: &'static str,
    pub help: &'static str,
    /// Só tem efeito quando `path == valor` (senão aparece esmaecido).
    pub needs: Option<(&'static str, &'static str)>,
}

pub struct Section {
    pub name: &'static str,
    pub fields: &'static [Field],
}

macro_rules! f {
    ($p:expr, $l:expr, $k:expr, $u:expr, $h:expr) => {
        Field { path: $p, label: $l, kind: $k, unit: $u, help: $h, needs: None }
    };
    ($p:expr, $l:expr, $k:expr, $u:expr, $h:expr, $n:expr) => {
        Field { path: $p, label: $l, kind: $k, unit: $u, help: $h, needs: Some($n) }
    };
}
use Kind::*;

const POSITIONS: &[&str] = &["left", "right", "top", "bottom"];
const LLAYOUT: &[&str] = &["painel", "lista", "grade"];
const LBORDER: &[&str] = &["primary", "secondary", "tertiary", "outline"];
const LSEL: &[&str] = &["preenchido", "barra", "contorno"];
const LINPUT: &[&str] = &["top", "bottom"];
const LPOS: &[&str] = &["center", "top", "bottom"];
use crate::config::MOTION_PRESETS;
use crate::motion::{CURVES, FS_CURVES, STYLES, WS_CURVES, WS_STYLES};
const DISP_CONNECT: &[&str] = &["extend", "mirror", "nothing"];
const DISP_WS: &[&str] = &["primary", "split"];
const MONS: &[&str] = &["primary", "all", "0", "1", "2"];
const CMONS: &[&str] = &["primary", "0", "1", "2"];
const CPOS: &[&str] = &["top-right", "top-left", "bottom-right", "bottom-left", "center"];
const CSTYLE: &[&str] = &["rings", "bars"];
const ICON_PACKS: &[&str] = &["material", "fontawesome", "minimal", "ascii"];
const NPOS: &[&str] = &["auto", "top-left", "top-center", "top-right", "left-center", "center", "right-center", "bottom-left", "bottom-center", "bottom-right"];
const WSSTYLE: &[&str] = &["dots", "numbers"];
const WALLMODE: &[&str] = &["last", "random"];
const MODES: &[&str] = &["dark", "light"];
const SCHEMES: &[&str] = &[
    "scheme-tonal-spot", "scheme-content", "scheme-expressive", "scheme-fidelity", "scheme-fruit-salad",
    "scheme-monochrome", "scheme-neutral", "scheme-rainbow", "scheme-vibrant", "scheme-smart",
];
const PREFERS: &[&str] = &["saturation", "darkness", "lightness", "less-saturation", "value", "closest-to-fallback"];
const UNITS: &[&str] = &["metric", "imperial"];
const TERMS: &[&str] = &["ghostty", "kitty", "alacritty", "wezterm", "foot", "xterm", "konsole", "gnome-terminal", "st"];
const FILES: &[&str] = &["nemo", "thunar", "dolphin", "nautilus", "pcmanfm", "caja", "yazi"];
const BROWSERS: &[&str] = &["brave", "firefox", "chromium", "google-chrome-stable", "zen-browser", "qutebrowser", "librewolf"];

pub const SECTIONS: &[Section] = &[
    Section { name: "Aparência", fields: &[
        f!("appearance.gap", "Espaço entre janelas", Int { min: 0, max: 60, step: 1 }, "px", "window_gap do bspwm"),
        f!("appearance.border_width", "Largura da borda", Int { min: 0, max: 8, step: 1 }, "px", "Borda de foco das janelas"),
        f!("appearance.corner_radius", "Cantos arredondados", Int { min: 0, max: 30, step: 1 }, "px", "Raio dos cantos (picom)"),
        f!("appearance.blur", "Blur", Bool, "", "Desfoca o fundo atrás de janelas translúcidas"),
        f!("appearance.blur_strength", "Força do blur", Int { min: 1, max: 12, step: 1 }, "", "dual_kawase", ("appearance.blur", "true")),
        f!("appearance.shadows", "Sombras", Bool, "", "Sombras nas janelas"),
        f!("appearance.shadow_radius", "Raio da sombra", Int { min: 0, max: 60, step: 2 }, "px", "", ("appearance.shadows", "true")),
        f!("appearance.inactive_opacity", "Opacidade (inativas)", Int { min: 30, max: 100, step: 5 }, "%", "Janelas sem foco ficam mais transparentes"),
        f!("appearance.focus_follows_mouse", "Foco segue o mouse", Bool, "", ""),
        f!("appearance.cursor_theme", "Tema do cursor", CursorTheme, "", "'default' não altera o cursor do sistema"),
        f!("appearance.cursor_size", "Tamanho do cursor", Int { min: 16, max: 64, step: 4 }, "px", ""),
    ]},
    Section { name: "Tema", fields: &[
        f!("theme.matugen", "Cores do wallpaper (matugen)", Bool, "", "Ligado: paleta vem do wallpaper. Desligado: tema fixo"),
        f!("theme.static_theme", "Tema fixo", Theme, "", "Usado quando o matugen está desligado", ("theme.matugen", "false")),
        f!("theme.mode", "Modo", Choice(MODES), "", "Escuro/claro (matugen)", ("theme.matugen", "true")),
        f!("theme.scheme", "Esquema", Choice(SCHEMES), "", "Variante de paleta do matugen", ("theme.matugen", "true")),
        f!("theme.prefer", "Cor de origem", Choice(PREFERS), "", "Como escolher a cor dominante do wallpaper", ("theme.matugen", "true")),
        f!("theme.wallpaper_dir", "Pasta de wallpapers", Text, "", "Usada pelo seletor (Super+W)"),
        f!("theme.wallpaper_mode", "Wallpaper ao iniciar", Choice(WALLMODE), "", "last = o último escolhido; random = sorteia a cada login"),
        f!("theme.slideshow", "Slideshow", Bool, "", "Troca o wallpaper (e as cores) automaticamente"),
        f!("theme.slideshow_min", "Trocar a cada", Int { min: 1, max: 720, step: 5 }, "min", "", ("theme.slideshow", "true")),
        f!("theme.wallpaper_fade", "Dissolver ao trocar", Bool, "", "O wallpaper antigo se dissolve no novo e as cores mudam junto, em vez de trocar de uma vez (só imagens; vídeos trocam direto)"),
        f!("theme.wallpaper_fade_ms", "  duração", Int { min: 200, max: 4000, step: 100 }, "ms", "", ("theme.wallpaper_fade", "true")),
        f!("", "Escolher wallpaper…", Wallpaper, "", "Define o wallpaper e regera as cores"),
    ]},
    Section { name: "Tema por horário", fields: &[
        f!("schedule.enabled", "Tema por horário", Bool, "", "Claro de dia e escuro à noite (e o wallpaper de cada período). Não altera o seu tema salvo: é uma camada por cima. Super+Ctrl+T troca à mão até a próxima virada"),
        f!("schedule.day_start", "  o dia começa às", Text, "", "HH:MM", ("schedule.enabled", "true")),
        f!("schedule.night_start", "  a noite começa às", Text, "", "HH:MM", ("schedule.enabled", "true")),
        f!("schedule.day_wallpaper", "  wallpaper do dia", Text, "", "Arquivo ou pasta (sorteia). Vazio = não troca", ("schedule.enabled", "true")),
        f!("schedule.night_wallpaper", "  wallpaper da noite", Text, "", "Arquivo ou pasta (sorteia). Vazio = não troca", ("schedule.enabled", "true")),
        f!("schedule.night_light", "  luz noturna junto", Bool, "", "Acende ao anoitecer e apaga ao amanhecer, no mesmo horário", ("schedule.enabled", "true")),
    ]},
    Section { name: "Fontes", fields: &[
        f!("fonts.ui", "Fonte da interface", Font, "", "Barra, launcher, notificações"),
        f!("fonts.ui_size", "Tamanho (interface)", Int { min: 8, max: 24, step: 1 }, "px", ""),
        f!("fonts.mono", "Fonte de código", MonoFont, "", "Terminal (kitty/ghostty) e VS Code. Só monoespaçadas; a lista marca as com ligaduras"),
        f!("fonts.ligatures", "Ligaduras de código", Bool, "", "=> != -> === viram símbolos únicos (a fonte precisa suportar: veja a marca ✔lig)"),
        f!("fonts.mono_size", "Tamanho (terminal)", Int { min: 8, max: 24, step: 1 }, "pt", ""),
        f!("", "Instalar fontes extras…", InstallFonts, "", "Copia as fontes do pacote (rice/fonts ou Serpantinum) para ~/.local/share/fonts"),
    ]},
    Section { name: "Ícones", fields: &[
        f!("icons.levels", "Ícones por nível", Bool, "", "Wifi (sinal), volume, bateria (10 níveis) e bluetooth (conectado) mudam de desenho conforme o estado. Só no pacote material e nos ícones que você não trocou"),
        f!("icons.pack", "Pacote de ícones", Choice(ICON_PACKS), "", "material e fontawesome pedem uma Nerd Font; minimal e ascii funcionam com qualquer fonte"),
        f!("icons.settings", "Configurações (engrenagem)", Icon("settings"), "", "Botão ao lado do de energia: abre o serp num terminal flutuante"),
        f!("icons.power", "Energia", Icon("power"), "", "Enter: escolher no catálogo ou digitar o seu · r: volta ao pacote"),
        f!("icons.prev", "Faixa anterior", Icon("prev"), "", "Enter: escolher no catálogo ou digitar o seu · r: volta ao pacote"),
        f!("icons.play", "Play", Icon("play"), "", "Enter: escolher no catálogo ou digitar o seu · r: volta ao pacote"),
        f!("icons.pause", "Pause", Icon("pause"), "", "Enter: escolher no catálogo ou digitar o seu · r: volta ao pacote"),
        f!("icons.next", "Próxima faixa", Icon("next"), "", "Enter: escolher no catálogo ou digitar o seu · r: volta ao pacote"),
        f!("icons.wifi", "Rede (conectada)", Icon("wifi"), "", "Enter: escolher no catálogo ou digitar o seu · r: volta ao pacote"),
        f!("icons.wifi_off", "Rede (desligada)", Icon("wifi_off"), "", "Enter: escolher no catálogo ou digitar o seu · r: volta ao pacote"),
        f!("icons.bluetooth", "Bluetooth (ligado)", Icon("bluetooth"), "", "Enter: escolher no catálogo ou digitar o seu · r: volta ao pacote"),
        f!("icons.bluetooth_off", "Bluetooth (desligado)", Icon("bluetooth_off"), "", "Enter: escolher no catálogo ou digitar o seu · r: volta ao pacote"),
        f!("icons.volume", "Volume", Icon("volume"), "", "Enter: escolher no catálogo ou digitar o seu · r: volta ao pacote"),
        f!("icons.volume_muted", "Volume (mudo)", Icon("volume_muted"), "", "Enter: escolher no catálogo ou digitar o seu · r: volta ao pacote"),
        f!("icons.battery", "Bateria", Icon("battery"), "", "Enter: escolher no catálogo ou digitar o seu · r: volta ao pacote"),
        f!("icons.battery_charging", "Bateria (carregando)", Icon("battery_charging"), "", "Enter: escolher no catálogo ou digitar o seu · r: volta ao pacote"),
    ]},
    Section { name: "Temas dos apps", fields: &[
        f!("theme.mode", "Modo (claro/escuro)", Choice(&["dark", "light"]), "", "Super+Ctrl+T alterna em tudo: paleta, GTK/libadwaita, navegadores, Qt, nvim e VS Code"),
        f!("apps_theme.gtk_sync", "GTK e navegadores", Bool, "", "Sincroniza claro/escuro do sistema (gsettings): Brave, Firefox, apps GTK4"),
        f!("apps_theme.qt", "Qt (qt5ct/qt6ct)", Bool, "", "Gera o esquema de cores e o seleciona no qt5ct/qt6ct (backup .serp-bak)"),
        f!("apps_theme.nvim", "Neovim", Bool, "", "Cria colors/serp.lua; ative com :colorscheme serp (recarrega sozinho ao trocar a paleta)"),
        f!("apps_theme.vscode", "VS Code (extensão Serp)", Bool, "", "Instala a extensão do tema em ~/.vscode e ~/.vscode-oss"),
        f!("apps_theme.vscode_activate", "VS Code: usar o tema Serp", Bool, "", "Edita settings.json (só a chave do tema; backup .serp-bak)", ("apps_theme.vscode", "true")),
        f!("apps_theme.vscode_fonts", "VS Code: fonte e ligaduras", Bool, "", "Aplica a Fonte de código no editor e no terminal integrado", ("apps_theme.vscode", "true")),
    ]},
    Section { name: "Movimento", fields: &[
        f!("appearance.animations", "Animações ligadas", Bool, "", "Liga/desliga TUDO. Super+Ctrl+A alterna na hora (saída de emergência)"),
        f!("motion.preset", "Preset", Choice(MOTION_PRESETS), "", "Troca todos os parâmetros abaixo de uma vez. Mexer em qualquer um depois vira 'personalizado'", ("appearance.animations", "true")),
        f!("motion.speed", "Velocidade global", Int { min: 25, max: 300, step: 5 }, "%", "Multiplica todas as durações: 200% = duas vezes mais rápido", ("appearance.animations", "true")),
        f!("motion.curve", "Curva", Choice(CURVES), "", "ease-out = freia no fim · hypr = a do Hyprland · overshoot = passa e volta · bounce = quica · linear = constante", ("appearance.animations", "true")),
        f!("motion.bezier", "Curva personalizada", Bezier, "", "x1,y1,x2,y2 (x entre 0 e 1; y pode passar de 1). Ex.: 0.34,1.56,0.64,1", ("motion.curve", "custom")),
        f!("motion.slide_px", "Distância do deslize", Int { min: 8, max: 200, step: 4 }, "px", "Quanto a janela percorre nos estilos slide-*", ("appearance.animations", "true")),
        f!("motion.open", "Abrir janelas", Bool, "", "Animação ao abrir", ("appearance.animations", "true")),
        f!("motion.open_style", "  estilo", Choice(STYLES), "", "zoom · fade · slide-up/down/left/right (direção do movimento)", ("motion.open", "true")),
        f!("motion.open_ms", "  duração", Int { min: 40, max: 1500, step: 10 }, "ms", "", ("motion.open", "true")),
        f!("motion.open_scale", "  escala inicial", Int { min: 30, max: 100, step: 1 }, "%", "Só no zoom: tamanho em que a janela começa", ("motion.open", "true")),
        f!("motion.close", "Fechar janelas", Bool, "", "Animação ao fechar", ("appearance.animations", "true")),
        f!("motion.close_style", "  estilo", Choice(STYLES), "", "", ("motion.close", "true")),
        f!("motion.close_ms", "  duração", Int { min: 40, max: 1500, step: 10 }, "ms", "", ("motion.close", "true")),
        f!("motion.close_scale", "  escala final", Int { min: 30, max: 100, step: 1 }, "%", "Só no zoom: tamanho em que a janela termina", ("motion.close", "true")),
        f!("motion.geometry", "Mover/redimensionar suave", Bool, "", "Quando o layout muda as janelas deslizam. Atenção: também anima ao arrastar com o mouse", ("appearance.animations", "true")),
        f!("motion.geometry_ms", "  duração", Int { min: 40, max: 1500, step: 10 }, "ms", "", ("motion.geometry", "true")),
        f!("motion.focus", "Transição de foco", Bool, "", "A janela sem foco escurece/clareia suavemente (precisa de 'Opacidade das inativas' < 100)", ("appearance.animations", "true")),
        f!("motion.focus_ms", "  duração", Int { min: 40, max: 1500, step: 10 }, "ms", "", ("motion.focus", "true")),
        f!("motion.workspace", "Deslize entre workspaces", Bool, "", "Troca de workspace desliza na direção certa (as teclas passam a usar `serp ws`)", ("appearance.animations", "true")),
        f!("motion.workspace_ms", "  duração", Int { min: 40, max: 1500, step: 10 }, "ms", "", ("motion.workspace", "true")),
        f!("motion.workspace_style", "  estilo do deslize", Choice(WS_STYLES), "", "slide = horizontal · slidevert = VERTICAL · slidefade/slidevertfade = deslize curto + fade · zoom = afasta/aproxima · fade = só some/aparece", ("motion.workspace", "true")),
        f!("motion.workspace_curve", "  curva do deslize", Choice(WS_CURVES), "", "follow = a curva global (sem overshoot). ios = a do iOS (0.32, 0.72, 0, 1), muito suave", ("motion.workspace", "true")),
        f!("motion.workspace_gap_ms", "  intervalo entre deslizes", Int { min: 0, max: 1500, step: 20 }, "ms", "0 = automático (duração + 60 ms). Trocas mais rápidas esperam o deslize anterior terminar", ("motion.workspace", "true")),
        f!("motion.workspace_settle_ms", "  margem da marca", Int { min: 0, max: 300, step: 10 }, "ms", "Pausa entre marcar as janelas e trocar, para o picom reavaliar as regras. Aumente se o deslize falhar às vezes", ("motion.workspace", "true")),
        f!("motion.popups", "Popups", Bool, "", "Launcher, menus, diálogos e notificações têm animação própria", ("appearance.animations", "true")),
        f!("motion.popup_style", "  estilo", Choice(STYLES), "", "", ("motion.popups", "true")),
        f!("motion.popup_ms", "  duração", Int { min: 40, max: 1500, step: 10 }, "ms", "", ("motion.popups", "true")),
        f!("motion.menu_roll", "Menus de contexto: cortina (experimental)", Bool, "", "Menus se desenrolam do ponto do clique. Só no picom v13 e, provavelmente, só com backend glx (não verificado)", ("appearance.animations", "true")),
        f!("motion.menu_roll_ms", "  duração", Int { min: 40, max: 1500, step: 10 }, "ms", "", ("motion.menu_roll", "true")),
        f!("motion.lock", "Tela de bloqueio desce/sobe", Bool, "", "i3lock entra deslizando do alto e sai subindo (picom v13)", ("appearance.animations", "true")),
        f!("motion.lock_ms", "  duração", Int { min: 40, max: 1500, step: 10 }, "ms", "", ("motion.lock", "true")),
        f!("motion.spring_stiffness", "Mola: rigidez (fork picom-ftlabs)", Int { min: 20, max: 600, step: 10 }, "", "Só vale com o picom-ftlabs/compfy (física de mola). Maior = mais rápido", ("appearance.animations", "true")),
        f!("motion.spring_mass", "  massa", Int { min: 10, max: 300, step: 5 }, "%", "Maior = mais pesada e lenta", ("appearance.animations", "true")),
        f!("motion.spring_damping", "  amortecimento", Int { min: 1, max: 60, step: 1 }, "", "Menor = balança mais antes de parar", ("appearance.animations", "true")),
        f!("motion.spring_clamp", "  cortar no tamanho final", Bool, "", "Desligado = a janela passa do tamanho e volta (balanço)", ("appearance.animations", "true")),
        f!("motion.popup_scale", "  escala", Int { min: 30, max: 100, step: 1 }, "%", "", ("motion.popups", "true")),
    ]},
    Section { name: "Tela cheia", fields: &[
        f!("motion.fullscreen", "Animação de tela cheia", Bool, "", "Super+F: a janela cresce do tamanho antigo até a tela toda, como o windowsMove do Hyprland (precisa de 'Animações ligadas')", ("appearance.animations", "true")),
        f!("motion.fullscreen_ms", "Duração", Int { min: 100, max: 2000, step: 20 }, "ms", "O windowsMove do Hyprland com speed 8 equivale a 800 ms", ("motion.fullscreen", "true")),
        f!("motion.fullscreen_curve", "Curva", Choice(FS_CURVES), "", "hypr-overshot = a `overshot` do seu Hyprland (passa um pouco e volta) · follow = a curva global · custom = a de baixo", ("motion.fullscreen", "true")),
        f!("motion.fullscreen_bezier", "Curva personalizada", Bezier, "", "x1,y1,x2,y2 (x entre 0 e 1; y pode passar de 1). Ex. do Hyprland: 0.13,0.99,0.29,1.05", ("motion.fullscreen_curve", "custom")),
        f!("motion.fullscreen_fade", "Fade ao crescer", Bool, "", "A janela clareia enquanto cresce (o Hyprland não faz isso)", ("motion.fullscreen", "true")),
        f!("motion.fullscreen_fade_from", "  opacidade inicial", Int { min: 0, max: 100, step: 5 }, "%", "", ("motion.fullscreen_fade", "true")),
    ] },
    Section { name: "Barra", fields: &[
        f!("bar.enabled", "Barra ligada", Bool, "", "Liga/desliga a barra inteira"),
        f!("bar.preset", "Estilo pronto", Choice(crate::config::BAR_PRESETS), "", "ilhas (padrão) · minimalista (faixa fina e só o essencial) · compacta · flutuante · vidro · cheia. Troca espessura, margem, comprimento, opacidade e estilo de uma vez; a posição não muda"),
        f!("bar.position", "Posição", Choice(POSITIONS), "", "Esquerda/direita = vertical; topo/base = horizontal"),
        f!("bar.monitor", "Monitor", Choice(MONS), "", "primary = só no principal; all = em todos; 0/1/2 = número do monitor"),
        f!("bar.width", "Espessura", Int { min: 28, max: 96, step: 2 }, "px", "Largura (vertical) ou altura (horizontal); botões e ícones se ajustam a ela"),
        f!("bar.length", "Comprimento", Int { min: 30, max: 100, step: 1 }, "%", "Quanto da borda da tela a barra ocupa"),
        f!("bar.margin", "Margem da borda", Int { min: 0, max: 40, step: 1 }, "px", "Distância até a borda da tela"),
        f!("bar.opacity", "Opacidade", Int { min: 0, max: 100, step: 2 }, "%", "Transparência do fundo da barra"),
        f!("bar.radius", "Arredondamento", Int { min: 0, max: 40, step: 1 }, "px", ""),
        f!("bar.style", "Estilo da barra", Choice(&["islands", "solid"]), "", "islands = uma pílula por módulo, com texto (rice2/Serpantinum). solid = faixa única só com ícones"),
        f!("bar.island_opacity", "  opacidade das pílulas", Int { min: 30, max: 100, step: 2 }, "%", "No estilo islands o fundo é de cada pílula; a 'Opacidade' da barra só vale no solid", ("bar.style", "islands")),
        f!("bar.battery_style", "Estilo da bateria", Choice(&["circle", "icon"]), "", "circle = anel que enche com a carga, ícone dentro · icon = só o ícone por nível"),
        f!("bar.workspace_style", "Estilo dos workspaces", Choice(WSSTYLE), "", "Pílulas ou números"),
        f!("bar.clock_24h", "Relógio 24h", Bool, "", "Desligado = 12h"),
        f!("bar.show_seconds", "Mostrar segundos", Bool, "", ""),
        f!("bar.ws_anim_ms", "Animação dos workspaces na barra", Int { min: 0, max: 600, step: 20 }, "ms", "Só a bolinha da barra (a animação das janelas é outra, em Movimento). Menor = resposta mais rápida; 0 = instantâneo"),
        f!("bar.modules.title", "Módulo: título da janela", Bool, "", "Nome da janela em foco (barra horizontal, estilo islands)"),
        f!("bar.modules.sysmon", "Módulo: CPU / RAM / temp", Bool, "", "Uso do sistema ao lado do relógio de rede (barra horizontal)"),
        f!("bar.modules.settings", "Módulo: engrenagem (serp)", Bool, "", "Abre/esconde um terminal flutuante com o serp. Atalho: Super+,"),
        f!("bar.modules.power", "Módulo: energia", Bool, "", ""),
        f!("bar.modules.workspaces", "Módulo: workspaces", Bool, "", ""),
        f!("bar.modules.media", "Módulo: mídia", Bool, "", ""),
        f!("bar.modules.clock", "Módulo: relógio", Bool, "", ""),
        f!("bar.modules.weather", "Módulo: clima", Bool, "", "Precisa do clima ligado na aba Clima"),
        f!("bar.modules.keyboard", "Módulo: teclado", Bool, "", ""),
        f!("bar.modules.network", "Módulo: rede", Bool, "", ""),
        f!("bar.modules.bluetooth", "Módulo: bluetooth", Bool, "", ""),
        f!("bar.modules.volume", "Módulo: volume", Bool, "", ""),
        f!("bar.modules.git", "Módulo: git", Bool, "", "Branch e alterações do repositório do terminal em foco"),
        f!("bar.modules.containers", "Módulo: containers", Bool, "", "Docker/Podman rodando; clique abre o menu"),
        f!("bar.modules.ports", "Módulo: portas abertas", Bool, "", "Processos seus escutando portas; clique para encerrar"),
        f!("bar.modules.vpn", "Módulo: VPN / proxy", Bool, "", "Liga/desliga VPN (NetworkManager) e proxy do sistema"),
        f!("bar.modules.disks", "Módulo: discos removíveis", Bool, "", "USB/SD: montar, desmontar e ejetar"),
        f!("bar.modules.resources", "Módulo: recursos", Bool, "", "CPU/RAM/disco/rede e processos mais pesados"),
        f!("bar.modules.battery", "Módulo: bateria", Bool, "", "Só aparece se houver bateria"),
    ]},
    Section { name: "Canvas", fields: &[
        f!("canvas.enabled", "Canvas ligado", Bool, "", "Widgets fixos na área de trabalho, ATRÁS das janelas — aparecem através de janelas translúcidas"),
        f!("canvas.monitor", "Monitor", Choice(CMONS), "", "Em qual monitor aparece", ("canvas.enabled", "true")),
        f!("canvas.position", "Posição", Choice(CPOS), "", "", ("canvas.enabled", "true")),
        f!("canvas.margin_x", "Margem horizontal", Int { min: 0, max: 400, step: 4 }, "px", "Já soma o espaço da barra se ela estiver nesse lado", ("canvas.enabled", "true")),
        f!("canvas.margin_y", "Margem vertical", Int { min: 0, max: 400, step: 4 }, "px", "", ("canvas.enabled", "true")),
        f!("canvas.scale", "Tamanho", Int { min: 60, max: 200, step: 10 }, "%", "Escala de todos os widgets do canvas", ("canvas.enabled", "true")),
        f!("canvas.opacity", "Opacidade", Int { min: 10, max: 100, step: 5 }, "%", "", ("canvas.enabled", "true")),
        f!("canvas.style", "Estilo das estatísticas", Choice(CSTYLE), "", "Anéis ou barras", ("canvas.enabled", "true")),
        f!("canvas.see_through", "Ver através das janelas", Bool, "", "Desliga o blur das janelas para o canvas aparecer nítido por trás de terminais translúcidos", ("canvas.enabled", "true")),
        f!("canvas.clock", "Relógio", Bool, "", "", ("canvas.enabled", "true")),
        f!("canvas.cpu", "CPU", Bool, "", "", ("canvas.enabled", "true")),
        f!("canvas.ram", "Memória", Bool, "", "", ("canvas.enabled", "true")),
        f!("canvas.disk", "Disco", Bool, "", "", ("canvas.enabled", "true")),
        f!("canvas.temp", "Temperatura", Bool, "", "", ("canvas.enabled", "true")),
        f!("canvas.weather", "Clima", Bool, "", "Precisa do clima ligado na aba Clima", ("canvas.enabled", "true")),
        f!("canvas.media", "Música tocando", Bool, "", "Artista e título do player", ("canvas.enabled", "true")),
    ]},
    Section { name: "Launcher", fields: &[
        f!("launcher.preset", "Estilo pronto", Choice(crate::config::LAUNCHER_PRESETS), "", "nori (padrão) · minimalista · compacto · classico (estilo dmenu) · spotlight · grade · vidro. Troca todos os campos visuais de uma vez; depois você ajusta o que quiser"),
        f!("launcher.position", "Posição", Choice(LPOS), "", ""),
        f!("launcher.width", "Largura", Int { min: 300, max: 1400, step: 20 }, "px", ""),
        f!("launcher.lines", "Linhas visíveis", Int { min: 3, max: 15, step: 1 }, "", ""),
        f!("launcher.radius", "Arredondamento", Int { min: 0, max: 40, step: 1 }, "px", ""),
        f!("launcher.opacity", "Opacidade", Int { min: 0, max: 100, step: 2 }, "%", "Transparência do fundo do launcher"),
        f!("launcher.icons", "Mostrar ícones", Bool, "", ""),
        f!("launcher.icon_theme", "Tema de ícones", IconTheme, "", "", ("launcher.icons", "true")),
        f!("launcher.layout", "Estilo da lista", Choice(LLAYOUT), "", "painel: lista com a Nori e saudação ao lado · lista: só a lista · grade: ícones grandes em colunas"),
        f!("launcher.columns", "  colunas (grade)", Int { min: 2, max: 6, step: 1 }, "", "", ("launcher.layout", "grade")),
        f!("launcher.greeting", "  saudação do painel", Text, "", "Texto ao lado da Nori; {user} vira o seu nome", ("launcher.layout", "painel")),
        f!("launcher.two_line", "Descrição do app ao lado do nome", Bool, "", "Texto menor e apagado depois do nome do app"),
        f!("launcher.hints", "Dicas de teclas", Bool, "", "Linha discreta com Ctrl+Tab, Enter e Esc"),
        f!("launcher.avatar", "Avatar da Nori na busca", Bool, "", "A cabeça da iguana ao lado do campo de busca"),
        f!("launcher.search_icon", "Ícone de lupa", Bool, "", ""),
        f!("launcher.mode_bar", "Barra de modos", Bool, "", "Botões embaixo para trocar entre apps, calculadora, janelas, ssh, emoji, arquivos e web (precisa dos modos extras para mais de dois)"),
        f!("launcher.input_position", "Campo de busca", Choice(LINPUT), "", "Em cima ou embaixo da lista"),
        f!("launcher.border", "Borda de destaque", Int { min: 0, max: 6, step: 1 }, "px", "0 desliga a borda"),
        f!("launcher.border_color", "  cor da borda", Choice(LBORDER), "", "Cores do tema do wallpaper"),
        f!("launcher.selected", "Item selecionado", Choice(LSEL), "", "preenchido · barra lateral · só contorno"),
        f!("launcher.icon_size", "Tamanho dos ícones", Int { min: 16, max: 96, step: 4 }, "px", ""),
        f!("launcher.item_radius", "Arredondamento dos itens", Int { min: 0, max: 30, step: 1 }, "px", ""),
        f!("launcher.padding", "Espaçamento interno", Int { min: 4, max: 40, step: 2 }, "px", ""),
        f!("launcher.font_size", "Tamanho da fonte", Int { min: 0, max: 28, step: 1 }, "pt", "0 usa o tamanho da fonte do sistema"),
        f!("launcher.calculator", "Calculadora (Ctrl+Tab)", Bool, "", "Ctrl+Tab no launcher troca para a calculadora (qalc: unidades e moedas, ou avaliador próprio). Super+= abre direto nela"),
        f!("launcher.extra_modes", "Modos extras (janelas, ssh, emoji, arquivos, web)", Bool, "", "Ctrl+Tab percorre: apps, calculadora, janelas, ssh, emoji, arquivos e web. Atalhos diretos: Super+O janelas · Super+. emoji · Super+/ web · Super+Shift+O arquivos · Super+Ctrl+S ssh"),
        f!("launcher.web_engine", "  buscador padrão (modo web)", Choice(&["duckduckgo", "google", "brave", "startpage"]), "", "Usado quando você digita sem atalho (g, yt, gh, aw, w, maps, img, cr, tr)", ("launcher.extra_modes", "true")),
        f!("launcher.placeholder", "Texto de ajuda", Text, "", "Texto cinza do campo de busca"),
    ]},
    Section { name: "Notificações", fields: &[
        f!("notifications.preset", "Estilo pronto", Choice(crate::config::NOTIF_PRESETS), "", "nori (padrão) · minimalista · compacta · vidro · destaque. Troca tamanho, cor, borda e ícone de uma vez; a posição não muda"),
        f!("notifications.position", "Posição", Choice(NPOS), "", "Onde as notificações aparecem: cantos, centros das bordas ou o meio da tela. auto = lado oposto ao da barra"),
        f!("notifications.offset_x", "  distância horizontal da borda", Int { min: 0, max: 400, step: 4 }, "px", ""),
        f!("notifications.offset_y", "  distância vertical da borda", Int { min: 0, max: 400, step: 4 }, "px", ""),
        f!("notifications.timeout", "Duração", Int { min: 0, max: 60, step: 1 }, "s", "0 = fica até clicar"),
        f!("notifications.width", "Largura", Int { min: 200, max: 700, step: 10 }, "px", ""),
        f!("notifications.icon_size", "Tamanho do ícone", Int { min: 16, max: 96, step: 4 }, "px", ""),
        f!("notifications.max_visible", "Máximo na tela", Int { min: 1, max: 10, step: 1 }, "", ""),
        f!("notifications.right_click", "Botão direito", Choice(&["close_current", "close_all", "context", "do_action"]), "", "close_current = fecha só essa · close_all = fecha todas · context = menu de ações · do_action = executa a ação padrão. O botão do meio fecha todas"),
        f!("notifications.tint", "Cor do tema no fundo", Int { min: 0, max: 60, step: 2 }, "%", "Quanto das cores do wallpaper (matugen) tinge o fundo da notificação"),
        f!("notifications.opacity", "Opacidade do fundo", Int { min: 30, max: 100, step: 2 }, "%", "Menos que 100 deixa o desfoque do picom aparecer atrás"),
        f!("notifications.frame", "Borda", Int { min: 0, max: 6, step: 1 }, "px", ""),
        f!("notifications.show_app", "Mostrar o nome do app", Bool, "", "Linha pequena acima do título"),
        f!("notifications.mascot", "Nori nas notificações", Bool, "", "Avatar da Nori como ícone padrão: dorme nas de baixa urgência e fica brava nas críticas"),
        f!("notifications.progress_bar", "Barra de progresso", Bool, "", "Para volume, brilho etc."),
    ]},
    Section { name: "Painel de mídia", fields: &[
        f!("media.width", "Largura", Int { min: 420, max: 1000, step: 10 }, "px", "Largura do painel que abre ao clicar no título da faixa (player + equalizador)"),
        f!("media.height", "Altura", Int { min: 540, max: 900, step: 10 }, "px", "Altura total. A capa e os faders do equalizador crescem ou encolhem juntos para preencher"),
    ]},
    Section { name: "Central de controle", fields: &[
        f!("central.cards", "Cartões (ordem e visibilidade)", Text, "", "Lista separada por vírgula, na ordem em que aparecem: wifi, bluetooth, dnd, caffeine, night, power. O que não estiver na lista fica escondido. Padrão: todos. (Não é o som de abrir: isso é sounds.control_center)"),
        f!("central.compact", "Modo compacto", Bool, "", "Cartões e linhas mais baixos: cabe mais em telas pequenas (768p)"),
    ]},
    Section { name: "Visão geral", fields: &[
        f!("overview.columns", "Colunas da grade", Int { min: 1, max: 10, step: 1 }, "", "Quantos workspaces por linha na visão geral (Super+Ctrl+Tab ou botão direito nos workspaces da barra)"),
        f!("overview.thumbnails", "Miniaturas dos workspaces escondidos", Bool, "", "Guarda a imagem de cada janela ao sair do workspace, para a visão geral e o Alt+Tab mostrarem as janelas de outros workspaces. Desligue se não quiser que imagens das janelas fiquem em ~/.cache/bspwm-serp/ws-thumbs"),
    ]},
    Section { name: "Menu de energia", fields: &[
        f!("power.confirm", "Pedir confirmação", Bool, "", "Encerrar sessão, reiniciar, desligar e hibernar pedem um segundo toque (Enter ou clique) para confirmar"),
        f!("power.lock_before_suspend", "Bloquear antes de suspender", Bool, "", "A tela já aparece travada quando o computador acorda"),
    ]},
    Section { name: "Sons", fields: &[
        f!("sounds.enabled", "Sons de eventos", Bool, "", "Liga/desliga todos os sons abaixo. Começa desligado. Toca com pw-play/paplay, sem travar nada"),
        f!("sounds.volume", "Volume dos sons", Int { min: 0, max: 100, step: 5 }, "%", "Independente do volume geral do sistema (multiplica por ele)", ("sounds.enabled", "true")),
        f!("sounds.mute_on_dnd", "Mudo no \"não perturbe\"", Bool, "", "Com as notificações pausadas (dunst) nenhum som toca", ("sounds.enabled", "true")),
        f!("sounds.notification", "Notificação", Sound, "", "▶ (clique) ou Espaço toca o som atual · Enter abre a lista (↑↓ ouve, Tab ou o botão ▶ Tocar toca o destacado) · \"(desligado)\" deixa o evento mudo", ("sounds.enabled", "true")),
        f!("sounds.notification_critical", "Notificação crítica", Sound, "", "Urgência crítica do dunst", ("sounds.enabled", "true")),
        f!("sounds.lock", "Bloquear a tela", Sound, "", "Toca quando a tela de bloqueio assume", ("sounds.enabled", "true")),
        f!("sounds.unlock", "Desbloquear", Sound, "", "Senha aceita", ("sounds.enabled", "true")),
        f!("sounds.wrong_password", "Senha errada", Sound, "", "Na tela de bloqueio", ("sounds.enabled", "true")),
        f!("sounds.launcher", "Abrir o launcher", Sound, "", "Alt+Espaço e os modos extras", ("sounds.enabled", "true")),
        f!("sounds.power_menu", "Menu de energia", Sound, "", "Super+Shift+E", ("sounds.enabled", "true")),
        f!("sounds.control_center", "Central de controle", Sound, "", "Super+C", ("sounds.enabled", "true")),
        f!("sounds.screenshot", "Captura de tela", Sound, "", "Depois de uma captura", ("sounds.enabled", "true")),
        f!("sounds.battery_low", "Bateria baixa", Sound, "", "Os avisos de bateria (em vez do som de notificação)", ("sounds.enabled", "true")),
        f!("sounds.monitor", "Monitor conectado/alterado", Sound, "", "Quando a configuração de monitores muda", ("sounds.enabled", "true")),
        f!("sounds.session_start", "Início da sessão", Sound, "", "No login do bspwm", ("sounds.enabled", "true")),
        f!("", "Adicionar um som seu…", AddSound, "", "Digite o caminho de um .wav/.ogg/.mp3/.flac: é copiado para ~/.config/bspwm-serp/sounds/ e aparece nos seletores"),
    ]},
    Section { name: "Teclado", fields: &[
        f!("keyboard.manage", "O Nori configura o teclado", Bool, "", "Ligado: o bspwmrc roda o setxkbmap no login com o layout abaixo. Desligue se o seu layout já vem do sistema/Xorg"),
        f!("keyboard.layout", "Layout", Text, "", "br, us, pt, de, fr… (setxkbmap -layout)", ("keyboard.manage", "true")),
        f!("keyboard.model", "Modelo", Text, "", "abnt2, pc105… (vazio = padrão do sistema)", ("keyboard.manage", "true")),
        f!("keyboard.variant", "Variante", Text, "", "intl, dvorak, colemak… (vazio = nenhuma)", ("keyboard.manage", "true")),
    ]},
    Section { name: "Tmux", fields: &[
        f!("tmux.enabled", "Tema do tmux", Bool, "", "Gera generated/tmux.conf com as cores do wallpaper (barra de status, bordas, seleção) e o recarrega nos tmux abertos. Só vale depois de `./install.sh tmux` (ou `nori tmux install`), que acrescenta UMA linha no fim do seu tmux.conf"),
        f!("tmux.auto_session", "Uma sessão por terminal", Bool, "", "Cada terminal novo abre uma sessão nova do tmux, e ela some (com as janelas) quando o terminal fecha. Vale para o ghostty e o kitty (pelo arquivo de cores gerado); `nori tmux shell` faz o mesmo à mão"),
        f!("tmux.style", "Estilo da barra de status", Choice(&["pilulas", "classico", "minimalista"]), "", "", ("tmux.enabled", "true")),
        f!("tmux.status_position", "  posição da barra", Choice(&["bottom", "top"]), "", "", ("tmux.enabled", "true")),
        f!("tmux.titles", "Título do terminal com a sessão", Bool, "", "O título vira \"[sessão] janela\": a visão geral do tmux (Super+Alt+Tab) usa isso para achar o terminal de cada sessão", ("tmux.enabled", "true")),
        f!("tmux.mouse", "Mouse", Bool, "", "Clique para escolher painel/janela, arraste para redimensionar, roda para rolar", ("tmux.enabled", "true")),
        f!("tmux.vi_keys", "Teclas do vim no modo de cópia", Bool, "", "mode-keys vi", ("tmux.enabled", "true")),
        f!("tmux.clipboard", "Copiar para o clipboard do sistema", Bool, "", "set-clipboard on: o que você copia no tmux vai também para o clipboard (e para o histórico do Nori)", ("tmux.enabled", "true")),
        f!("tmux.passthrough", "Passar imagens e escapes", Bool, "", "allow-passthrough on: o `nori` e o `nori fetch` mostram a Nori em alta resolução dentro do tmux (ghostty/kitty)", ("tmux.enabled", "true")),
        f!("tmux.history", "Histórico (linhas)", Int { min: 0, max: 200000, step: 5000 }, "", "0 = não mexe no valor do seu tmux.conf", ("tmux.enabled", "true")),
    ]},
    Section { name: "Terminal / Apps", fields: &[
        f!("terminal.command", "Terminal padrão", Program(TERMS), "", "Aberto pelo atalho do terminal"),
        f!("terminal.opacity", "Opacidade do terminal", Int { min: 30, max: 100, step: 5 }, "%", "Precisa de picom + blur para ficar bonito"),
        f!("terminal.blur", "Blur do terminal", Bool, "", ""),
        f!("terminal.padding", "Margem interna", Int { min: 0, max: 40, step: 1 }, "px", ""),
        f!("apps.file_manager", "Gerenciador de arquivos", Program(FILES), "", ""),
        f!("apps.browser", "Navegador", Program(BROWSERS), "", ""),
        f!("fetch.logo", "Logo do `nori fetch`", Choice(&["nori", "arch", "linux", "arquivo"]), "", "O logo que gira (e o do fastfetch): nori = a iguana · arch · linux = pinguim · arquivo = a sua imagem (campo abaixo). Também: nori fetch --logo ~/logo.png"),
        f!("fetch.style", "  estilo do logo", Choice(&["auto", "ascii", "cores", "letras"]), "", "ascii = a imagem em letras e algarismos nas cores do tema, girando como moeda (padrão) · cores = blocos coloridos (terminal 24 bits) · letras = nuvem 3D de letras e algarismos · auto = ascii para a Nori e imagens suas, letras 3D para Arch e pinguim"),
        f!("fetch.logo_file", "  imagem do seu logo", Text, "", "PNG com fundo transparente (ou de cor lisa), de qualquer distribuição ou projeto. Vale com o logo = arquivo", ("fetch.logo", "arquivo")),
    ]},
    Section { name: "Bloqueio", fields: &[
        f!("lock.engine", "Tela de bloqueio", Choice(&["serp", "i3lock"]), "", "serp = relógio grande, campo de senha com pontos e a iguana Nori · i3lock = i3lock-color com anel (mais simples)"),
        f!("lock.mascot", "Mascote (iguana)", Bool, "", "Passeia pela tela de bloqueio, faz pausas e vai espiar embaixo do campo de senha quando você digita", ("lock.engine", "serp")),
        f!("lock.mascot_scale", "  tamanho", Int { min: 50, max: 300, step: 5 }, "%", "125 = o tamanho do desenho original", ("lock.mascot", "true")),
        f!("lock.mascot_colors", "  cores", Choice(&["albina", "tema"]), "", "albina = pastel original (branca com rosa) · tema = pintada com as cores do matugen", ("lock.mascot", "true")),
        f!("lock.fade", "Fade ao bloquear/desbloquear", Bool, "", "Ao bloquear a interface surge suave sobre o papel de parede; ao desbloquear ela some e a tela revela a área de trabalho (o fade final precisa do picom)", ("lock.engine", "serp")),
        f!("lock.fade_ms", "  duração", Int { min: 100, max: 2000, step: 50 }, "ms", "", ("lock.fade", "true")),
        f!("lock.moods", "Humor da Nori", Bool, "", "Ela dorme (olhos fechados e Zzz) quando você fica parado e fica brava quando a senha está errada", ("lock.mascot", "true")),
        f!("lock.sleep_after", "  dorme após", Int { min: 5, max: 300, step: 5 }, "s", "Sem tocar em nada", ("lock.moods", "true")),
        f!("lock.media", "Mídia tocando na tela de bloqueio", Bool, "", "Chip com artista e título (playerctl). Desligue se não quiser que apareça com a tela bloqueada", ("lock.engine", "serp")),
        f!("lock.notif_count", "Quantidade de notificações", Bool, "", "Chip só com o NÚMERO de notificações que chegaram enquanto bloqueado, nunca o conteúdo", ("lock.engine", "serp")),
        f!("lock.screen_off", "Apagar o monitor após", Int { min: 0, max: 600, step: 10 }, "s", "Sem tocar em nada (0 = nunca)", ("lock.engine", "serp")),
        f!("lock.source", "Fundo", Choice(&["wallpaper", "color"]), "", "wallpaper = o seu wallpaper (ou um quadro do vídeo) desfocado · color = cor do tema"),
        f!("lock.blur", "Desfoque", Int { min: 0, max: 40, step: 1 }, "", "0 = nítido", ("lock.source", "wallpaper")),
        f!("lock.dim", "Escurecer o fundo", Int { min: 0, max: 80, step: 5 }, "%", "O papel de parede aparece como é; um pouco de escuro ajuda o relógio a ficar legível", ("lock.source", "wallpaper")),
        f!("lock.clock", "Relógio", Bool, "", ""),
        f!("lock.date", "Data", Bool, "", "", ("lock.clock", "true")),
        f!("lock.time_size", "Tamanho do relógio", Int { min: 20, max: 120, step: 2 }, "px", "", ("lock.clock", "true")),
        f!("lock.ring", "Anel de digitação", Bool, "", "Mostra cada tecla digitada e fica vermelho se a senha estiver errada"),
        f!("lock.ring_radius", "Tamanho do anel", Int { min: 60, max: 220, step: 5 }, "px", "", ("lock.ring", "true")),
    ]},
    Section { name: "Perfis", fields: &[
        f!("perf.mode", "Perfil", Choice(&["auto", "estiloso", "rapido", "bateria", "apresentacao"]), "", "auto: bateria quando desconectado · estiloso: tudo como configurado · rapido: sem blur e animações curtas · bateria: economia total · apresentacao: sem animações, sem notificações, tela sempre ligada. Atalho: Super+Ctrl+P"),
        f!("perf.on_battery", "  no auto, na bateria usar", Choice(&["bateria", "rapido", "estiloso"]), "", "Perfil que o modo automático escolhe quando o carregador é desconectado", ("perf.mode", "auto")),
        f!("perf.battery_hz", "  taxa de atualização na bateria", Int { min: 0, max: 144, step: 6 }, "Hz", "0 não mexe. O painel só aceita as taxas que oferece (veja `xrandr`); ao sair do perfil volta à maior"),
        f!("perf.power_profile", "  perfil de energia do sistema", Bool, "", "No perfil bateria troca para economia (power-profiles-daemon) e restaura depois"),
    ]},
    Section { name: "Bateria", fields: &[
        f!("battery.warn", "Avisar bateria baixa", Bool, "", "Notificação a cada nível, uma vez por descarga; some ao ligar o carregador"),
        f!("battery.low", "1º aviso", Int { min: 5, max: 60, step: 1 }, "%", "", ("battery.warn", "true")),
        f!("battery.very_low", "2º aviso (urgente)", Int { min: 3, max: 40, step: 1 }, "%", "", ("battery.warn", "true")),
        f!("battery.critical", "Crítico", Int { min: 1, max: 20, step: 1 }, "%", "", ("battery.warn", "true")),
    ]},
    Section { name: "Modo noturno", fields: &[
        f!("night.enabled", "Modo noturno ligado", Bool, "", "Filtro de luz azul pelo horário. Super+N liga/desliga na hora (usa o redshift)"),
        f!("night.start", "Começa às", Time, "", "Início da noite (HH:MM)", ("night.enabled", "true")),
        f!("night.end", "Termina às", Time, "", "Fim da noite (HH:MM)", ("night.enabled", "true")),
        f!("night.temperature", "Temperatura à noite", Int { min: 1500, max: 6500, step: 100 }, "K", "Menor = mais alaranjado. 6500 = sem filtro", ("night.enabled", "true")),
        f!("night.brightness", "Brilho à noite", Int { min: 40, max: 100, step: 5 }, "%", "", ("night.enabled", "true")),
        f!("night.day_temperature", "Temperatura de dia", Int { min: 4000, max: 6500, step: 100 }, "K", "6500 = cor natural da tela", ("night.enabled", "true")),
        f!("night.transition_min", "Transição", Int { min: 0, max: 180, step: 5 }, "min", "Quanto tempo leva para mudar de dia para noite", ("night.enabled", "true")),
        f!("", "Pré-visualizar agora (6 s)…", NightPreview, "", "Mostra o filtro com a intensidade configurada por 6 segundos e volta ao normal"),
    ]},
    Section { name: "Clipboard", fields: &[
        f!("clipboard.enabled", "Histórico ligado", Bool, "", "Super+V abre a lista. Atenção: o histórico pode guardar senhas copiadas — fica só no seu usuário (modo 600)"),
        f!("clipboard.retention_days", "Guardar por", Int { min: 1, max: 30, step: 1 }, "dias", "Itens mais antigos são apagados sozinhos", ("clipboard.enabled", "true")),
        f!("clipboard.max_entries", "Máximo de itens", Int { min: 50, max: 1000, step: 50 }, "", "", ("clipboard.enabled", "true")),
        f!("clipboard.max_item_kb", "Tamanho máximo por item", Int { min: 16, max: 4096, step: 64 }, "KB", "Textos maiores não são guardados", ("clipboard.enabled", "true")),
        f!("clipboard.images", "Guardar imagens", Bool, "", "Prints e imagens copiadas (aparecem como miniatura na lista)", ("clipboard.enabled", "true")),
        f!("clipboard.auto_paste", "Colar ao escolher", Bool, "", "Envia Ctrl+V depois de escolher um item (não funciona em terminais que usam Ctrl+Shift+V)", ("clipboard.enabled", "true")),
        f!("clipboard.primary", "Guardar seleção do mouse", Bool, "", "Também registra o texto selecionado com o mouse", ("clipboard.enabled", "true")),
        f!("", "No histórico agora", ClipStats, "", "Itens guardados, tamanho e idade do mais antigo"),
        f!("", "Limpar histórico…", ClipClear, "", "Apaga todos os itens guardados"),
    ]},
    Section { name: "Capturas", fields: &[
        f!("screenshot.save", "Salvar arquivo", Bool, "", "PNG na pasta abaixo"),
        f!("screenshot.dir", "Pasta", Text, "", "Onde salvar (aceita ~/)", ("screenshot.save", "true")),
        f!("screenshot.copy", "Copiar para a área de transferência", Bool, "", "Cola direto no Discord, navegador etc."),
        f!("screenshot.notify", "Notificação", Bool, "", "Mostra miniatura; clicar em 'Abrir' abre a imagem"),
        f!("screenshot.on_release", "Capturar ao soltar o mouse", Bool, "", "Tira a captura assim que terminar de arrastar, sem clicar em Capturar"),
        f!("screenshot.remember", "Lembrar a última seleção", Bool, "", "O overlay reabre com a região anterior (bom para repetir a mesma área)"),
        f!("screenshot.cursor", "Incluir o cursor", Bool, "", ""),
        f!("screenshot.video_dir", "Pasta dos vídeos", Text, "", "Gravações de tela (MP4)"),
        f!("screenshot.video_fps", "FPS do vídeo", Int { min: 15, max: 144, step: 5 }, "fps", ""),
        f!("screenshot.video_desktop_audio", "Gravar áudio do sistema", Bool, "", "Lembra a última escolha feita no overlay"),
        f!("screenshot.video_mic", "Gravar microfone", Bool, "", ""),
        f!("screenshot.delay", "Atraso", Int { min: 0, max: 15, step: 1 }, "s", "Espera antes de capturar (para abrir menus)"),
    ]},
    Section { name: "Telas", fields: &[
        f!("display.hotplug", "Vigiar conexão de monitores", Bool, "", "Detecta quando um monitor/projetor é ligado ou desligado"),
        f!("display.panel_monitor", "Painéis abrem no monitor", Choice(&["primary", "pointer", "focused"]), "", "primary = o principal; pointer = onde está o mouse; focused = o da janela em foco (central de controle e demais painéis)"),
        f!("display.on_connect", "Ao conectar um novo", Choice(DISP_CONNECT), "", "extend = estende; mirror = duplica (projetor); nothing = não faz nada", ("display.hotplug", "true")),
        f!("display.workspaces", "Workspaces", Choice(DISP_WS), "", "primary = os 10 no principal; split = divide entre os monitores (vale após reiniciar o bspwm)"),
    ]},
    Section { name: "Clima", fields: &[
        f!("weather.enabled", "Clima ligado", Bool, "", "Faz requisições à open-meteo (e geolocalização por IP se 'auto')"),
        f!("weather.location", "Localização", Text, "", "'auto' (por IP) ou o nome de uma cidade", ("weather.enabled", "true")),
        f!("weather.unit", "Unidade", Choice(UNITS), "", "metric = °C, imperial = °F", ("weather.enabled", "true")),
        f!("weather.interval_min", "Atualizar a cada", Int { min: 5, max: 180, step: 5 }, "min", "", ("weather.enabled", "true")),
    ]},
    Section { name: "Dev", fields: &[
        f!("dev.interval", "Atualizar a cada", Int { min: 2, max: 60, step: 1 }, "s", "Intervalo das consultas dos módulos de programador na barra"),
        f!("dev.engine", "Engine de containers", Choice(&["auto", "docker", "podman"]), "", "auto usa o primeiro que encontrar"),
        f!("dev.proxy_host", "Proxy: host", Text, "", "Usado pelo botão de proxy (ajuste do sistema, vale para GTK e navegadores)"),
        f!("dev.proxy_port", "Proxy: porta", Int { min: 1, max: 65535, step: 1 }, "", ""),
        f!("dev.icon_git", "Ícone: git", Text, "", ""),
        f!("dev.icon_containers", "Ícone: containers", Text, "", ""),
        f!("dev.icon_ports", "Ícone: portas", Text, "", ""),
        f!("dev.icon_vpn", "Ícone: VPN", Text, "", ""),
        f!("dev.icon_disks", "Ícone: discos", Text, "", ""),
        f!("dev.icon_resources", "Ícone: recursos", Text, "", ""),
    ]},
];

/// Nome da aba especial de atalhos (sempre a última).
pub const KEYS_TAB: &str = "Atalhos";

/// Grupos da barra lateral do configurador: (nome, ícone).
pub const GROUPS: &[(&str, &str)] = &[("Aparência", "󰏘"), ("Desktop", "󰍹"), ("Sistema", "󰒓"), ("Gerenciar", "󰑓")];

/// Grupo (índice em GROUPS) de cada aba, pelo nome. As abas especiais (atalhos, presets, autostart, regras, monitores) são "Gerenciar".
pub fn group_of(name: &str) -> usize {
    match name {
        "Aparência" | "Tema" | "Tema por horário" | "Fontes" | "Ícones" | "Temas dos apps" | "Movimento" | "Tela cheia" => 0,
        "Barra" | "Canvas" | "Launcher" | "Notificações" | "Painel de mídia" | "Central de controle" | "Visão geral" | "Menu de energia" | "Terminal / Apps" | "Tmux" | "Teclado" | "Sons" => 1,
        "Bloqueio" | "Perfis" | "Bateria" | "Modo noturno" | "Clipboard" | "Capturas" | "Telas" | "Clima" | "Dev" => 2,
        _ => 3,
    }
}

/// Ícone (Nerd Font) de cada aba.
pub fn tab_icon(name: &str) -> &'static str {
    match name {
        "Aparência" => "󰏘",
        "Tema" => "󰸌",
        "Tema por horário" => "󰥔",
        "Fontes" => "󰛖",
        "Ícones" => "󰀻",
        "Temas dos apps" => "󰆧",
        "Movimento" => "󰐊",
        "Tela cheia" => "󰊓",
        "Barra" => "󰕮",
        "Canvas" => "󰋩",
        "Launcher" => "󰍉",
        "Notificações" => "󰂚",
        "Painel de mídia" => "󰎆",
        "Central de controle" => "󰕮",
        "Visão geral" => "󰍹",
        "Menu de energia" => "󰐥",
        "Terminal / Apps" => "󰆍",
        "Tmux" => "󰙀",
        "Teclado" => "󰌌",
        "Sons" => "󰕾",
        "Bloqueio" => "󰌾",
        "Perfis" => "󰓅",
        "Bateria" => "󰁹",
        "Modo noturno" => "󰖔",
        "Clipboard" => "󰅍",
        "Capturas" => "󰄀",
        "Telas" => "󰍹",
        "Clima" => "󰖙",
        "Dev" => "󰅩",
        KEYS_TAB => "󰌌",
        "Presets" => "󰏫",
        "Autostart" => "󰁪",
        "Regras de apps" => "󰒓",
        _ => "󰍹",
    }
}

/// Procura campos pelo texto (todas as palavras precisam aparecer no rótulo, no caminho, na ajuda ou no nome da aba).
/// Os que casam no RÓTULO vêm primeiro, depois no caminho, no nome da aba e, por último, só na ajuda.
/// Devolve (aba, índice do campo), até `max` resultados.
pub fn search(query: &str, max: usize) -> Vec<(usize, usize)> {
    let terms: Vec<String> = query.to_lowercase().split_whitespace().map(String::from).collect();
    if terms.is_empty() {
        return vec![];
    }
    let mut hits: Vec<(u8, usize, usize)> = vec![];
    for (ti, sec) in SECTIONS.iter().enumerate() {
        for (fi, f) in sec.fields.iter().enumerate() {
            let (label, path, tab) = (f.label.to_lowercase(), f.path.to_lowercase(), sec.name.to_lowercase());
            let all = |h: &str| terms.iter().all(|t| h.contains(t));
            let rank = if all(&label) {
                0
            } else if all(&format!("{label} {tab}")) {
                1
            } else if all(&path) {
                2
            } else if all(&format!("{label} {path} {tab} {}", f.help.to_lowercase())) {
                3
            } else {
                continue;
            };
            hits.push((rank, ti, fi));
        }
    }
    hits.sort_by_key(|h| h.0); // estável: dentro de cada nível, a ordem das abas
    hits.into_iter().take(max).map(|(_, t, f)| (t, f)).collect()
}

pub fn tab_count() -> usize {
    SECTIONS.len() + 5
}

pub fn tab_name(i: usize) -> &'static str {
    match SECTIONS.get(i) {
        Some(s) => s.name,
        None if i == SECTIONS.len() => KEYS_TAB,
        None if i == SECTIONS.len() + 1 => "Presets",
        None if i == SECTIONS.len() + 2 => "Autostart",
        None if i == SECTIONS.len() + 3 => "Regras de apps",
        None => "Monitores",
    }
}

pub fn find(path: &str) -> Option<&'static Field> {
    SECTIONS.iter().flat_map(|s| s.fields.iter()).find(|f| f.path == path)
}

pub fn is_active(s: &Settings, f: &Field) -> bool {
    match f.needs {
        None => true,
        Some((p, v)) => s.get(p).as_deref() == Some(v),
    }
}

fn installed(cands: &[&str]) -> Vec<String> {
    cands
        .iter()
        .filter(|c| Command::new("sh").args(["-c", &format!("command -v {c}")]).output().map(|o| o.status.success()).unwrap_or(false))
        .map(|c| c.to_string())
        .collect()
}

fn lines(cmd: &str, args: &[&str]) -> Vec<String> {
    Command::new(cmd)
        .args(args)
        .output()
        .map(|o| String::from_utf8_lossy(&o.stdout).lines().map(String::from).collect())
        .unwrap_or_default()
}

pub fn fonts() -> Vec<String> {
    let set: BTreeSet<String> = lines("fc-list", [":", "family"].as_ref())
        .into_iter()
        .filter_map(|l| l.split(',').next().map(|s| s.trim().to_string()))
        .filter(|s| !s.is_empty())
        .collect();
    set.into_iter().collect()
}

/// Famílias monoespaçadas instaladas.
pub fn mono_fonts() -> Vec<String> {
    let set: BTreeSet<String> = lines("fc-list", [":spacing=100", "family"].as_ref())
        .into_iter()
        .chain(lines("fc-list", [":spacing=90", "family"].as_ref()))
        .filter_map(|l| l.split(',').next().map(|s| s.trim().to_string()))
        .filter(|s| !s.is_empty())
        .collect();
    set.into_iter().collect()
}

pub fn cursor_themes() -> Vec<String> {
    let mut set = BTreeSet::new();
    set.insert("default".to_string());
    let home = dirs::home_dir().unwrap_or_default();
    for base in ["/usr/share/icons".into(), home.join(".local/share/icons"), home.join(".icons")] {
        if let Ok(rd) = std::fs::read_dir(base) {
            for e in rd.flatten() {
                if e.path().join("cursors").is_dir() {
                    set.insert(e.file_name().to_string_lossy().to_string());
                }
            }
        }
    }
    set.into_iter().collect()
}

pub fn icon_themes() -> Vec<String> {
    let mut set = BTreeSet::new();
    let home = dirs::home_dir().unwrap_or_default();
    for base in ["/usr/share/icons".into(), home.join(".local/share/icons"), home.join(".icons")] {
        if let Ok(rd) = std::fs::read_dir(base) {
            for e in rd.flatten() {
                let p = e.path();
                // tema de ícones de apps tem Apps/ ou apps/; ignora temas só de cursor
                if p.join("index.theme").exists() && !p.join("cursors").exists() {
                    set.insert(e.file_name().to_string_lossy().to_string());
                }
            }
        }
    }
    set.into_iter().collect()
}

/// Itens do seletor para cada tipo de campo.
pub fn options(kind: Kind) -> Vec<String> {
    match kind {
        Font => fonts(),
        MonoFont => mono_fonts(),
        Theme => crate::palette::THEMES.iter().map(|s| s.to_string()).collect(),
        IconTheme => icon_themes(),
        CursorTheme => cursor_themes(),
        Icon(role) => crate::icons::options(role),
        Program(c) => installed(c),
        Sound => crate::sound::picker_items(),
        Choice(c) => c.iter().map(|s| s.to_string()).collect(),
        _ => vec![],
    }
}

#[cfg(test)]
mod nav_tests {
    use super::*;

    #[test]
    fn toda_aba_tem_grupo_e_icone() {
        for i in 0..tab_count() {
            let n = tab_name(i);
            assert!(group_of(n) < GROUPS.len(), "{n}");
            assert!(!tab_icon(n).is_empty(), "{n}");
        }
        // as abas de um grupo ficam juntas (a barra lateral mostra um cabeçalho por grupo)
        let gs: Vec<usize> = (0..tab_count()).map(|i| group_of(tab_name(i))).collect();
        assert!(gs.windows(2).all(|w| w[0] <= w[1]), "grupos fora de ordem: {gs:?}");
    }

    #[test]
    fn busca_acha_por_rotulo_caminho_e_ajuda() {
        let r = search("opacidade", 50);
        assert!(!r.is_empty());
        assert!(r.iter().all(|(t, f)| format!("{} {} {}", SECTIONS[*t].fields[*f].label, SECTIONS[*t].fields[*f].path, SECTIONS[*t].fields[*f].help).to_lowercase().contains("opacidade") || SECTIONS[*t].name.to_lowercase().contains("opacidade")));
        assert!(search("launcher.preset", 5).iter().any(|(t, f)| SECTIONS[*t].fields[*f].path == "launcher.preset"));
        assert!(search("zzzz-nao-existe", 5).is_empty());
        assert!(search("   ", 5).is_empty(), "busca vazia não lista tudo");
        assert!(search("borda", 3).len() <= 3, "respeita o limite");
        // várias palavras: todas precisam aparecer
        assert!(search("barra preset", 20).iter().any(|(t, f)| SECTIONS[*t].fields[*f].path == "bar.preset"));
    }
}
