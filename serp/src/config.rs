// SPDX-License-Identifier: MIT
// Copyright (c) 2026 Nori contributors
use crate::paths;
use anyhow::{Context, Result, bail};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeMap;

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(default)]
pub struct Appearance {
    pub gap: u32,
    pub border_width: u32,
    pub corner_radius: u32,
    pub blur: bool,
    pub blur_strength: u32,
    pub shadows: bool,
    pub shadow_radius: u32,
    pub animations: bool,
    pub inactive_opacity: u32,
    pub focus_follows_mouse: bool,
    /// "default" = não mexe no cursor do sistema
    pub cursor_theme: String,
    pub cursor_size: u32,
}
impl Default for Appearance {
    fn default() -> Self {
        Self {
            gap: 10,
            border_width: 2,
            corner_radius: 16,
            blur: true,
            blur_strength: 6,
            shadows: true,
            shadow_radius: 24,
            animations: true,
            inactive_opacity: 100,
            focus_follows_mouse: true,
            cursor_theme: "default".into(),
            cursor_size: 24,
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(default)]
pub struct Modules {
    pub power: bool,
    /// engrenagem ao lado do botão de energia: abre/esconde um terminal com o serp
    pub settings: bool,
    pub workspaces: bool,
    pub media: bool,
    pub clock: bool,
    pub weather: bool,
    pub keyboard: bool,
    pub network: bool,
    pub bluetooth: bool,
    pub volume: bool,
    pub battery: bool,
    // ferramentas para programadores (desligadas por padrão: cada uma consulta o sistema)
    pub git: bool,
    pub containers: bool,
    pub ports: bool,
    pub vpn: bool,
    pub disks: bool,
    pub resources: bool,
    /// título da janela em foco (só barra horizontal)
    pub title: bool,
    /// CPU / RAM / temperatura (só barra horizontal)
    pub sysmon: bool,
}
impl Default for Modules {
    fn default() -> Self {
        Self {
            power: true,
            settings: true,
            workspaces: true,
            media: true,
            clock: true,
            weather: true,
            keyboard: true,
            network: true,
            bluetooth: true,
            volume: true,
            battery: true,
            git: false,
            containers: false,
            ports: false,
            vpn: false,
            disks: false,
            resources: false,
            title: true,
            sysmon: true,
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(default)]
pub struct Bar {
    pub enabled: bool,
    pub position: String,
    pub width: u32,
    pub margin: u32,
    pub length: u32,
    pub opacity: u32,
    pub radius: u32,
    /// onde abrir a barra: "primary", "all" ou o índice do monitor ("0", "1"…)
    pub monitor: String,
    /// "dots" ou "numbers"
    pub workspace_style: String,
    pub clock_24h: bool,
    pub show_seconds: bool,
    /// duração da animação das bolinhas de workspace na barra (independente da animação das janelas); 0 = instantâneo
    pub ws_anim_ms: u32,
    /// "islands" = cada módulo numa pílula própria (como no rice2/Serpantinum); "solid" = faixa única
    pub style: String,
    /// opacidade das pílulas no estilo islands (%)
    pub island_opacity: u32,
    /// "icon" ou "circle" (anel que se enche com a carga)
    pub battery_style: String,
    /// estilo pronto (troca os campos visuais de uma vez; depois dá para ajustar)
    pub preset: String,
    pub modules: Modules,
}

pub const BAR_PRESETS: &[&str] = &["ilhas", "minimalista", "compacta", "flutuante", "vidro", "cheia"];

impl Bar {
    /// Campos visuais de cada estilo (posição e monitor ficam como estão). `minimalista` também reduz os módulos de interface
    /// ao essencial; os módulos de desenvolvimento nunca são tocados.
    pub fn with_preset(&self, name: &str) -> Bar {
        let mut b = self.clone();
        // (estilo, espessura, margem, comprimento, opacidade, raio, opacidade das ilhas, workspaces, segundos, bateria)
        let (style, width, margin, length, opacity, radius, island, ws, secs, bat) = match name {
            "minimalista" => ("solid", 32, 0, 100, 55, 0, 0, "dots", false, "icon"),
            "compacta" => ("islands", 34, 4, 100, 80, 12, 85, "dots", false, "icon"),
            "flutuante" => ("islands", 48, 16, 70, 70, 26, 85, "dots", true, "circle"),
            "vidro" => ("solid", 40, 10, 96, 45, 20, 60, "dots", false, "circle"),
            "cheia" => ("solid", 50, 0, 100, 95, 0, 0, "numbers", true, "circle"),
            _ => ("islands", 44, 8, 98, 88, 18, 92, "dots", true, "circle"),
        };
        b.style = style.into();
        b.width = width;
        b.margin = margin;
        b.length = length;
        b.opacity = opacity;
        b.radius = radius;
        b.island_opacity = island.max(30);
        b.workspace_style = ws.into();
        b.show_seconds = secs;
        b.battery_style = bat.into();
        if name == "minimalista" {
            let m = &mut b.modules;
            (m.media, m.weather, m.keyboard, m.bluetooth, m.settings, m.sysmon) = (false, false, false, false, false, false);
        }
        b.preset = name.into();
        b
    }

    pub fn matches_preset(&self) -> bool {
        *self == self.with_preset(&self.preset)
    }
}

impl Default for Bar {
    fn default() -> Self {
        Self {
            enabled: true,
            position: "left".into(),
            width: 44,
            margin: 8,
            length: 98,
            opacity: 88,
            radius: 18,
            monitor: "primary".into(),
            workspace_style: "dots".into(),
            clock_24h: true,
            show_seconds: true,
            ws_anim_ms: 140,
            style: "islands".into(),
            island_opacity: 92,
            battery_style: "circle".into(),
            preset: "ilhas".into(),
            modules: Modules::default(),
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(default)]
pub struct Launcher {
    pub width: u32,
    pub radius: u32,
    pub opacity: u32,
    pub lines: u32,
    pub position: String,
    pub icons: bool,
    pub icon_theme: String,
    pub placeholder: String,
    /// Ctrl+Tab no launcher troca para a calculadora (qalc ou avaliador próprio)
    pub calculator: bool,
    /// modos extras (Ctrl+Tab): janelas, ssh, emoji, arquivos e web
    pub extra_modes: bool,
    /// buscador usado quando você digita sem atalho no modo web: duckduckgo | google | brave | startpage
    pub web_engine: String,
    /// aparência: lista | grade; colunas (na grade); avatar da Nori na busca; barra de modos; ícone de lupa
    pub layout: String,
    pub columns: u32,
    pub avatar: bool,
    pub mode_bar: bool,
    pub search_icon: bool,
    /// borda de destaque (0 = sem borda) e a cor dela: primary | secondary | tertiary | outline
    pub border: u32,
    pub border_color: String,
    /// item selecionado: preenchido | barra | contorno
    pub selected: String,
    pub icon_size: u32,
    pub item_radius: u32,
    pub padding: u32,
    /// busca em cima ou embaixo da lista
    pub input_position: String,
    /// 0 = usa o tamanho da fonte do sistema
    pub font_size: u32,
    /// itens com descrição numa segunda linha (apps) e dicas de teclas no topo
    pub two_line: bool,
    pub hints: bool,
    /// texto no painel lateral (layout "painel"); {user} vira o seu nome
    pub greeting: String,
    /// estilo pronto (troca todos os campos visuais de uma vez; depois dá para ajustar à vontade)
    pub preset: String,
}
pub const LAUNCHER_PRESETS: &[&str] = &["nori", "minimalista", "compacto", "classico", "spotlight", "grade", "vidro"];

impl Launcher {
    /// Campos visuais de cada estilo; o resto (ícones do tema, textos, modos extras, buscador) fica como está.
    pub fn with_preset(&self, name: &str) -> Launcher {
        let mut l = self.clone();
        let (layout, cols, avatar, bar, lupa, border, bcol, sel, isz, irad, pad, inp, two, hints, width, rad, op, lines, icons, pos) = match name {
            "minimalista" => ("lista", 3, false, false, false, 0, "primary", "barra", 28, 10, 10, "top", false, false, 520, 14, 100, 6, true, "center"),
            "compacto" => ("lista", 3, false, false, true, 1, "outline", "barra", 24, 8, 8, "top", false, false, 460, 12, 100, 7, true, "top"),
            "classico" => ("lista", 3, false, false, false, 0, "primary", "preenchido", 16, 0, 6, "top", false, false, 700, 0, 100, 12, false, "top"),
            "spotlight" => ("lista", 3, false, false, true, 0, "primary", "preenchido", 40, 16, 16, "top", true, false, 700, 24, 96, 6, true, "top"),
            "grade" => ("grade", 4, true, true, true, 2, "primary", "contorno", 56, 16, 14, "top", false, true, 760, 26, 100, 3, true, "center"),
            "vidro" => ("painel", 3, true, true, true, 1, "outline", "preenchido", 32, 16, 16, "top", true, true, 620, 28, 78, 9, true, "center"),
            _ => ("painel", 3, true, true, true, 2, "primary", "preenchido", 32, 12, 14, "top", true, true, 620, 18, 100, 8, true, "center"),
        };
        l.layout = layout.into();
        l.columns = cols;
        l.avatar = avatar;
        l.mode_bar = bar;
        l.search_icon = lupa;
        l.border = border;
        l.border_color = bcol.into();
        l.selected = sel.into();
        l.icon_size = isz;
        l.item_radius = irad;
        l.padding = pad;
        l.input_position = inp.into();
        l.two_line = two;
        l.hints = hints;
        l.width = width;
        l.radius = rad;
        l.opacity = op;
        l.lines = lines;
        l.icons = icons;
        l.position = pos.into();
        l.font_size = 0;
        l.preset = name.into();
        l
    }

    /// Os campos visuais ainda batem com o preset escolhido?
    pub fn matches_preset(&self) -> bool {
        *self == self.with_preset(&self.preset)
    }
}

impl Default for Launcher {
    fn default() -> Self {
        Self {
            width: 620,
            radius: 18,
            opacity: 100,
            lines: 8,
            position: "center".into(),
            icons: true,
            icon_theme: "Papirus-Dark".into(),
            placeholder: "O que a Nori procura hoje?".into(),
            calculator: true,
            extra_modes: true,
            web_engine: "duckduckgo".into(),
            layout: "painel".into(),
            columns: 3,
            avatar: true,
            mode_bar: true,
            search_icon: true,
            border: 2,
            border_color: "primary".into(),
            selected: "preenchido".into(),
            icon_size: 32,
            item_radius: 12,
            padding: 14,
            input_position: "top".into(),
            font_size: 0,
            two_line: true,
            hints: true,
            greeting: "Olá, {user}".into(),
            preset: "nori".into(),
        }
    }
}

/// Suporte ao tmux (ver tmuxcfg.rs): tema gerado, sessão por terminal e opções que o Nori acrescenta no FIM do seu tmux.conf
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(default)]
pub struct Tmux {
    /// gera generated/tmux.conf (cores do wallpaper, barra de status, bordas) e o recarrega nos tmux abertos
    pub enabled: bool,
    /// cada terminal abre uma sessão NOVA do tmux, que desaparece (com suas janelas) quando o terminal fecha
    pub auto_session: bool,
    /// top | bottom
    pub status_position: String,
    /// pilulas | classico | minimalista
    pub style: String,
    pub mouse: bool,
    /// teclas do vim no modo de cópia (mode-keys vi)
    pub vi_keys: bool,
    /// copia para a área de transferência do sistema (set-clipboard on)
    pub clipboard: bool,
    /// deixa imagens e escapes passarem pelo tmux (allow-passthrough on)
    pub passthrough: bool,
    /// título do terminal = "[sessão] janela": é como a visão geral acha o terminal certo
    pub titles: bool,
    /// linhas de histórico (0 = não mexe no valor do seu tmux.conf)
    pub history: u32,
}
impl Default for Tmux {
    fn default() -> Self {
        Self { enabled: true, auto_session: false, status_position: "bottom".into(), style: "pilulas".into(), mouse: false, vi_keys: false, clipboard: true, passthrough: true, titles: true, history: 0 }
    }
}

/// Sons de eventos (ver sound.rs). Cada campo de evento é um nome/arquivo de som; vazio = mudo. Tudo desligado até `enabled`.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(default)]
pub struct Sounds {
    pub enabled: bool,
    /// 0–100
    pub volume: u32,
    /// em "não perturbe" (dunst pausado) nenhum som toca
    pub mute_on_dnd: bool,
    pub notification: String,
    pub notification_critical: String,
    pub lock: String,
    pub unlock: String,
    pub wrong_password: String,
    pub launcher: String,
    pub power_menu: String,
    pub control_center: String,
    pub screenshot: String,
    pub battery_low: String,
    pub monitor: String,
    pub session_start: String,
}
impl Default for Sounds {
    fn default() -> Self {
        Self { enabled: false, volume: 70, mute_on_dnd: true, notification: "nori-notify".into(), notification_critical: "nori-alert".into(), lock: "nori-lock".into(), unlock: "nori-unlock".into(), wrong_password: "nori-error".into(), launcher: "nori-pop".into(), power_menu: "nori-pop".into(), control_center: "nori-pop".into(), screenshot: "nori-shutter".into(), battery_low: "nori-alert".into(), monitor: "nori-chime".into(), session_start: "nori-chime".into() }
    }
}
impl Sounds {
    /// Arquivo associado a um evento (None se o evento não existe).
    pub fn file(&self, event: &str) -> Option<&str> {
        match event {
            "notification" => Some(&self.notification),
            "notification_critical" => Some(&self.notification_critical),
            "lock" => Some(&self.lock),
            "unlock" => Some(&self.unlock),
            "wrong_password" => Some(&self.wrong_password),
            "launcher" => Some(&self.launcher),
            "power_menu" => Some(&self.power_menu),
            "control_center" => Some(&self.control_center),
            "screenshot" => Some(&self.screenshot),
            "battery_low" => Some(&self.battery_low),
            "monitor" => Some(&self.monitor),
            "session_start" => Some(&self.session_start),
            _ => None,
        }
    }
    pub fn set_file(&mut self, event: &str, v: &str) {
        match event {
            "notification" => self.notification = v.to_string(),
            "notification_critical" => self.notification_critical = v.to_string(),
            "lock" => self.lock = v.to_string(),
            "unlock" => self.unlock = v.to_string(),
            "wrong_password" => self.wrong_password = v.to_string(),
            "launcher" => self.launcher = v.to_string(),
            "power_menu" => self.power_menu = v.to_string(),
            "control_center" => self.control_center = v.to_string(),
            "screenshot" => self.screenshot = v.to_string(),
            "battery_low" => self.battery_low = v.to_string(),
            "monitor" => self.monitor = v.to_string(),
            "session_start" => self.session_start = v.to_string(),
            _ => {}
        }
    }
}

/// `nori fetch` (e o logo do fastfetch): qual logo gira.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(default)]
pub struct Fetch {
    /// nori (padrão, a iguana) | arch | linux | arquivo (usa `logo_file`) | ou direto o caminho de uma imagem
    pub logo: String,
    /// imagem do seu logo (PNG com fundo transparente, ou fundo liso): vale com `logo = "arquivo"`
    pub logo_file: String,
    /// auto (= ascii para a Nori e imagens suas; Arch e pinguim em letras 3D) | ascii | cores | letras
    pub style: String,
}
impl Default for Fetch {
    fn default() -> Self {
        Self { logo: "nori".into(), logo_file: String::new(), style: "auto".into() }
    }
}

/// Teclado: o bspwmrc só aplica o layout quando `manage` está ligado (desligue se você já configura o teclado por outro meio).
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(default)]
pub struct Keyboard {
    pub manage: bool,
    /// layout do setxkbmap (br, us, pt, de…)
    pub layout: String,
    /// modelo (abnt2, pc105…); vazio = o padrão do sistema
    pub model: String,
    pub variant: String,
}
impl Default for Keyboard {
    fn default() -> Self {
        Self { manage: true, layout: "br".into(), model: "abnt2".into(), variant: String::new() }
    }
}

/// Menu de energia (ver powerpanel.rs)
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(default)]
pub struct PowerMenu {
    /// encerrar, reiniciar, desligar e hibernar pedem um segundo toque para confirmar
    pub confirm: bool,
    /// bloqueia a tela antes de suspender/hibernar (ela já aparece travada ao acordar)
    pub lock_before_suspend: bool,
}
impl Default for PowerMenu {
    fn default() -> Self {
        Self { confirm: true, lock_before_suspend: true }
    }
}

/// Visão geral dos workspaces (ver overview.rs)
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(default)]
pub struct Overview {
    /// colunas da grade de workspaces
    pub columns: u32,
    /// guarda a miniatura das janelas ao sair de um workspace (para a visão geral e o Alt+Tab mostrarem as dos workspaces escondidos)
    pub thumbnails: bool,
}
impl Default for Overview {
    fn default() -> Self {
        Self { columns: 5, thumbnails: true }
    }
}

/// Tamanho do painel de mídia / equalizador (ver mediapanel.rs)
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(default)]
pub struct MediaPanel {
    pub width: u32,
    pub height: u32,
}
impl Default for MediaPanel {
    fn default() -> Self {
        Self { width: 540, height: 612 }
    }
}

/// Cartões da central de controle, na ordem padrão.
pub const CENTRAL_CARDS: [&str; 6] = ["wifi", "bluetooth", "dnd", "caffeine", "night", "power"];

/// Central de controle (Super+C): ordem e visibilidade dos cartões e modo compacto. Não confundir com `sounds.control_center` (o som de abrir).
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(default)]
pub struct Central {
    /// ids dos cartões, separados por vírgula, na ordem em que aparecem; o que não estiver na lista fica escondido
    pub cards: String,
    /// linhas mais baixas (cabe mais em telas pequenas)
    pub compact: bool,
}
impl Default for Central {
    fn default() -> Self {
        Self { cards: CENTRAL_CARDS.join(","), compact: false }
    }
}
impl Central {
    /// Os cartões válidos, sem repetição, na ordem escolhida (id desconhecido é ignorado; lista vazia vira a padrão).
    pub fn order(&self) -> Vec<String> {
        let mut out: Vec<String> = vec![];
        for id in self.cards.split(',').map(|s| s.trim().to_lowercase()) {
            if CENTRAL_CARDS.contains(&id.as_str()) && !out.contains(&id) {
                out.push(id);
            }
        }
        if out.is_empty() && !self.cards.trim().is_empty() {
            return CENTRAL_CARDS.iter().map(|s| s.to_string()).collect();
        }
        out
    }
}

