// SPDX-License-Identifier: MIT
// Copyright (c) 2026 Nori contributors
use crate::config::Settings;

pub struct Bind {
    pub id: &'static str,
    pub group: &'static str,
    pub desc: &'static str,
    /// Combinação padrão, sintaxe do sxhkd.
    pub key: &'static str,
    /// Comando. `{terminal}`, `{files}` e `{browser}` são substituídos pelas configurações.
    pub cmd: &'static str,
}

macro_rules! b {
    ($id:expr, $g:expr, $d:expr, $k:expr, $c:expr) => {
        Bind { id: $id, group: $g, desc: $d, key: $k, cmd: $c }
    };
}

pub const BINDS: &[Bind] = &[
    // programas
    b!("terminal", "Programas", "Terminal", "super + t", "{terminal}"),
    b!("files", "Programas", "Gerenciador de arquivos", "super + e", "{files}"),
    b!("browser", "Programas", "Navegador", "super + b", "{browser}"),
    b!("launcher", "Programas", "Launcher", "alt + space", "~/.config/bspwm-serp/scripts/launcher.sh"),
    b!("wallpaper", "Programas", "Escolher wallpaper", "super + w", "~/.config/bspwm-serp/bin/serp picker"),
    b!("power", "Programas", "Menu de energia", "super + shift + e", "~/.config/bspwm-serp/bin/serp power"),
    b!("perf_menu", "Sessão", "Perfil de desempenho (estiloso, rápido, bateria, apresentação)", "super + ctrl + p", "~/.config/bspwm-serp/bin/serp mode menu"),
    b!("control_center", "Programas", "Central de controle", "super + c", "~/.config/bspwm-serp/bin/serp center"),
    b!("clipboard", "Programas", "Histórico do clipboard", "super + v", "~/.config/bspwm-serp/bin/serp clip pick"),
    b!("anim_toggle", "Sessão", "Liga/desliga todas as animações", "super + ctrl + a", "~/.config/bspwm-serp/bin/serp motion toggle"),
    b!("theme_toggle", "Sessão", "Alternar tema claro/escuro (tudo)", "super + ctrl + t", "~/.config/bspwm-serp/bin/serp theme mode toggle"),
    b!("dev_resources", "Dev", "Recursos (CPU/RAM/processos)", "super + ctrl + m", "~/.config/bspwm-serp/bin/serp dev menu resources"),
    b!("dev_ports", "Dev", "Portas abertas", "super + ctrl + o", "~/.config/bspwm-serp/bin/serp dev menu ports"),
    b!("dev_containers", "Dev", "Containers", "super + ctrl + d", "~/.config/bspwm-serp/bin/serp dev menu containers"),
    b!("dev_disks", "Dev", "Discos removíveis", "super + ctrl + u", "~/.config/bspwm-serp/bin/serp dev menu disks"),
    b!("dev_vpn", "Dev", "VPN / proxy", "super + ctrl + v", "~/.config/bspwm-serp/bin/serp dev menu vpn"),
    b!("dev_git", "Dev", "Git do terminal em foco", "super + ctrl + g", "~/.config/bspwm-serp/bin/serp dev menu git"),
    b!("night", "Programas", "Modo noturno liga/desliga", "super + n", "~/.config/bspwm-serp/bin/serp night toggle"),
    b!("display", "Programas", "Menu de tela (projetor)", "super + shift + p", "~/.config/bspwm-serp/bin/serp display menu"),
    b!("lock", "Programas", "Bloquear tela", "super + l", "~/.config/bspwm-serp/scripts/lock.sh"),
    // janelas
    b!("close", "Janelas", "Fechar janela", "super + q", "bspc node -c"),
    b!("kill", "Janelas", "Matar janela", "super + shift + q", "bspc node -k"),
    b!("float", "Janelas", "Alternar flutuante", "super + g", "bspc node -t '~floating'"),
    b!("pseudo", "Janelas", "Alternar pseudo-tiled", "super + p", "bspc node -t '~pseudo_tiled'"),
    b!("fullscreen", "Janelas", "Tela cheia", "super + f", "bspc node -t '~fullscreen'"),
    b!("monocle", "Janelas", "Alternar monocle", "super + m", "bspc desktop -l next"),
    b!("switcher", "Janelas", "Alt+Tab com prévias das janelas", "alt + Tab", "~/.config/bspwm-serp/bin/serp switcher"),
    b!("switcher_rev", "Janelas", "Alt+Tab ao contrário", "alt + shift + Tab", "~/.config/bspwm-serp/bin/serp switcher --reverse"),
    b!("overview", "Janelas", "Visão geral dos workspaces", "super + ctrl + Tab", "~/.config/bspwm-serp/bin/serp overview"),
    b!("tmux_overview", "Janelas", "Visão geral do tmux (sessões e janelas)", "super + alt + Tab", "~/.config/bspwm-serp/bin/serp tmux overview"),
    b!("focus_next", "Janelas", "Próxima janela", "super + Tab", "bspc node -f next.local.!hidden.window"),
    b!("focus_prev", "Janelas", "Janela anterior", "super + shift + Tab", "bspc node -f prev.local.!hidden.window"),
    b!("focus_dir", "Janelas", "Foco ←↓↑→ (só o modificador)", "super + {Left,Down,Up,Right}", "bspc node -f {west,south,north,east}"),
    b!("swap_dir", "Janelas", "Mover janela ←↓↑→", "super + shift + {Left,Down,Up,Right}", "bspc node -s {west,south,north,east}"),
    b!("resize_dir", "Janelas", "Redimensionar ←↓↑→", "super + ctrl + {Left,Down,Up,Right}", "bspc node -z {left -40 0,bottom 0 40,top 0 -40,right 40 0}"),
    b!("presel_dir", "Janelas", "Pré-seleção ←↓↑→", "super + alt + {Left,Down,Up,Right}", "bspc node -p {west,south,north,east}"),
    b!("presel_cancel", "Janelas", "Cancelar pré-seleção", "super + ctrl + space", "bspc node -p cancel"),
    // workspaces
    b!("ws_goto", "Workspaces", "Ir para workspace 1-10", "super + {1-9,0}", "bspc desktop -f '^{1-9,10}'"),
    b!("ws_send", "Workspaces", "Enviar janela p/ workspace", "super + shift + {1-9,0}", "bspc node -d '^{1-9,10}'"),
    b!("ws_prev", "Workspaces", "Workspace anterior", "super + Prior", "bspc desktop -f prev.local"),
    b!("ws_next", "Workspaces", "Próximo workspace", "super + Next", "bspc desktop -f next.local"),
    b!("settings_term", "Sessão", "Configurações (serp) em terminal flutuante", "super + comma", "~/.config/bspwm-serp/scripts/settings-term.sh"),
    b!("notif_history", "Sessão", "Histórico de notificações", "super + ctrl + n", "~/.config/bspwm-serp/bin/serp notif history"),
    b!("dnd_toggle", "Sessão", "Não incomodar (liga/desliga)", "super + shift + n", "~/.config/bspwm-serp/bin/serp dnd toggle"),
    b!("caffeine_toggle", "Sessão", "Caffeine: impedir bloqueio e suspensão", "super + ctrl + c", "~/.config/bspwm-serp/bin/serp caffeine toggle"),
    b!("dropdown", "Programas", "Terminal suspenso (desce do topo)", "super + grave", "~/.config/bspwm-serp/scripts/dropdown.sh"),
    b!("launch_win", "Programas", "Buscar janelas abertas", "super + o", "~/.config/bspwm-serp/scripts/launcher.sh janelas"),
    b!("launch_emoji", "Programas", "Emoji", "super + period", "~/.config/bspwm-serp/scripts/launcher.sh emoji"),
    b!("launch_web", "Programas", "Busca na web (g, yt, gh, aw…)", "super + slash", "~/.config/bspwm-serp/scripts/launcher.sh web"),
    b!("launch_files", "Programas", "Buscar arquivos", "super + shift + o", "~/.config/bspwm-serp/scripts/launcher.sh arquivos"),
    b!("launch_ssh", "Programas", "Servidores SSH", "super + ctrl + s", "~/.config/bspwm-serp/scripts/launcher.sh servidores"),
    b!("calc", "Programas", "Calculadora", "super + equal", "~/.config/bspwm-serp/scripts/launcher.sh calc"),
    b!("ws_wheel", "Workspaces", "Roda do mouse: workspace anterior/próximo", "super + button{4,5}", "bspc desktop -f {prev,next}.local"),
    b!("ws_send_wheel", "Workspaces", "Roda do mouse: leva a janela p/ o workspace anterior/próximo", "super + shift + button{4,5}", "bspc node -d {prev,next}.local --follow"),
    // sessão
    b!("reload", "Sessão", "Recarregar barra e atalhos", "super + shift + r", "~/.config/bspwm-serp/scripts/bar.sh; pkill -USR1 -x sxhkd"),
    b!("quit", "Sessão", "Sair do bspwm", "super + shift + ctrl + Escape", "bspc quit"),
    // mídia
    b!("vol_up", "Mídia", "Volume +", "XF86AudioRaiseVolume", "~/.config/bspwm-serp/bin/serp audio up 5"),
    b!("vol_down", "Mídia", "Volume −", "XF86AudioLowerVolume", "~/.config/bspwm-serp/bin/serp audio down 5"),
    b!("vol_mute", "Mídia", "Mudo", "XF86AudioMute", "~/.config/bspwm-serp/bin/serp audio toggle"),
    b!("play", "Mídia", "Play/Pause", "XF86AudioPlay", "playerctl play-pause"),
    b!("next", "Mídia", "Próxima faixa", "XF86AudioNext", "playerctl next"),
    b!("prev", "Mídia", "Faixa anterior", "XF86AudioPrev", "playerctl previous"),
    b!("bright_up", "Mídia", "Brilho +", "XF86MonBrightnessUp", "brightnessctl set 5%+"),
    b!("bright_down", "Mídia", "Brilho −", "XF86MonBrightnessDown", "brightnessctl set 5%-"),
    b!("shot_area", "Mídia", "Captura: selecionar área (foto/vídeo/editar/QR)", "super + shift + s", "~/.config/bspwm-serp/scripts/shot.sh area"),
    b!("shot_area2", "Mídia", "Captura: selecionar área (Print)", "Print", "~/.config/bspwm-serp/scripts/shot.sh area"),
    b!("shot_edit", "Mídia", "Captura: área e já abrir o editor", "shift + Print", "~/.config/bspwm-serp/scripts/shot.sh area --edit"),
    b!("shot_full", "Mídia", "Captura: tela inteira", "super + Print", "~/.config/bspwm-serp/scripts/shot.sh full"),
    b!("shot_full_edit", "Mídia", "Captura: tela inteira no editor", "super + shift + Print", "~/.config/bspwm-serp/scripts/shot.sh full --edit"),
    b!("shot_win", "Mídia", "Captura: janela em foco", "super + alt + Print", "~/.config/bspwm-serp/scripts/shot.sh window"),
    b!("shot_rec", "Mídia", "Gravar a tela (área) / parar gravação", "super + ctrl + Print", "~/.config/bspwm-serp/scripts/shot.sh area --video"),
];

