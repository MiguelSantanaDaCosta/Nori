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

// ───────────────────────── análise de combinações (sintaxe do sxhkd) ─────────────────────────
/// Mais expansões do que isto numa só linha (`{a-z}{a-z}{a-z}`…) não são analisadas.
pub const MAX_EXPANSION: usize = 128;
const MOD_ORDER: [&str; 4] = ["super", "ctrl", "alt", "shift"];

/// Uma combinação concreta: modificadores como CONJUNTO (ordem canônica) e a tecla final.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Combo {
    pub mods: Vec<String>,
    pub key: String,
}

impl std::fmt::Display for Combo {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        for m in &self.mods {
            write!(f, "{m} + ")?;
        }
        write!(f, "{}", self.key)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Parsed {
    Combos(Vec<Combo>),
    /// sintaxe que o Nori não analisa (acordes `a ; b`, `:` …): só compara o texto
    Advanced(String),
}

fn canon_mod(m: &str) -> String {
    match m.to_lowercase().as_str() {
        "super" | "mod4" => "super".into(),
        "ctrl" | "control" => "ctrl".into(),
        "alt" | "mod1" => "alt".into(),
        "shift" => "shift".into(),
        o => o.to_string(),
    }
}

/// Expande `{a,b}` e intervalos `{1-9,0}` (sem aninhar). Erro explica o limite ou o problema.
pub fn expand_braces(s: &str) -> Result<Vec<String>, String> {
    let Some(open) = s.find('{') else { return Ok(vec![s.to_string()]) };
    let Some(close_rel) = s[open..].find('}') else { return Err("chave '{' sem '}'".into()) };
    let close = open + close_rel;
    if s[open + 1..close].contains('{') {
        return Err("chaves aninhadas não são analisadas".into());
    }
    let mut items: Vec<String> = vec![];
    for it in s[open + 1..close].split(',') {
        let it = it.trim();
        let cs: Vec<char> = it.chars().collect();
        if cs.len() == 3 && cs[1] == '-' && cs[0].is_ascii_alphanumeric() && cs[2].is_ascii_alphanumeric() && cs[0] <= cs[2] {
            items.extend((cs[0]..=cs[2]).map(|c| c.to_string()));
        } else {
            items.push(it.to_string());
        }
        if items.len() > MAX_EXPANSION {
            return Err(format!("expansão com mais de {MAX_EXPANSION} combinações"));
        }
    }
    let rest = expand_braces(&s[close + 1..])?;
    if items.len() * rest.len() > MAX_EXPANSION {
        return Err(format!("expansão com mais de {MAX_EXPANSION} combinações"));
    }
    let mut out = vec![];
    for i in &items {
        for r in &rest {
            out.push(format!("{}{}{}", &s[..open], i, r));
        }
    }
    Ok(out)
}

/// Lê a combinação. `Err` = sintaxe inválida ou grande demais; `Advanced` = existe, mas não é analisada.
pub fn parse(key: &str) -> Result<Parsed, String> {
    let key = key.trim();
    if key.is_empty() {
        return Err("a combinação está vazia".into());
    }
    if key.contains(';') || key.contains(':') {
        return Ok(Parsed::Advanced(key.split_whitespace().collect::<Vec<_>>().join(" ").to_lowercase()));
    }
    let mut out = vec![];
    for e in expand_braces(key)? {
        let parts: Vec<&str> = e.split('+').map(str::trim).collect();
        let (last, mods) = parts.split_last().ok_or("combinação vazia")?;
        if last.is_empty() {
            return Err("falta a tecla principal depois do último '+'".into());
        }
        let mut ms: Vec<String> = mods.iter().filter(|m| !m.is_empty()).map(|m| canon_mod(m)).collect();
        ms.sort_by_key(|m| (MOD_ORDER.iter().position(|o| o == m).unwrap_or(usize::MAX), m.clone()));
        ms.dedup();
        // `@` (soltar) e `~` (repetir o evento) não mudam QUAL tecla é; ficam fora da comparação
        let k = last.trim_start_matches(['@', '~']);
        let k = if k.chars().count() == 1 && k.chars().all(|c| c.is_ascii_alphabetic()) { k.to_lowercase() } else { k.to_string() };
        out.push(Combo { mods: ms, key: k });
    }
    Ok(Parsed::Combos(out))
}

/// Forma canônica para comparar/mostrar: modificadores em ordem fixa, caixa uniforme (para sintaxe avançada, o texto normalizado).
pub fn normalize(key: &str) -> String {
    match parse(key) {
        Ok(Parsed::Combos(v)) => v.iter().map(|c| c.to_string()).collect::<Vec<_>>().join(" | "),
        Ok(Parsed::Advanced(t)) => t,
        Err(_) => key.split('+').map(|p| p.trim().to_lowercase()).collect::<Vec<_>>().join(" + "),
    }
}

/// Teclas que valem SEM modificador: função, multimídia (XF86…), Print e poucas de sistema.
fn bare_ok(k: &str) -> bool {
    k.starts_with("XF86") || k == "Print" || k == "Pause" || k == "Menu" || k == "Scroll_Lock" || (k.starts_with('F') && k[1..].parse::<u8>().is_ok_and(|n| (1..=24).contains(&n)))
}

/// A UMA validação (diálogo, digitação manual, `serp keys set`, `serp set`, persistência): devolve a forma canônica ou o motivo.
pub fn validate_combo(key: &str) -> Result<String, String> {
    match parse(key)? {
        Parsed::Advanced(t) => Ok(t),
        Parsed::Combos(v) => {
            for c in &v {
                if MOD_ORDER.contains(&c.key.as_str()) {
                    return Err(format!("«{}» é um modificador: falta a tecla principal", c.key));
                }
                if c.mods.is_empty() && !bare_ok(&c.key) {
                    return Err(format!("«{}» sozinha roubaria a tecla do sistema inteiro: use um modificador (Super, Ctrl, Alt) — só F1–F24, multimídia (XF86…) e Print valem sem modificador", c.key));
                }
            }
            Ok(normalize(key))
        }
    }
}

/// Dois atalhos colidem quando alguma expansão de um é igual a alguma do outro (ou, em sintaxe avançada, quando o texto é igual).
fn collide(a: &Parsed, b: &Parsed) -> Option<String> {
    match (a, b) {
        (Parsed::Combos(x), Parsed::Combos(y)) => x.iter().find(|c| y.contains(c)).map(|c| c.to_string()),
        (Parsed::Advanced(x), Parsed::Advanced(y)) => (x == y).then(|| x.clone()),
        _ => None,
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Conflict {
    pub id: &'static str,
    pub desc: &'static str,
    /// a combinação em que colidem (canônica)
    pub combo: String,
}

fn parsed_of(s: &Settings, b: &Bind) -> Parsed {
    parse(key_of(s, b)).unwrap_or_else(|_| Parsed::Advanced(key_of(s, b).to_lowercase()))
}

/// Quem colide com `id`, com a ação, a combinação e o identificador.
pub fn conflicts_detail(s: &Settings, id: &str) -> Vec<Conflict> {
    let Some(me) = BINDS.iter().find(|b| b.id == id) else { return vec![] };
    let mine = parsed_of(s, me);
    BINDS.iter().filter(|b| b.id != id).filter_map(|b| collide(&mine, &parsed_of(s, b)).map(|combo| Conflict { id: b.id, desc: b.desc, combo })).collect()
}

/// Ids de atalhos que colidem com `id`.
pub fn conflicts(s: &Settings, id: &str) -> Vec<&'static str> {
    conflicts_detail(s, id).into_iter().map(|c| c.id).collect()
}

/// Atalhos (ids) cuja sintaxe o Nori não consegue analisar: ficam fora da detecção de colisões.
pub fn unanalyzable(s: &Settings) -> Vec<&'static str> {
    BINDS.iter().filter(|b| matches!(parse(key_of(s, b)), Ok(Parsed::Advanced(_)) | Err(_))).map(|b| b.id).collect()
}

/// Troca as combinações de `a` e `b` numa única edição. Erro se surgir um terceiro conflito (nada é alterado).
pub fn swap(s: &mut Settings, a: &str, b: &str) -> Result<(), String> {
    let (ba, bb) = (BINDS.iter().find(|x| x.id == a).ok_or("ação desconhecida")?, BINDS.iter().find(|x| x.id == b).ok_or("ação desconhecida")?);
    let (ka, kb) = (key_of(s, ba).to_string(), key_of(s, bb).to_string());
    for (bind, newk) in [(ba, &kb), (bb, &ka)] {
        if is_pattern(bind) != newk.contains('{') {
            return Err(format!("«{}» não pode receber «{newk}» (um é padrão {{a,b}} e o outro não)", bind.desc));
        }
    }
    let mut t = s.clone();
    set_override(&mut t, ba, &kb);
    set_override(&mut t, bb, &ka);
    for id in [a, b] {
        let others: Vec<Conflict> = conflicts_detail(&t, id).into_iter().filter(|c| c.id != a && c.id != b).collect();
        if let Some(c) = others.first() {
            return Err(format!("a troca criaria outro conflito: «{}» ({}) já usa {}", c.desc, c.id, c.combo));
        }
    }
    *s = t;
    Ok(())
}

/// Grava a combinação como override (some se for igual ao padrão).
pub fn set_override(s: &mut Settings, b: &Bind, combo: &str) {
    if normalize(combo) == normalize(b.key) {
        s.keybinds.remove(b.id);
    } else {
        s.keybinds.insert(b.id.to_string(), combo.to_string());
    }
}

// ───────────────────────── busca ─────────────────────────
/// minúsculas, sem acento e sem espaços ao redor de `+`: «Super + C» e «super+c» viram a mesma coisa
pub fn fold(s: &str) -> String {
    let mut o = String::new();
    for c in s.chars().flat_map(char::to_lowercase) {
        o.push(match c {
            'á' | 'à' | 'â' | 'ã' | 'ä' => 'a',
            'é' | 'è' | 'ê' | 'ë' => 'e',
            'í' | 'ì' | 'î' | 'ï' => 'i',
            'ó' | 'ò' | 'ô' | 'õ' | 'ö' => 'o',
            'ú' | 'ù' | 'û' | 'ü' => 'u',
            'ç' => 'c',
            o => o,
        });
    }
    o
}

/// Índices de BINDS que casam com a busca, os melhores primeiro (combinação exata → descrição começando → contém). Sem limite de quantidade.
pub fn search(s: &Settings, q: &str) -> Vec<usize> {
    let q = fold(q.trim());
    if q.is_empty() {
        return (0..BINDS.len()).collect();
    }
    let qn: String = q.chars().filter(|c| !c.is_whitespace()).collect();
    let mut hits: Vec<(u8, usize)> = vec![];
    for (i, b) in BINDS.iter().enumerate() {
        let key = fold(key_of(s, b));
        let keyn: String = key.chars().filter(|c| !c.is_whitespace()).collect();
        let desc = fold(b.desc);
        let rank = if keyn == qn || normalize(&fold(key_of(s, b))).replace(' ', "") == qn {
            0
        } else if desc == q {
            1
        } else if desc.starts_with(&q) {
            2
        } else if desc.contains(&q) || fold(b.group).contains(&q) {
            3
        } else if keyn.contains(&qn) {
            4
        } else {
            continue;
        };
        hits.push((rank, i));
    }
    hits.sort();
    hits.into_iter().map(|(_, i)| i).collect()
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

#[cfg(test)]
mod tests_analise {
    use super::*;

    fn s_with(over: &[(&str, &str)]) -> Settings {
        let mut s = Settings::default();
        for (k, v) in over {
            s.keybinds.insert((*k).into(), (*v).into());
        }
        s
    }

    #[test]
    fn modificadores_sao_conjunto_e_a_tecla_final_e_preservada() {
        assert_eq!(normalize("ctrl + super + c"), normalize("super + ctrl + c"));
        assert_eq!(normalize("Super+Ctrl+C"), "super + ctrl + c");
        assert_ne!(normalize("super + ctrl + c"), normalize("super + ctrl + v"), "a tecla final não é misturada com os modificadores");
        assert_eq!(normalize("mod4 + control + c"), "super + ctrl + c", "apelidos do X");
    }

    #[test]
    fn colisao_independe_da_ordem_dos_modificadores() {
        let s = s_with(&[("terminal", "super + ctrl + p")]); // perf_menu usa super + ctrl + p
        let c = conflicts_detail(&s, "terminal");
        assert!(c.iter().any(|c| c.combo == "super + ctrl + p"), "{c:?}");
        let s = s_with(&[("terminal", "ctrl + super + p")]);
        assert!(!conflicts(&s, "terminal").is_empty(), "ordem trocada continua colidindo");
    }

    #[test]
    fn atalho_unico_colide_com_o_padrao_expandido() {
        let s = s_with(&[("terminal", "super + 5")]);
        let c = conflicts_detail(&s, "terminal");
        assert!(c.iter().any(|c| c.id == "ws_goto" && c.combo == "super + 5"), "{c:?}");
        let s = s_with(&[("terminal", "super + 0")]);
        assert!(conflicts(&s, "terminal").contains(&"ws_goto"), "o 0 de {{1-9,0}}");
        let s = s_with(&[("terminal", "super + 11")]);
        assert!(!conflicts(&s, "terminal").contains(&"ws_goto"));
    }

    #[test]
    fn expansao_tem_limite_e_sintaxe_avancada_e_sinalizada() {
        assert!(expand_braces("super + {a-z}").is_ok());
        assert_eq!(expand_braces("super + {a-z}").unwrap().len(), 26);
        let e = expand_braces("super + {a-z}{a-z}{a-z}").unwrap_err();
        assert!(e.contains("128"), "{e}");
        assert!(parse("super + {a-z}{a-z}{a-z}").is_err());
        assert!(expand_braces("a {b {c,d}}").is_err(), "aninhado");
        assert!(matches!(parse("super + a ; b"), Ok(Parsed::Advanced(_))), "acorde");
        let s = s_with(&[("terminal", "super + a ; b")]);
        assert!(unanalyzable(&s).contains(&"terminal"));
        assert!(!unanalyzable(&Settings::default()).iter().any(|i| *i == "ws_goto"), "os padrões legítimos são analisados");
    }

    #[test]
    fn validacao_unica_recusa_letra_solta_e_mantem_o_que_e_legitimo() {
        assert!(validate_combo("x").unwrap_err().contains("sozinha"));
        assert!(validate_combo("super +").is_err());
        assert!(validate_combo("super + shift").unwrap_err().contains("modificador"));
        assert!(validate_combo("").is_err());
        for ok in ["F5", "F24", "Print", "XF86AudioMute", "XF86MonBrightnessUp", "super + {1-9,0}", "super + button{4,5}", "super + ctrl + {Left,Down,Up,Right}", "~Print"] {
            assert!(validate_combo(ok).is_ok(), "{ok}: {:?}", validate_combo(ok));
        }
        assert!(validate_combo("F25").is_err(), "só F1–F24");
        // todos os padrões do projeto passam na validação
        for b in BINDS {
            assert!(validate_combo(b.key).is_ok(), "{}: {:?}", b.id, validate_combo(b.key));
        }
    }

    #[test]
    fn persistencia_usa_a_mesma_validacao() {
        let mut s = Settings::default();
        assert!(s.set("keybinds.central", "x").is_err() || s.set("keybinds.central", "x").is_err());
        let id = BINDS.iter().find(|b| b.desc.contains("Central")).unwrap().id;
        assert!(s.set(&format!("keybinds.{id}"), "x").is_err(), "letra solta recusada ao gravar");
        assert!(s.set(&format!("keybinds.{id}"), "super + ctrl + k").is_ok());
        assert!(s.set("keybinds.nao_existe", "super + k").is_err());
        let mut bad = Settings::default();
        bad.keybinds.insert(id.into(), "x".into());
        assert!(bad.validate().iter().any(|e| e.contains("sozinha")), "{:?}", bad.validate());
    }

    #[test]
    fn busca_aceita_as_duas_formas_ignora_acento_e_nao_corta() {
        let s = Settings::default();
        let central = BINDS.iter().position(|b| b.desc.contains("Central de controle")).unwrap();
        for q in ["super+c", "super + c", "SUPER + C", "central", "CENTRAL DE CONTROLE"] {
            assert!(search(&s, q).contains(&central), "{q}");
        }
        assert_eq!(search(&s, "super+c")[0], central, "a combinação exata vem primeiro");
        assert_eq!(fold("Área de Transferência ç"), "area de transferencia c");
        assert!(search(&s, "xyznada").is_empty());
        let prog = search(&s, "programas");
        assert!(prog.len() > 12, "o grupo inteiro, sem corte em 12: {}", prog.len());
        assert_eq!(search(&s, "").len(), BINDS.len());
    }

    #[test]
    fn troca_de_duas_combinacoes_numa_operacao() {
        let mut s = Settings::default();
        let (t, f) = (BINDS.iter().find(|b| b.id == "terminal").unwrap().key, BINDS.iter().find(|b| b.id == "files").unwrap().key);
        swap(&mut s, "terminal", "files").unwrap();
        assert_eq!(key_of(&s, BINDS.iter().find(|b| b.id == "terminal").unwrap()), f);
        assert_eq!(key_of(&s, BINDS.iter().find(|b| b.id == "files").unwrap()), t);
        assert!(conflicts(&s, "terminal").is_empty() && conflicts(&s, "files").is_empty());
        swap(&mut s, "terminal", "files").unwrap();
        assert!(s.keybinds.is_empty(), "voltou ao padrão: sem overrides");
        // terceiro conflito: o navegador já usa o que o terminal receberia → nada muda
        let mut s2 = s_with(&[("browser", f)]);
        let before = s2.clone();
        assert!(swap(&mut s2, "terminal", "files").unwrap_err().contains("outro conflito"));
        assert_eq!(s2, before);
        // padrão não troca com não padrão
        assert!(swap(&mut Settings::default(), "terminal", "ws_goto").is_err());
    }
}