/// Tema por horário (ver schedule.rs)
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(default)]
pub struct Schedule {
    pub enabled: bool,
    /// início do dia e da noite, "HH:MM"
    pub day_start: String,
    pub night_start: String,
    /// wallpaper (arquivo ou pasta, sorteia) de cada período; vazio = não troca
    pub day_wallpaper: String,
    pub night_wallpaper: String,
    /// a luz noturna acompanha o mesmo relógio (acende ao anoitecer, apaga ao amanhecer)
    pub night_light: bool,
}
impl Default for Schedule {
    fn default() -> Self {
        Self { enabled: false, day_start: "07:00".into(), night_start: "19:00".into(), day_wallpaper: String::new(), night_wallpaper: String::new(), night_light: true }
    }
}

/// Perfis de desempenho (ver perf.rs)
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(default)]
pub struct Perf {
    /// auto | estiloso | rapido | bateria | apresentacao
    pub mode: String,
    /// perfil usado no "auto" quando está na bateria
    pub on_battery: String,
    /// taxa de atualização do painel no perfil bateria (0 = não mexe)
    pub battery_hz: u32,
    /// o perfil bateria também troca o perfil de energia do sistema para economia
    pub power_profile: bool,
}
impl Default for Perf {
    fn default() -> Self {
        Self { mode: "auto".into(), on_battery: "bateria".into(), battery_hz: 48, power_profile: true }
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(default)]
pub struct Theme {
    pub matugen: bool,
    pub mode: String,
    pub scheme: String,
    pub prefer: String,
    pub static_theme: String,
    pub wallpaper_dir: String,
    /// "last" reaplica o último; "random" sorteia um a cada login
    pub wallpaper_mode: String,
    pub slideshow: bool,
    pub slideshow_min: u32,
    /// dissolve o wallpaper antigo no novo (e as cores junto) em vez de trocar de uma vez
    pub wallpaper_fade: bool,
    pub wallpaper_fade_ms: u32,
}
impl Default for Theme {
    fn default() -> Self {
        Self {
            matugen: true,
            mode: "dark".into(),
            scheme: "scheme-tonal-spot".into(),
            prefer: "saturation".into(),
            static_theme: "catppuccin-mocha".into(),
            wallpaper_dir: "~/Pictures/Wallpapers".into(),
            wallpaper_mode: "last".into(),
            slideshow: false,
            slideshow_min: 30,
            wallpaper_fade: true,
            wallpaper_fade_ms: 1100,
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(default)]
pub struct Fonts {
    pub ui: String,
    pub ui_size: u32,
    pub mono: String,
    pub mono_size: u32,
    /// ligaduras de código (=> != -> ===) no terminal e no VS Code
    pub ligatures: bool,
}
impl Default for Fonts {
    fn default() -> Self {
        Self {
            ui: "Iosevka Nerd Font".into(),
            ui_size: 13,
            mono: "Iosevka Nerd Font".into(),
            mono_size: 13,
            ligatures: true,
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(default)]
pub struct Terminal {
    pub command: String,
    pub opacity: u32,
    pub blur: bool,
    pub padding: u32,
}
impl Default for Terminal {
    fn default() -> Self {
        Self { command: "ghostty".into(), opacity: 85, blur: true, padding: 12 }
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(default)]
pub struct Apps {
    pub file_manager: String,
    pub browser: String,
}
impl Default for Apps {
    fn default() -> Self {
        Self { file_manager: "nemo".into(), browser: "brave".into() }
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(default)]
pub struct Weather {
    /// Desligado por padrão: ligar faz requisições de rede (open-meteo).
    pub enabled: bool,
    pub unit: String,
    /// "auto" (geolocalização por IP) ou o nome de uma cidade.
    pub location: String,
    pub interval_min: u32,
}
impl Default for Weather {
    fn default() -> Self {
        Self { enabled: false, unit: "metric".into(), location: "auto".into(), interval_min: 15 }
    }
}

/// Movimento: animações de janelas (picom). O interruptor geral é `appearance.animations`.
/// Os parâmetros são concretos; `preset` só guarda o preset usado como base.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(default)]
pub struct Motion {
    pub preset: String,
    /// multiplicador global de velocidade em % (200 = duas vezes mais rápido)
    pub speed: u32,
    /// ease-out | ease | ease-in-out | snappy | overshoot | bounce | linear | custom
    pub curve: String,
    /// "x1,y1,x2,y2" (usado quando curve = custom)
    pub bezier: String,
    /// distância dos estilos slide-* (px)
    pub slide_px: u32,
    pub open: bool,
    /// zoom | fade | slide-up | slide-down | slide-left | slide-right
    pub open_style: String,
    pub open_ms: u32,
    /// tamanho inicial no zoom (%)
    pub open_scale: u32,
    pub close: bool,
    pub close_style: String,
    pub close_ms: u32,
    pub close_scale: u32,
    /// janelas deslizam/redimensionam suavemente quando o layout muda
    pub geometry: bool,
    pub geometry_ms: u32,
    /// animação própria ao entrar em tela cheia (Super+F): a janela cresce do tamanho antigo até a tela toda
    pub fullscreen: bool,
    pub fullscreen_ms: u32,
    /// curva da tela cheia (padrão: a `overshot` do Hyprland) · "follow" = a curva global · "custom" usa `fullscreen_bezier`
    pub fullscreen_curve: String,
    pub fullscreen_bezier: String,
    /// fade junto com o crescimento (o Hyprland não faz; desligado por padrão)
    pub fullscreen_fade: bool,
    pub fullscreen_fade_from: u32,
    /// transição de opacidade ao ganhar/perder foco
    pub focus: bool,
    pub focus_ms: u32,
    /// deslize ao trocar de workspace
    pub workspace: bool,
    pub workspace_ms: u32,
    /// slide | slidefade | slidevert | fade (como o estilo de `workspaces` no Hyprland)
    pub workspace_style: String,
    /// "follow" = a curva global (sem overshoot); ou o nome de uma curva só para o deslize
    pub workspace_curve: String,
    /// intervalo mínimo entre dois deslizes em ms (0 = automático: duração + 60 ms)
    pub workspace_gap_ms: u32,
    /// pausa entre marcar as janelas e trocar de workspace, para o picom reavaliar as regras
    pub workspace_settle_ms: u32,
    /// launcher, menus, diálogos e notificações
    pub popups: bool,
    pub popup_style: String,
    pub popup_ms: u32,
    pub popup_scale: u32,
    /// menus de contexto se desenrolam (como uma cortina) a partir do ponto do clique
    pub menu_roll: bool,
    pub menu_roll_ms: u32,
    /// a tela de bloqueio desce do alto e sobe ao desbloquear
    pub lock: bool,
    pub lock_ms: u32,
    /// Animação por MOLA do picom-ftlabs/compfy (o picom v13 usa curvas de Bézier e ignora estes quatro)
    pub spring_stiffness: u32,
    /// massa da janela em centésimos (50 = 0.5): mais pesada = mais lenta
    pub spring_mass: u32,
    pub spring_damping: u32,
    /// corta a animação ao chegar no tamanho final (desliga o balanço/overshoot)
    pub spring_clamp: bool,
}

pub const MOTION_PRESETS: &[&str] = &["nenhuma", "sutil", "suave", "fluida", "elastica", "rapida", "hyprland"];

impl Motion {
    /// Parâmetros de um preset. Desconhecido = "suave".
    pub fn from_preset(name: &str) -> Self {
        let base = Self {
            preset: name.to_string(),
            speed: 100,
            curve: "ease-out".into(),
            bezier: "0.16,1,0.3,1".into(),
            slide_px: 48,
            open: true,
            open_style: "zoom".into(),
            open_ms: 220,
            open_scale: 90,
            close: true,
            close_style: "zoom".into(),
            close_ms: 160,
            close_scale: 92,
            geometry: true,
            geometry_ms: 280,
            fullscreen: true,
            fullscreen_ms: 800,
            fullscreen_curve: "hypr-overshot".into(),
            fullscreen_bezier: "0.13,0.99,0.29,1.05".into(),
            fullscreen_fade: false,
            fullscreen_fade_from: 85,
            focus: true,
            focus_ms: 180,
            workspace: true,
            workspace_ms: 300,
            workspace_style: "slide".into(),
            workspace_curve: "follow".into(),
            workspace_gap_ms: 0,
            workspace_settle_ms: 60,
            popups: true,
            popup_style: "zoom".into(),
            popup_ms: 180,
            popup_scale: 92,
            // experimental: ver motion::menu_roll_rule
            menu_roll: false,
            menu_roll_ms: 140,
            lock: true,
            lock_ms: 200,
            spring_stiffness: 140,
            spring_mass: 50,
            spring_damping: 14,
            spring_clamp: true,
        };
        match name {
            "nenhuma" => Self { open: false, close: false, geometry: false, focus: false, workspace: false, popups: false, menu_roll: false, lock: false, ..base },
            // Os parâmetros do repositório picom-conf (james): "pop" com overshoot 1.5 a partir de 80 %, fechar crescendo
            // até 140 % enquanto some, mover/redimensionar sem overshoot, deslize de workspace com a curva do iOS
            // (0.32, 0.72, 0, 1), popups subindo em 100 ms e menus de contexto que se desenrolam.
            // Na mola (picom-ftlabs): os valores do compfy.conf do aesthetic-rain (stiffness 120, mass 0.5, dampening 12, sem clamping)
            "fluida" => Self {
                spring_stiffness: 120,
                spring_damping: 12,
                spring_clamp: false,
                curve: "pop".into(),
                slide_px: 40,
                open_ms: 200,
                open_scale: 80,
                close_ms: 200,
                close_scale: 140,
                geometry_ms: 200,
                focus_ms: 180,
                workspace_ms: 220,
                workspace_curve: "ios".into(),
                popup_style: "slide-up".into(),
                popup_ms: 100,
                ..base
            },
            "sutil" => Self { spring_stiffness: 180, spring_damping: 18, open_style: "fade".into(), open_ms: 160, close_style: "fade".into(), close_ms: 120, geometry_ms: 200, focus_ms: 150, workspace: false, popup_style: "fade".into(), popup_ms: 140, ..base },
            "elastica" => Self { spring_stiffness: 100, spring_damping: 8, spring_clamp: false, curve: "overshoot".into(), open_ms: 340, open_scale: 70, close_ms: 220, close_scale: 85, geometry_ms: 420, focus_ms: 220, workspace_ms: 420, popup_ms: 300, popup_scale: 75, ..base },
            "rapida" => Self { spring_stiffness: 260, spring_mass: 40, spring_damping: 20, curve: "snappy".into(), open_ms: 120, open_scale: 94, close_ms: 90, close_scale: 94, geometry_ms: 150, focus_ms: 100, workspace_ms: 180, popup_ms: 100, popup_scale: 95, ..base },
            // Hyprland: bezier 0.05,0.9,0.1,1.05 · windows popin 80% · workspaces slide
            "hyprland" => Self {
                spring_stiffness: 120,
                spring_damping: 12,
                spring_clamp: false,
                curve: "hypr".into(),
                open_style: "zoom".into(),
                open_ms: 420,
                open_scale: 80,
                close_style: "zoom".into(),
                close_ms: 260,
                close_scale: 85,
                geometry_ms: 380,
                focus_ms: 260,
                workspace_ms: 460,
                workspace_style: "slide".into(),
                popup_style: "zoom".into(),
                popup_ms: 260,
                popup_scale: 88,
                ..base
            },
            _ => base,
        }
    }

    /// Os parâmetros ainda são exatamente os do preset indicado?
    pub fn matches_preset(&self) -> bool {
        let p = Self::from_preset(&self.preset);
        *self == p
    }
}

impl Default for Motion {
    fn default() -> Self {
        Self::from_preset("suave")
    }
}

/// Modo noturno (filtro de luz azul) — usa o redshift como motor.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(default)]
pub struct Night {
    pub enabled: bool,
    /// início da noite, "HH:MM"
    pub start: String,
    /// fim da noite, "HH:MM"
    pub end: String,
    /// temperatura de cor à noite (K): menor = mais quente/alaranjado
    pub temperature: u32,
    pub day_temperature: u32,
    /// brilho à noite, em %
    pub brightness: u32,
    /// duração da transição (minutos)
    pub transition_min: u32,
}
impl Default for Night {
    fn default() -> Self {
        Self { enabled: false, start: "20:00".into(), end: "06:30".into(), temperature: 3500, day_temperature: 6500, brightness: 90, transition_min: 30 }
    }
}

/// Tema nas ferramentas de programação e no sistema (derivado da mesma paleta).
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(default)]
pub struct AppsTheme {
    /// gera ~/.config/nvim/colors/serp.lua (com hot-reload); ativar: `colorscheme serp`
    pub nvim: bool,
    /// gera a extensão "Serp" do VS Code/Code-OSS
    pub vscode: bool,
    /// também escolhe "Serp" como tema do VS Code (edita settings.json, com backup)
    pub vscode_activate: bool,
    /// aplica a fonte de código e as ligaduras no VS Code (edita settings.json, com backup)
    pub vscode_fonts: bool,
    /// esquema de cores do qt5ct/qt6ct (edita o .conf deles, com backup)
    pub qt: bool,
    /// sincroniza claro/escuro do GTK/libadwaita e navegadores (gsettings)
    pub gtk_sync: bool,
}
impl Default for AppsTheme {
    fn default() -> Self {
        Self { nvim: true, vscode: true, vscode_activate: false, vscode_fonts: false, qt: true, gtk_sync: true }
    }
}

/// Ferramentas para programadores (git, containers, portas, VPN/proxy, discos, recursos).
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(default)]
pub struct Dev {
    /// segundos entre as consultas da barra
    pub interval: u32,
    /// auto | docker | podman
    pub engine: String,
    pub proxy_host: String,
    pub proxy_port: u32,
    pub icon_git: String,
    pub icon_containers: String,
    pub icon_ports: String,
    pub icon_vpn: String,
    pub icon_disks: String,
    pub icon_resources: String,
}
impl Default for Dev {
    fn default() -> Self {
        Self {
            interval: 5,
            engine: "auto".into(),
            proxy_host: "127.0.0.1".into(),
            proxy_port: 8080,
            icon_git: "\u{f02a2}".into(),
            icon_containers: "\u{f0868}".into(),
            icon_ports: "\u{f08f3}".into(),
            icon_vpn: "\u{f0582}".into(),
            icon_disks: "\u{f02ca}".into(),
            icon_resources: "\u{f04c5}".into(),
        }
    }
}

/// Capturas de tela (Super+Shift+S).
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(default)]
pub struct Screenshot {
    pub dir: String,
    /// salva o arquivo PNG
    pub save: bool,
    /// copia a imagem para a área de transferência
    pub copy: bool,
    pub notify: bool,
    /// congela a tela no instante do atalho antes de você selecionar a área
    pub freeze: bool,
    pub cursor: bool,
    /// espera N segundos antes de capturar (útil para menus)
    pub delay: u32,
    /// captura assim que soltar o mouse, sem clicar em "Capturar"
    pub on_release: bool,
    /// reabre o overlay com a última seleção
    pub remember: bool,
    pub video_dir: String,
    pub video_fps: u32,
    pub video_desktop_audio: bool,
    pub video_mic: bool,
}
impl Default for Screenshot {
    fn default() -> Self {
        Self {
            dir: "~/Pictures/Screenshots".into(), save: true, copy: true, notify: true, freeze: true, cursor: false, delay: 0,
            on_release: false, remember: false, video_dir: "~/Videos".into(), video_fps: 60, video_desktop_audio: true, video_mic: false,
        }
    }
}

/// Tela de bloqueio temática (i3lock-color).
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(default)]
pub struct Lock {
    /// wallpaper (desfocado) ou color (cor sólida do tema)
    pub source: String,
    /// intensidade do desfoque (0 = nítido)
    pub blur: u32,
    /// escurecimento do fundo em %
    pub dim: u32,
    pub clock: bool,
    pub date: bool,
    /// anel de digitação (mostra tecla a tecla e erro)
    pub ring: bool,
    pub ring_radius: u32,
    pub time_size: u32,
    /// "serp" = tela própria (relógio grande, iguana Nori, campo de senha) · "i3lock" = i3lock-color com anel
    pub engine: String,
    /// mascote (iguana albina) que passeia pela tela de bloqueio e espia o campo de senha (só no engine serp)
    pub mascot: bool,
    /// tamanho em % (125 = o do desenho original)
    pub mascot_scale: u32,
    /// albina = a paleta pastel original · tema = as cores do matugen
    pub mascot_colors: String,
    /// apaga o monitor após N s sem tocar em nada (0 = nunca)
    pub screen_off: u32,
    /// fade ao aparecer e ao desbloquear
    pub fade: bool,
    pub fade_ms: u32,
    /// a iguana dorme quando você fica parado e fica brava na senha errada
    pub moods: bool,
    pub sleep_after: u32,
    /// chip com a mídia tocando e chip com o número de notificações que chegaram (nunca o conteúdo)
    pub media: bool,
    pub notif_count: bool,
}
impl Default for Lock {
    fn default() -> Self {
        Self { source: "wallpaper".into(), blur: 0, dim: 20, clock: true, date: true, ring: true, ring_radius: 110, time_size: 42, engine: "serp".into(), mascot: true, mascot_scale: 125, mascot_colors: "albina".into(), screen_off: 60, fade: false, fade_ms: 900, moods: true, sleep_after: 25, media: false, notif_count: true }
    }
}

/// Aviso de bateria baixa.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(default)]
pub struct Battery {
    pub warn: bool,
    pub low: u32,
    pub very_low: u32,
    pub critical: u32,
}
impl Default for Battery {
    fn default() -> Self {
        Self { warn: true, low: 20, very_low: 10, critical: 5 }
    }
}

/// Histórico do clipboard (Super+V).
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(default)]
pub struct Clipboard {
    pub enabled: bool,
    pub retention_days: u32,
    pub max_entries: u32,
    pub max_item_kb: u32,
    pub images: bool,
    /// cola automaticamente (Ctrl+V) depois de escolher um item
    pub auto_paste: bool,
    /// também guarda a seleção primária (texto selecionado com o mouse)
    pub primary: bool,
}
impl Default for Clipboard {
    fn default() -> Self {
        Self { enabled: true, retention_days: 3, max_entries: 300, max_item_kb: 256, images: true, auto_paste: false, primary: false }
    }
}

/// Política geral de monitores.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(default)]
pub struct Display {
    /// o que fazer quando um monitor/projetor novo é conectado: extend | mirror | nothing
    pub on_connect: String,
    /// vigia a conexão/desconexão de monitores
    pub hotplug: bool,
    /// primary = os 10 workspaces no principal; split = divide entre os monitores
    pub workspaces: String,
    /// em qual monitor abrem os painéis (central): primary | pointer (onde está o mouse) | focused (da janela em foco)
    pub panel_monitor: String,
}
impl Default for Display {
    fn default() -> Self {
        Self { on_connect: "extend".into(), hotplug: true, workspaces: "primary".into(), panel_monitor: "primary".into() }
    }
}

/// Configuração de um monitor/projetor (por nome da saída do xrandr).
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(default)]
pub struct MonitorCfg {
    pub name: String,
    pub enabled: bool,
    pub primary: bool,
    /// "auto" (modo nativo) ou "1920x1080"
    pub mode: String,
    /// 0 = automática
    pub rate: f32,
    /// zoom da interface em % (100 = normal; 150 = tudo 1,5× maior). Usa xrandr --scale (render escalado)
    pub scale: u32,
    /// normal | left | right | inverted
    pub rotate: String,
    /// "auto" | "right-of:NOME" | "left-of:NOME" | "above:NOME" | "below:NOME" | "same-as:NOME" (espelha) | "abs:X,Y"
    pub position: String,
}
impl Default for MonitorCfg {
    fn default() -> Self {
        Self { name: String::new(), enabled: true, primary: false, mode: "auto".into(), rate: 0.0, scale: 100, rotate: "normal".into(), position: "auto".into() }
    }
}

/// Widgets fixos na área de trabalho, ATRÁS das janelas (visíveis através de janelas translúcidas).
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(default)]
pub struct Canvas {
    pub enabled: bool,
    /// "primary" ou índice do monitor
    pub monitor: String,
    /// top-left | top-right | bottom-left | bottom-right | center
    pub position: String,
    pub margin_x: u32,
    pub margin_y: u32,
    /// percentual (60-200)
    pub scale: u32,
    pub opacity: u32,
    /// "rings" ou "bars"
    pub style: String,
    /// desliga o blur do picom nas janelas para o canvas aparecer nítido através delas
    pub see_through: bool,
    pub clock: bool,
    pub cpu: bool,
    pub ram: bool,
    pub disk: bool,
    pub temp: bool,
    pub weather: bool,
    pub media: bool,
}
impl Default for Canvas {
    fn default() -> Self {
        Self { enabled: false, monitor: "primary".into(), position: "top-right".into(), margin_x: 32, margin_y: 32, scale: 100, opacity: 100, style: "rings".into(), see_through: true, clock: true, cpu: true, ram: true, disk: true, temp: false, weather: true, media: false }
    }
}