/// Combinação efetiva (override do usuário ou padrão).
pub fn key_of<'a>(s: &'a Settings, b: &'a Bind) -> &'a str {
    s.keybinds.get(b.id).map(String::as_str).unwrap_or(b.key)
}

/// Atalhos com `{a,b}` na tecla só permitem trocar o modificador.
pub fn is_pattern(b: &Bind) -> bool {
    b.key.contains('{')
}

/// Normaliza espaços e caixa dos modificadores para comparar duplicatas.
pub fn normalize(key: &str) -> String {
    key.split('+').map(|p| p.trim().to_lowercase()).collect::<Vec<_>>().join("+")
}

/// Ids de atalhos que colidem com `id` (mesma combinação; padrões `{}` comparam o texto inteiro).
pub fn conflicts(s: &Settings, id: &str) -> Vec<&'static str> {
    let Some(me) = BINDS.iter().find(|b| b.id == id) else { return vec![] };
    let mine = normalize(key_of(s, me));
    BINDS.iter().filter(|b| b.id != id && normalize(key_of(s, b)) == mine).map(|b| b.id).collect()
}

pub fn render_sxhkdrc(s: &Settings) -> String {
    let mut out = String::from("# GERADO pelo serp — edite pelo app (serp) ou em settings.toml\n");
    let mut last = "";
    for b in BINDS {
        if b.group != last {
            out.push_str(&format!("\n# ── {} ──\n", b.group));
            last = b.group;
        }
        // com o deslize de workspace ligado, a troca passa pelo `serp ws` (que dá a direção ao picom)
        let slide = s.appearance.animations && s.motion.workspace && crate::picomx::detect() == crate::picomx::Flavor::Stock;
        let base_cmd = match (b.id, slide) {
            ("ws_goto", true) => "~/.config/bspwm-serp/bin/serp ws goto {1-9,10}",
            ("ws_prev", true) => "~/.config/bspwm-serp/bin/serp ws prev",
            ("ws_next", true) => "~/.config/bspwm-serp/bin/serp ws next",
            ("ws_wheel", true) => "~/.config/bspwm-serp/bin/serp ws {prev,next} --drop-late",
            ("ws_send_wheel", true) => "~/.config/bspwm-serp/bin/serp ws {prev,next} --move --drop-late",
            // sem deslize também descarta o excesso da roda: usa o serp ws, que já ignora o que não cabe
            ("ws_wheel", false) => "~/.config/bspwm-serp/bin/serp ws {prev,next} --drop-late",
            ("ws_send_wheel", false) => "~/.config/bspwm-serp/bin/serp ws {prev,next} --move --drop-late",
            _ => b.cmd,
        };
        let cmd = base_cmd
            .replace("{terminal}", &s.terminal.command)
            .replace("{files}", &s.apps.file_manager)
            .replace("{browser}", &s.apps.browser);
        out.push_str(&format!("# {}\n{}\n\t{}\n", b.desc, key_of(s, b), cmd));
    }
    out
}