/// Ícones da barra. Campo vazio = usa o do pacote.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(default)]
pub struct Icons {
    pub pack: String,
    /// ícones que mudam com o estado (sinal do wifi, volume, bateria, bluetooth conectado); só no pacote material
    pub levels: bool,
    pub power: String,
    pub settings: String,
    pub prev: String,
    pub play: String,
    pub pause: String,
    pub next: String,
    pub wifi: String,
    pub wifi_off: String,
    pub bluetooth: String,
    pub bluetooth_off: String,
    pub volume: String,
    pub volume_muted: String,
    pub battery: String,
    pub battery_charging: String,
}
impl Default for Icons {
    fn default() -> Self {
        Self {
            pack: "material".into(),
            levels: true,
            power: String::new(),
            settings: String::new(),
            prev: String::new(),
            play: String::new(),
            pause: String::new(),
            next: String::new(),
            wifi: String::new(),
            wifi_off: String::new(),
            bluetooth: String::new(),
            bluetooth_off: String::new(),
            volume: String::new(),
            volume_muted: String::new(),
            battery: String::new(),
            battery_charging: String::new(),
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(default)]
pub struct Notifications {
    /// "auto" = lado oposto ao da barra
    pub position: String,
    pub timeout: u32,
    pub width: u32,
    pub icon_size: u32,
    pub max_visible: u32,
    pub progress_bar: bool,
    /// o que o botão direito faz numa notificação: close_current | close_all | context | do_action
    pub right_click: String,
    /// quanto da cor do tema (container do matugen) tinge o fundo, em %
    pub tint: u32,
    /// opacidade do fundo (o picom desfoca por trás), em %
    pub opacity: u32,
    /// linha pequena com o nome do app acima do título
    pub show_app: bool,
    /// avatar da Nori com humor: dorme nas de baixa urgência e fica brava nas críticas
    pub mascot: bool,
    pub frame: u32,
    /// distância até a borda da tela
    pub offset_x: u32,
    pub offset_y: u32,
    /// estilo pronto (troca os campos visuais de uma vez; a posição não muda)
    pub preset: String,
}

pub const NOTIF_PRESETS: &[&str] = &["nori", "minimalista", "compacta", "vidro", "destaque"];

impl Notifications {
    pub fn with_preset(&self, name: &str) -> Notifications {
        let mut n = self.clone();
        // (largura, ícone, tinta, opacidade, borda, nome do app, mascote, duração)
        let (w, ic, tint, op, frame, app, mascot, to) = match name {
            "minimalista" => (300, 32, 0, 100, 0, false, false, 5),
            "compacta" => (280, 28, 8, 96, 1, false, true, 4),
            "vidro" => (340, 48, 22, 70, 1, true, true, 6),
            "destaque" => (400, 64, 30, 96, 3, true, true, 8),
            _ => (340, 48, 16, 94, 2, true, true, 6),
        };
        (n.width, n.icon_size, n.tint, n.opacity, n.frame, n.show_app, n.mascot, n.timeout) = (w, ic, tint, op, frame, app, mascot, to);
        n.preset = name.into();
        n
    }

    pub fn matches_preset(&self) -> bool {
        *self == self.with_preset(&self.preset)
    }
}
impl Default for Notifications {
    fn default() -> Self {
        Self { position: "auto".into(), timeout: 6, width: 340, icon_size: 48, max_visible: 5, progress_bar: true, right_click: "close_current".into(), tint: 16, opacity: 94, show_app: true, mascot: true, frame: 2, offset_x: 16, offset_y: 16, preset: "nori".into() }
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(default)]
pub struct AutoEntry {
    pub cmd: String,
    pub enabled: bool,
}
impl Default for AutoEntry {
    fn default() -> Self {
        Self { cmd: String::new(), enabled: true }
    }
}

/// Regra por aplicativo (classe WM_CLASS): opacidade, estado e workspace de destino.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(default)]
pub struct Rule {
    pub class: String,
    pub opacity: u32,
    /// tiled | floating | fullscreen
    pub state: String,
    /// "" ou 1-10
    pub desktop: String,
}
impl Default for Rule {
    fn default() -> Self {
        Self { class: String::new(), opacity: 100, state: "tiled".into(), desktop: String::new() }
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Default)]
#[serde(default)]
pub struct Settings {
    pub appearance: Appearance,
    pub bar: Bar,
    pub launcher: Launcher,
    pub theme: Theme,
    pub fonts: Fonts,
    pub terminal: Terminal,
    pub apps: Apps,
    pub weather: Weather,
    pub icons: Icons,
    pub canvas: Canvas,
    pub motion: Motion,
    pub night: Night,
    pub clipboard: Clipboard,
    pub screenshot: Screenshot,
    pub lock: Lock,
    pub battery: Battery,
    pub perf: Perf,
    pub schedule: Schedule,
    pub media: MediaPanel,
    pub central: Central,
    pub overview: Overview,
    pub power: PowerMenu,
    pub tmux: Tmux,
    pub keyboard: Keyboard,
    pub fetch: Fetch,
    pub sounds: Sounds,
    pub dev: Dev,
    pub apps_theme: AppsTheme,
    pub display: Display,
    pub monitors: Vec<MonitorCfg>,
    pub notifications: Notifications,
    pub autostart: Vec<AutoEntry>,
    pub rules: Vec<Rule>,
    /// Só os atalhos que o usuário alterou: id -> combinação no formato do sxhkd.
    pub keybinds: BTreeMap<String, String>,
    /// Só existe dentro de perfis completos: wallpaper a restaurar ao carregar o perfil.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub wallpaper: String,
}

impl Settings {
    /// Aplica um preset de movimento: troca todos os parâmetros e liga/desliga o interruptor geral.
    pub fn apply_motion_preset(&mut self, name: &str) {
        let name = if MOTION_PRESETS.contains(&name) { name } else { "suave" };
        self.motion = Motion::from_preset(name);
        self.appearance.animations = name != "nenhuma";
    }

    pub fn load() -> Result<Self> {
        let f = paths::settings_file();
        if !f.exists() {
            return Ok(Self::default());
        }
        let txt = std::fs::read_to_string(&f).with_context(|| format!("lendo {}", f.display()))?;
        toml::from_str(&txt).with_context(|| format!("parse de {}", f.display()))
    }

    /// O texto exato do settings.toml que `save` gravaria (a pasta do wallpaper pendente nunca vai para o arquivo).
    pub fn to_toml_text(&self) -> Result<String> {
        let mut clean = self.clone();
        clean.wallpaper.clear();
        Ok(toml::to_string_pretty(&clean)?)
    }

    pub fn save(&self) -> Result<()> {
        let f = paths::settings_file();
        let mut clean = self.clone();
        clean.wallpaper.clear();
        let txt = toml::to_string_pretty(&clean)?;
        crate::backup::snapshot_before(&txt)?;
        // gravação atômica: arquivo temporário na MESMA pasta e troca por rename (um corte no meio nunca deixa o settings.toml pela metade)
        let tmp = f.with_extension(format!("toml.tmp-{}", std::process::id()));
        std::fs::write(&tmp, txt).with_context(|| format!("gravando {}", tmp.display()))?;
        std::fs::rename(&tmp, &f).map_err(|e| {
            let _ = std::fs::remove_file(&tmp);
            anyhow::anyhow!("trocando {}: {e}", f.display())
        })
    }

    /// Confere os valores contra o esquema (faixas dos números, listas de escolhas, horários, curvas). Um erro por campo.
    /// Os mesmos limites do configurador e do `serp set`: a importação e o carregamento usam esta função.
    pub fn validate(&self) -> Vec<String> {
        let mut errs = vec![];
        {
            let mut seen: Vec<String> = vec![];
            for id in self.central.cards.split(',').map(|s| s.trim().to_lowercase()).filter(|s| !s.is_empty()) {
                if !CENTRAL_CARDS.contains(&id.as_str()) {
                    errs.push(format!("central.cards: cartão desconhecido «{id}» (use: {})", CENTRAL_CARDS.join(", ")));
                } else if seen.contains(&id) {
                    errs.push(format!("central.cards: «{id}» aparece mais de uma vez"));
                } else {
                    seen.push(id);
                }
            }
        }
        for (id, v) in &self.keybinds {
            match crate::keybinds::BINDS.iter().find(|b| b.id == id.as_str()) {
                None => errs.push(format!("keybinds.{id}: atalho desconhecido")),
                Some(b) => {
                    if let Err(e) = crate::keybinds::validate_combo(v) {
                        errs.push(format!("keybinds.{id}: {e}"));
                    } else if crate::keybinds::is_pattern(b) != v.contains('{') {
                        errs.push(format!("keybinds.{id}: «{}» usa um padrão {{a,b}} e a combinação nova {}", b.desc, if v.contains('{') { "tem chaves" } else { "não tem as chaves do padrão" }));
                    }
                }
            }
        }
        for sec in crate::schema::SECTIONS {
            for f in sec.fields {
                let Some(v) = self.get(f.path) else { continue };
                use crate::schema::Kind;
                match f.kind {
                    Kind::Bool if v != "true" && v != "false" => errs.push(format!("{}: esperado true/false, veio '{v}'", f.path)),
                    Kind::Int { min, max, .. } => match v.parse::<u32>() {
                        Ok(n) if n >= min && n <= max => {}
                        _ => errs.push(format!("{}: {v} fora da faixa {min}–{max}", f.path)),
                    },
                    Kind::Choice(list) if !list.contains(&v.as_str()) => errs.push(format!("{}: '{v}' inválido (use: {})", f.path, list.join(", "))),
                    Kind::Time if !(v.len() == 5 && v.as_bytes()[2] == b':' && v[..2].parse::<u32>().is_ok_and(|h| h < 24) && v[3..].parse::<u32>().is_ok_and(|m| m < 60)) => errs.push(format!("{}: horário '{v}' inválido (HH:MM)", f.path)),
                    Kind::Bezier if crate::motion::parse_bezier(&v).is_none() => errs.push(format!("{}: curva '{v}' inválida (x1,y1,x2,y2)", f.path)),
                    _ => {}
                }
            }
        }
        errs
    }

    pub(crate) fn to_value(&self) -> Value {
        serde_json::to_value(self).expect("settings serializáveis")
    }

    /// Lê um valor por caminho ("bar.opacity").
    pub fn get(&self, path: &str) -> Option<String> {
        let root = self.to_value();
        let mut v = &root;
        for part in path.split('.') {
            v = v.get(part)?;
        }
        Some(match v {
            Value::String(s) => s.clone(),
            other => other.to_string(),
        })
    }

    /// Define um valor por caminho, mantendo o tipo do campo existente.
    pub fn set(&mut self, path: &str, val: &str) -> Result<()> {
        let mut root = self.to_value();
        let parts: Vec<&str> = path.split('.').collect();
        let (last, parents) = parts.split_last().context("caminho vazio")?;
        let mut cur = &mut root;
        for p in parents {
            cur = cur.get_mut(*p).with_context(|| format!("seção desconhecida: {p}"))?;
        }
        let obj = cur.as_object_mut().context("caminho não aponta para uma seção")?;
        let is_keybind = parents.first() == Some(&"keybinds");
        if is_keybind {
            if !crate::keybinds::BINDS.iter().any(|b| b.id == *last) {
                bail!("atalho desconhecido: {last} (veja `serp keys list`)");
            }
            crate::keybinds::validate_combo(val).map_err(|e| anyhow::anyhow!("atalho «{last}» inválido: {e}"))?;
        }
        let new = match obj.get(*last) {
            Some(Value::Bool(_)) => Value::Bool(val.parse().with_context(|| format!("'{val}' não é true/false"))?),
            Some(Value::Number(n)) if n.is_f64() => serde_json::json!(val.parse::<f64>()?),
            Some(Value::Number(_)) => serde_json::json!(val.parse::<u64>().with_context(|| format!("'{val}' não é um inteiro"))?),
            Some(Value::String(_)) => Value::String(val.to_string()),
            None if is_keybind => Value::String(val.to_string()),
            None => bail!("campo desconhecido: {path}"),
            Some(_) => bail!("campo não editável: {path}"),
        };
        obj.insert((*last).to_string(), new);
        *self = serde_json::from_value(root).context("valor inválido")?;
        if path == "bar.preset" {
            let name = if BAR_PRESETS.contains(&self.bar.preset.as_str()) { self.bar.preset.clone() } else { "ilhas".into() };
            self.bar = self.bar.with_preset(&name);
        }
        if path == "notifications.preset" {
            let name = if NOTIF_PRESETS.contains(&self.notifications.preset.as_str()) { self.notifications.preset.clone() } else { "nori".into() };
            self.notifications = self.notifications.with_preset(&name);
        }
        if path == "launcher.preset" {
            let name = if LAUNCHER_PRESETS.contains(&self.launcher.preset.as_str()) { self.launcher.preset.clone() } else { "nori".into() };
            self.launcher = self.launcher.with_preset(&name);
        }
        if path == "motion.preset" {
            let name = self.motion.preset.clone();
            self.apply_motion_preset(&name);
        }
        Ok(())
    }
}

#[cfg(test)]
mod launcher_preset_tests {
    use super::*;

    #[test]
    fn presets_trocam_o_visual_e_preservam_o_resto() {
        let mut base = Launcher::default();
        base.placeholder = "meu texto".into();
        base.web_engine = "google".into();
        for p in LAUNCHER_PRESETS {
            let l = base.with_preset(p);
            assert_eq!(l.placeholder, "meu texto");
            assert_eq!(l.web_engine, "google");
            assert!(l.matches_preset(), "{p}");
            assert_eq!(l.preset, *p);
        }
        assert_eq!(base.with_preset("minimalista").layout, "lista");
        assert!(!base.with_preset("minimalista").mode_bar);
        assert_eq!(base.with_preset("grade").layout, "grade");
        let mut x = base.with_preset("compacto");
        x.width = 999;
        assert!(!x.matches_preset());
        assert_eq!(Launcher::default(), Launcher::default().with_preset("nori"), "o padrão É o preset nori");
    }
}

#[cfg(test)]
mod bar_notif_preset_tests {
    use super::*;

    #[test]
    fn presets_da_barra_e_das_notificacoes() {
        let b = Bar::default();
        assert_eq!(b, b.with_preset("ilhas"), "o padrão é o preset ilhas");
        let mut base = Bar::default();
        base.position = "top".into();
        base.modules.git = true;
        for p in BAR_PRESETS {
            let x = base.with_preset(p);
            assert!(x.matches_preset(), "{p}");
            assert_eq!(x.position, "top", "posição preservada");
            assert!(x.modules.git, "módulos de dev intocados");
        }
        let m = base.with_preset("minimalista");
        assert!(!m.modules.media && m.modules.clock && m.modules.workspaces && m.style == "solid");
        let n = Notifications::default();
        assert_eq!(n, n.with_preset("nori"));
        let mut nn = Notifications::default();
        nn.position = "bottom-left".into();
        for p in NOTIF_PRESETS {
            let x = nn.with_preset(p);
            assert!(x.matches_preset(), "{p}");
            assert_eq!(x.position, "bottom-left");
        }
    }
}

#[cfg(test)]
mod validate_tests {
    use super::*;

    #[test]
    fn padroes_e_exemplo_sao_validos() {
        assert_eq!(Settings::default().validate(), Vec::<String>::new());
        let ex: Settings = toml::from_str(include_str!("../../settings.example.toml")).unwrap();
        assert_eq!(ex.validate(), Vec::<String>::new());
    }

    /// O exemplo versionado é exatamente `serp defaults`: o primeiro uso (cópia do exemplo) segue os padrões do código.
    /// Para regenerar: `(head -3 settings.example.toml; serp defaults) > novo && mv novo settings.example.toml`
    #[test]
    fn exemplo_equivale_aos_padroes() {
        let ex: toml::Value = toml::from_str(include_str!("../../settings.example.toml")).unwrap();
        let def: toml::Value = toml::from_str(&toml::to_string_pretty(&Settings::default()).unwrap()).unwrap();
        assert_eq!(ex, def, "settings.example.toml divergiu dos padrões em Rust; regenere com `serp defaults`");
        let s: Settings = ex.try_into().unwrap();
        assert!(!s.lock.fade && !s.lock.media, "bloqueio novo: sem fade e sem música por padrão");
    }

    #[test]
    fn valores_fora_da_faixa_sao_apontados_por_campo() {
        let mut s = Settings::default();
        s.motion.slide_px = 1000;
        s.bar.position = "diagonal".into();
        s.night.start = "25:99".into();
        let e = s.validate().join("\n");
        assert!(e.contains("motion.slide_px") && e.contains("bar.position") && e.contains("night.start"), "{e}");
    }
}
