// SPDX-License-Identifier: MIT
// Copyright (c) 2026 Nori contributors
use crate::{
    apply, clip, edits, txn,
    config::{AutoEntry, MonitorCfg, Settings},
    display, motion, night,
    fonts,
    keybinds::{self, BINDS},
    mock::{self, Focus, Mock},
    palette::{self, Palette},
    lists, paths, presets,
    preview::{Previews, Slot},
    schema::{self, Field, Kind, SECTIONS},
};
use anyhow::Result;
use crate::icons;
use crate::sound;
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::time::{Duration, Instant};
use ratatui::{
    DefaultTerminal, Frame,
    crossterm::event::{self, DisableMouseCapture, EnableMouseCapture, Event, KeyCode, KeyEvent, KeyEventKind, KeyModifiers, MouseButton, MouseEvent, MouseEventKind},
    layout::{Constraint, Layout, Rect},
    style::{Color, Modifier, Style},
    text::{Line, Span},
    widgets::{Block, Borders, Clear, List, ListItem, ListState, Paragraph, Wrap},
};

const MODS: [&str; 4] = ["super", "ctrl", "alt", "shift"];

enum Target {
    Path(String),
    Wallpaper,
    Tab,
    MonAction(String),
    MonField(String, &'static str),
}

struct Capture {
    id: &'static str,
    mods: [bool; 4],
    pattern: bool,
    suffix: String,
}

enum Mode {
    Browse,
    Text { path: String, title: String, buf: String },
    Pick { target: Target, title: String, items: Vec<String>, filter: String, idx: usize, current: String },
    Capture(Capture),
    ConfirmQuit,
    ConfirmClip,
    /// busca global de configurações (tecla /)
    Search { buf: String, idx: usize },
    /// busca dentro da aba Atalhos (por descrição, grupo ou combinação)
    KeyFind { buf: String, idx: usize },
    /// linha de comando estilo vim (tecla :)
    Cmd { buf: String },
    /// tela alterada: confirmar em N segundos ou reverte sozinho
    DisplayConfirm { deadline: Instant, revert: Vec<MonitorCfg>, token: String },
    /// o settings.toml mudou no disco depois de aberto: recarregar, ver as diferenças ou sobrescrever
    External { disk: String },
    /// a combinação nova colide com outra(s) ação(ões): escolher outra tecla, trocar as duas ou cancelar
    KeyConflict { id: &'static str, combo: String, conflicts: Vec<keybinds::Conflict> },
    /// `:diff`: o que mudou em relação ao último salvamento, com a ação de desfazer um item (x / Enter)
    Diff { items: Vec<edits::Change>, files: Vec<String>, sel: usize },
    /// `:defaults`: confirmar a restauração do padrão da aba atual
    ConfirmDefaults { tab: usize },
    /// visualizador de texto só de leitura (:diff, :history, diferenças); ↑↓ PgUp PgDn, Esc fecha
    Info { title: String, lines: Vec<String>, top: usize },
}

struct App {
    s: Settings,
    saved: Settings,
    tab: usize,
    sel: Vec<usize>,
    mode: Mode,
    status: Option<(String, bool)>,
    accent: Color,
    swatches: Vec<(String, Color)>,
    /// paleta cacheada do último apply (matugen) — usada pela prévia
    pal: Palette,
    prev: Previews,
    show_prev: bool,
    side_rect: Rect,
    /// linhas da barra lateral (cabeçalho de grupo = None, aba = Some(índice)) e a área da lista, para o clique
    side_rows: Vec<Option<usize>>,
    side_list: Rect,
    /// arte da Nori na barra lateral (arquivo, linhas) e o último momento de atividade (ela dorme quando você some)
    art: Option<(String, Vec<Line<'static>>)>,
    last_input: Instant,
    /// navegação estilo vim: o foco está na barra lateral (true) ou na lista de campos (false)
    focus_side: bool,
    /// prefixo numérico (5j) e primeira tecla de uma sequência (gg, gt, dd)
    count: usize,
    pending: Option<char>,
    /// estado da lista de campos (para o clique do mouse achar a linha) e se a linha visual == índice do campo
    main_state: RefCell<ListState>,
    main_area: Cell<Rect>,
    /// botão "▶ Tocar" do seletor de sons (para o clique do mouse)
    play_btn: Cell<Rect>,
    main_direct: Cell<bool>,
    last_click: Option<(Instant, usize)>,
    presets: Vec<presets::Info>,
    preset_cache: HashMap<String, Settings>,
    /// wallpaper de um perfil completo carregado: aplicado ao salvar
    pending_wall: Option<String>,
    /// o texto do settings.toml quando foi lido (None = não existia): base para detectar edição externa
    base_text: Option<String>,
    /// salvamento que publicou os arquivos mas cuja recarga falhou: `:w` repete só a recarga
    pending_reload: Option<txn::Pending>,
    /// `:wq` espera a confirmação de tela antes de sair
    quit_after: bool,
    /// valores lidos do disco para o desenho (relidos a cada 1,5 s, não a cada quadro)
    vcache: RefCell<HashMap<&'static str, (Instant, String)>>,
    /// desfazer/refazer em memória (uma entrada por operação do usuário)
    hist: edits::History,
    /// a operação em curso já cuidou do histórico (desfazer/refazer/recarregar): não registrar de novo
    skip_hist: bool,
    /// quantas propriedades diferem do último estado salvo (+1 se há wallpaper pendente)
    changes: usize,
    /// marco zero da demonstração animada de Movimento
    t0: Instant,
    /// saídas do xrandr (vazio se não houver servidor X)
    outputs: Vec<display::Output>,
    quit: bool,
}

fn hex(c: &str) -> Option<Color> {
    let c = c.trim_start_matches('#');
    if c.len() != 6 {
        return None;
    }
    let n = u32::from_str_radix(c, 16).ok()?;
    Some(Color::Rgb((n >> 16) as u8, (n >> 8) as u8, n as u8))
}

fn load_palette() -> (Color, Vec<(String, Color)>, Palette) {
    let mut accent = Color::Magenta;
    let mut sw = vec![];
    let mut full = Palette::new();
    if let Ok(t) = std::fs::read_to_string(paths::root().join("generated/palette.json")) {
        if let Ok(v) = serde_json::from_str::<serde_json::Value>(&t) {
            if let Some(c) = v["colors"]["primary"].as_str().and_then(hex) {
                accent = c;
            }
            if let Some(o) = v["colors"].as_object() {
                for (k, val) in o {
                    if let Some(h) = val.as_str() {
                        full.insert(k.clone(), h.to_string());
                    }
                }
            }
            for role in ["bg", "surface", "surface_hi", "outline", "text", "primary", "secondary", "tertiary", "error"] {
                if let Some(c) = v["colors"][role].as_str().and_then(hex) {
                    sw.push((role.to_string(), c));
                }
            }
        }
    }
    (accent, sw, full)
}

/// KeyCode -> nome do keysym no formato do sxhkd.
fn keysym(code: KeyCode) -> Option<String> {
    use ratatui::crossterm::event::{MediaKeyCode as M};
    Some(match code {
        KeyCode::Char(' ') => "space".into(),
        KeyCode::Char(c) => match c {
            ',' => "comma".into(),
            '.' => "period".into(),
            '/' => "slash".into(),
            '\\' => "backslash".into(),
            ';' => "semicolon".into(),
            '\'' => "apostrophe".into(),
            '-' => "minus".into(),
            '=' => "equal".into(),
            '[' => "bracketleft".into(),
            ']' => "bracketright".into(),
            '`' => "grave".into(),
            '!' => "exclam".into(),
            '@' => "at".into(),
            '#' => "numbersign".into(),
            '$' => "dollar".into(),
            '%' => "percent".into(),
            '&' => "ampersand".into(),
            '*' => "asterisk".into(),
            '(' => "parenleft".into(),
            ')' => "parenright".into(),
            '_' => "underscore".into(),
            '+' => "plus".into(),
            '{' => "braceleft".into(),
            '}' => "braceright".into(),
            '|' => "bar".into(),
            ':' => "colon".into(),
            '"' => "quotedbl".into(),
            '<' => "less".into(),
            '>' => "greater".into(),
            '?' => "question".into(),
            '~' => "asciitilde".into(),
            '^' => "asciicircum".into(),
            // teclado ABNT2: ç, acentos, trema, grau e seção
            'ç' | 'Ç' => "ccedilla".into(),
            'á' | 'Á' => "aacute".into(),
            'à' | 'À' => "agrave".into(),
            'â' | 'Â' => "acircumflex".into(),
            'ã' | 'Ã' => "atilde".into(),
            'é' | 'É' => "eacute".into(),
            'ê' | 'Ê' => "ecircumflex".into(),
            'í' | 'Í' => "iacute".into(),
            'ó' | 'Ó' => "oacute".into(),
            'ô' | 'Ô' => "ocircumflex".into(),
            'õ' | 'Õ' => "otilde".into(),
            'ú' | 'Ú' => "uacute".into(),
            'ü' | 'Ü' => "udiaeresis".into(),
            '´' => "acute".into(),
            '¨' => "diaeresis".into(),
            '°' => "degree".into(),
            '§' => "section".into(),
            '¹' => "onesuperior".into(),
            '²' => "twosuperior".into(),
            '³' => "threesuperior".into(),
            c => c.to_lowercase().to_string(),
        },
        KeyCode::Enter => "Return".into(),
        KeyCode::Tab | KeyCode::BackTab => "Tab".into(),
        KeyCode::Backspace => "BackSpace".into(),
        KeyCode::Delete => "Delete".into(),
        KeyCode::Insert => "Insert".into(),
        KeyCode::Home => "Home".into(),
        KeyCode::End => "End".into(),
        KeyCode::PageUp => "Prior".into(),
        KeyCode::PageDown => "Next".into(),
        KeyCode::Left => "Left".into(),
        KeyCode::Right => "Right".into(),
        KeyCode::Up => "Up".into(),
        KeyCode::Down => "Down".into(),
        KeyCode::PrintScreen => "Print".into(),
        KeyCode::F(n) => format!("F{n}"),
        KeyCode::Media(m) => match m {
            M::PlayPause | M::Play | M::Pause => "XF86AudioPlay".into(),
            M::TrackNext => "XF86AudioNext".into(),
            M::TrackPrevious => "XF86AudioPrev".into(),
            M::RaiseVolume => "XF86AudioRaiseVolume".into(),
            M::LowerVolume => "XF86AudioLowerVolume".into(),
            M::MuteVolume => "XF86AudioMute".into(),
            _ => return None,
        },
        _ => return None,
    })
}

/// A Nori desenhada com meios-blocos (▀▄): cada célula do terminal mostra dois pixels. `cols` x `rows` células.
fn mascot_lines(file: &str, cols: u32, rows: u32) -> Vec<Line<'static>> {
    let Ok(img) = image::open(paths::root().join("generated").join(file)) else { return vec![] };
    let small = image::imageops::resize(&img.to_rgba8(), cols, rows * 2, image::imageops::FilterType::Triangle);
    let px = |x: u32, y: u32| {
        let p = small.get_pixel(x, y).0;
        (p[3] > 60).then_some(Color::Rgb(p[0], p[1], p[2]))
    };
    (0..rows)
        .map(|r| {
            Line::from(
                (0..cols)
                    .map(|c| match (px(c, r * 2), px(c, r * 2 + 1)) {
                        (Some(t), Some(b)) => Span::styled("▀", Style::new().fg(t).bg(b)),
                        (Some(t), None) => Span::styled("▀", Style::new().fg(t)),
                        (None, Some(b)) => Span::styled("▄", Style::new().fg(b)),
                        (None, None) => Span::raw(" "),
                    })
                    .collect::<Vec<_>>(),
            )
        })
        .collect()
}

#[cfg(test)]
mod regressoes;

fn centered(area: Rect, w: u16, h: u16) -> Rect {
    let w = w.min(area.width);
    let h = h.min(area.height);
    Rect { x: area.x + (area.width - w) / 2, y: area.y + (area.height - h) / 2, width: w, height: h }
}

fn pad(s: &str, n: usize) -> String {
    let len = s.chars().count();
    if len >= n { s.chars().take(n.saturating_sub(1)).collect::<String>() + " " } else { format!("{s}{}", " ".repeat(n - len)) }
}

impl App {
    fn new(prev: Previews) -> Result<Self> {
        let s = Settings::load()?;
        let base_text = std::fs::read_to_string(paths::settings_file()).ok();
        let (accent, swatches, pal) = load_palette();
        let mut a = Self { saved: s.clone(), s, tab: 0, sel: vec![0; schema::tab_count()], mode: Mode::Browse, status: None, accent, swatches, pal, prev, show_prev: true, side_rect: Rect::default(), side_rows: vec![], side_list: Rect::default(), art: None, last_input: Instant::now(), focus_side: false, count: 0, pending: None, main_state: RefCell::new(ListState::default()), main_area: Cell::new(Rect::default()), play_btn: Cell::new(Rect::default()), main_direct: Cell::new(false), last_click: None, presets: vec![], preset_cache: HashMap::new(), pending_wall: None, base_text, pending_reload: None, quit_after: false, vcache: RefCell::new(HashMap::new()), hist: edits::History::default(), skip_hist: false, changes: 0, t0: Instant::now(), outputs: display::query().unwrap_or_default(), quit: false };
        a.reload_presets();
        a.refresh_accent();
        Ok(a)
    }

    fn reload_presets(&mut self) {
        self.presets = presets::list();
        self.preset_cache = self.presets.iter().filter_map(|i| presets::read(i).ok().map(|p| (i.label(), p))).collect();
    }

    /// Configurações como ficariam com o preset sob o cursor (para a prévia).
    fn preset_preview(&self) -> Option<Settings> {
        let info = self.presets.get(self.sel[self.tab])?;
        let raw = self.preset_cache.get(&info.label())?;
        if info.full {
            return Some(raw.clone());
        }
        let mut s = self.s.clone();
        presets::merge(&mut s, raw);
        Some(s)
    }

    /// Paleta da prévia: tema fixo atualiza na hora; com matugen usa a do último apply.
    fn live_pal(&self) -> Palette {
        if !self.s.theme.matugen {
            if let Ok(p) = palette::builtin(&self.s.theme.static_theme) {
                return p;
            }
        }
        if self.pal.is_empty() {
            return palette::builtin(&self.s.theme.static_theme).unwrap_or_default();
        }
        self.pal.clone()
    }

    fn refresh_accent(&mut self) {
        if let Some(c) = self.live_pal().get("primary").and_then(|h| mock::hex(h)) {
            self.accent = Color::Rgb(c.0, c.1, c.2);
        }
    }

    fn dirty(&self) -> bool {
        self.s != self.saved || self.pending_wall.is_some()
    }
    fn is_keys(&self) -> bool {
        self.tab == SECTIONS.len()
    }
    fn is_presets(&self) -> bool {
        self.tab == SECTIONS.len() + 1
    }
    fn is_autostart(&self) -> bool {
        self.tab == SECTIONS.len() + 2
    }
    fn is_rules(&self) -> bool {
        self.tab == SECTIONS.len() + 3
    }
    fn is_monitors(&self) -> bool {
        self.tab == SECTIONS.len() + 4
    }
    /// abas de lista editável (sem campos do esquema)
    fn is_list(&self) -> bool {
        self.is_keys() || self.is_presets() || self.is_autostart() || self.is_rules() || self.is_monitors()
    }

    /// nomes das linhas da aba Monitores: conectados primeiro, depois os só configurados
    fn mon_rows(&self) -> Vec<String> {
        let mut v: Vec<String> = display::connected(&self.outputs).iter().map(|o| o.name.clone()).collect();
        for m in &self.s.monitors {
            if !v.contains(&m.name) {
                v.push(m.name.clone());
            }
        }
        v
    }

    /// Garante config explícita (monta a partir dos monitores conectados) e altera um monitor.
    fn set_mon(&mut self, name: &str, f: impl FnOnce(&mut MonitorCfg)) {
        if self.s.monitors.is_empty() {
            self.s.monitors = display::preset_extend(&self.outputs);
        }
        if !self.s.monitors.iter().any(|m| m.name == name) {
            self.s.monitors.push(MonitorCfg { name: name.to_string(), ..Default::default() });
        }
        if let Some(m) = self.s.monitors.iter_mut().find(|m| m.name == name) {
            f(m);
        }
    }

    fn redetect(&mut self) {
        self.outputs = display::query().unwrap_or_default();
        let n = self.mon_rows().len();
        self.say(if self.outputs.is_empty() { "Sem servidor X: abra o serp dentro da sessão gráfica".to_string() } else { format!("{n} saída(s) detectada(s)") }, !self.outputs.is_empty());
    }

    /// Aplica a configuração de tela (conferida pelo `display::apply`) e pede confirmação: Enter mantém e grava; Esc ou
    /// 15 s revertem. Nada é gravado antes da confirmação; o vigia em `display::start_confirm` devolve as telas mesmo se a TUI morrer.
    fn apply_display(&mut self, _prev: Vec<MonitorCfg>) {
        let before = display::query().unwrap_or_default();
        let revert = display::snapshot(&before);
        match display::apply(&self.s, false) {
            Ok(Some(_)) => {
                std::thread::sleep(Duration::from_millis(800));
                display::refresh_session(&self.s);
                self.outputs = display::query().unwrap_or_default();
                let token = display::start_confirm(15_000).unwrap_or_default();
                self.mode = Mode::DisplayConfirm { deadline: Instant::now() + Duration::from_secs(15), revert, token };
            }
            Ok(None) => self.say("Nada a aplicar: configure um monitor primeiro", false),
            Err(e) => {
                // o apply já devolveu as telas (ou avisou que não conseguiu); a configuração continua sendo a confirmada
                self.s.monitors = self.saved.monitors.clone();
                self.outputs = display::query().unwrap_or_default();
                self.say(format!("{e:#}"), false);
            }
        }
    }

    /// Devolve as telas ao estado real de antes SEM gravar nada (nada foi persistido antes de aplicar). Só a tela volta:
    /// as demais edições do rascunho continuam onde estavam.
    fn revert_display(&mut self, revert: Vec<MonitorCfg>, token: &str) {
        display::confirm_ok(token);
        let mut tmp = self.s.clone();
        tmp.monitors = revert;
        let applied = display::apply(&tmp, false);
        std::thread::sleep(Duration::from_millis(800));
        display::refresh_session(&self.s);
        self.s.monitors = self.saved.monitors.clone();
        self.outputs = display::query().unwrap_or_default();
        let mut problems: Vec<String> = vec![];
        if let Err(e) = applied {
            problems.push(format!("xrandr: {e:#}"));
        }
        // confere o resultado REAL, em vez de presumir que o xrandr obedeceu
        problems.extend(display::mismatches(&self.saved, &self.outputs));
        if problems.is_empty() {
            self.say("Configuração de tela revertida (as demais edições continuam no rascunho)", true);
        } else {
            self.say(format!("Reversão de tela incompleta: {}", problems.join("; ")), false);
        }
        self.finish_quit_after();
    }

    /// Terminou a confirmação de tela: se o `:wq` estava esperando, sai agora (só se não sobrou nada por salvar).
    fn finish_quit_after(&mut self) {
        if std::mem::take(&mut self.quit_after) && !self.dirty() && !matches!(self.status, Some((_, false))) && self.pending_reload.is_none() {
            self.quit = true;
        }
    }

    /// Chamado a cada ciclo do laço: expira a confirmação de tela. Devolve true se mudou algo.
    fn tick(&mut self) -> bool {
        // a Nori pega no sono depois de um tempo sem você mexer (e acorda no primeiro toque)
        let sleepy = self.last_input.elapsed() > Duration::from_secs(45);
        if sleepy != self.art.as_ref().is_some_and(|(f, _)| f == "nori-grande-sono.png") && self.art.is_some() {
            return true;
        }
        if let Mode::DisplayConfirm { deadline, .. } = &self.mode {
            if Instant::now() >= *deadline {
                if let Mode::DisplayConfirm { revert, token, .. } = std::mem::replace(&mut self.mode, Mode::Browse) {
                    self.revert_display(revert, &token);
                }
                return true;
            }
        }
        false
    }
    fn tab_len(&self) -> usize {
        if self.is_keys() {
            BINDS.len()
        } else if self.is_presets() {
            self.presets.len().max(1)
        } else if self.is_autostart() {
            self.s.autostart.len().max(1)
        } else if self.is_rules() {
            self.s.rules.len().max(1)
        } else if self.is_monitors() {
            self.mon_rows().len().max(1)
        } else {
            SECTIONS[self.tab].fields.len()
        }
    }
    fn field(&self) -> Option<&'static Field> {
        if self.is_list() { None } else { SECTIONS[self.tab].fields.get(self.sel[self.tab]) }
    }
    fn say(&mut self, msg: impl Into<String>, ok: bool) {
        self.status = Some((msg.into(), ok));
    }

    // ── salvar / aplicar ────────────────────────────────────────────────────
    /// `:w`, `s`: valida, planeja, confere se o settings.toml mudou por fora, faz backup, publica arquivo por arquivo e só então recarrega.
    /// O rascunho (`self.s`) e o wallpaper pendente só são dados como salvos depois da publicação.
    fn save_apply(&mut self) {
        self.save_with(false);
    }

    fn save_with(&mut self, force: bool) {
        // sem nada novo: só havia recarga pendente → repete APENAS a recarga (nada é regravado)
        if !self.dirty() {
            if let Some(p) = self.pending_reload.take() {
                let (rep, failures) = txn::retry_reload(&p, false);
                if failures.is_empty() {
                    self.say(format!("Recarga concluída{}", if rep.reloaded.is_empty() { String::new() } else { format!(": {}", rep.reloaded.join(", ")) }), true);
                } else {
                    self.say(format!("Recarga ainda pendente: {} (use :w para tentar de novo)", failures.join("; ")), false);
                    self.pending_reload = Some(p);
                }
                return;
            }
        }
        let prev_mon = self.saved.monitors.clone();
        let mon_changed = self.s.monitors != self.saved.monitors;
        // monitores só são persistidos DEPOIS da confirmação de tela: o :w grava o resto com os monitores antigos
        let mut draft = self.s.clone();
        if mon_changed {
            draft.monitors = prev_mon.clone();
        }
        let out = {
            let req = txn::CommitReq { draft: &draft, saved: &self.saved, base_text: self.base_text.as_deref(), wallpaper: self.pending_wall.as_deref(), reload: true, soft: false, force };
            txn::commit(&txn::RealIo, &req)
        };
        match out {
            txn::Outcome::Nothing => self.say("Nada a salvar: o disco já está igual ao rascunho", true),
            txn::Outcome::Applied { report, text } => {
                self.committed(text, prev_mon, mon_changed);
                let extra = if report.reloaded.is_empty() { "arquivos gerados (sem sessão bspwm ativa)".to_string() } else { format!("recarregado: {}", report.reloaded.join(", ")) };
                self.say(format!("Salvo e aplicado — paleta {} — {extra}", report.palette_name), true);
                self.after_monitors(mon_changed);
            }
            txn::Outcome::ReloadPending { report, failures, text, pending } => {
                self.committed(text, prev_mon, mon_changed);
                self.pending_reload = Some(pending);
                self.say(format!("Salvo, mas a recarga falhou: {} — a configuração está no disco; :w tenta só a recarga (já recarregado: {})", failures.join("; "), if report.reloaded.is_empty() { "nada".to_string() } else { report.reloaded.join(", ") }), false);
                self.after_monitors(mon_changed);
            }
            txn::Outcome::External { disk } => self.mode = Mode::External { disk },
            txn::Outcome::Failed(e) => {
                // o rascunho e o wallpaper pendente continuam como estavam: dá para tentar de novo
                self.say(format!("NÃO salvo — {e}"), false);
            }
        }
    }

    /// Edição externa: guarda o rascunho num arquivo, recarrega o settings.toml do disco e descarta o rascunho da memória.
    fn reload_from_disk(&mut self) {
        let dir = crate::backup::dir();
        let path = dir.join(format!("rascunho-{}.toml", crate::backup::now()));
        let text = self.s.to_toml_text().unwrap_or_default();
        let saved_copy = std::fs::create_dir_all(&dir).and_then(|_| std::fs::write(&path, &text)).and_then(|_| std::fs::read_to_string(&path));
        if saved_copy.as_deref().ok() != Some(text.as_str()) {
            self.say(format!("NÃO recarreguei: não consegui guardar o seu rascunho em {}", path.display()), false);
            return;
        }
        match Settings::load() {
            Ok(ns) => {
                self.base_text = std::fs::read_to_string(paths::settings_file()).ok();
                self.hist.clear(); // o rascunho antigo saiu de cena: desfazer não pode trazê-lo de volta por engano
                self.skip_hist = true;
                self.s = ns.clone();
                self.saved = ns;
                self.pending_wall = None;
                self.say(format!("Recarregado do disco. O seu rascunho ficou em {}", path.display()), true);
            }
            Err(e) => self.say(format!("O rascunho está em {}, mas o settings.toml do disco não carrega: {e:#}", path.display()), false),
        }
    }

    /// Atualiza o estado confirmado depois de uma publicação bem-sucedida.
    fn committed(&mut self, text: String, prev_mon: Vec<MonitorCfg>, mon_changed: bool) {
        self.saved = self.s.clone();
        if mon_changed {
            self.saved.monitors = prev_mon; // a tela só vira "confirmada" depois dos 15 s de confirmação
        }
        self.base_text = Some(text);
        self.pending_wall = None;
        let (a, sw, pal) = load_palette();
        self.accent = a;
        self.swatches = sw;
        self.pal = pal;
    }

    fn after_monitors(&mut self, mon_changed: bool) {
        if mon_changed {
            let prev = self.saved.monitors.clone();
            self.apply_display(prev);
        }
    }

    /// Sai depois de salvar: espera a confirmação de tela (15 s) e só sai se tudo foi salvo.
    fn quit_if_saved(&mut self) {
        match self.mode {
            Mode::DisplayConfirm { .. } => self.quit_after = true,
            Mode::External { .. } => {}
            _ => {
                if !self.dirty() && !matches!(self.status, Some((_, false))) && self.pending_reload.is_none() {
                    self.quit = true;
                }
            }
        }
    }

    /// Grava SÓ a mudança de monitores (presets m/e/x/i e `a`), sem levar junto as outras edições do rascunho.
    fn commit_monitors_only(&mut self) -> bool {
        let mut mono = self.saved.clone();
        mono.monitors = self.s.monitors.clone();
        let out = {
            let req = txn::CommitReq { draft: &mono, saved: &self.saved, base_text: self.base_text.as_deref(), wallpaper: None, reload: false, soft: false, force: false };
            txn::commit(&txn::RealIo, &req)
        };
        match out {
            txn::Outcome::Nothing => true,
            txn::Outcome::Applied { text, .. } | txn::Outcome::ReloadPending { text, .. } => {
                self.base_text = Some(text);
                true
            }
            txn::Outcome::External { disk } => {
                self.mode = Mode::External { disk };
                false
            }
            txn::Outcome::Failed(e) => {
                self.say(format!("NÃO salvo — {e}"), false);
                false
            }
        }
    }

    // ── edição ──────────────────────────────────────────────────────────────
    fn set(&mut self, path: &str, val: &str) {
        if let Err(e) = self.s.set(path, val) {
            self.say(format!("{e:#}"), false);
        }
    }

    fn adjust(&mut self, dir: i32) {
        let Some(f) = self.field() else { return };
        let cur = self.s.get(f.path).unwrap_or_default();
        match f.kind {
            Kind::Bool => self.set(f.path, if cur == "true" { "false" } else { "true" }),
            Kind::Int { min, max, step } => {
                let v: i64 = cur.parse().unwrap_or(min as i64);
                let n = (v + dir as i64 * step as i64).clamp(min as i64, max as i64);
                self.set(f.path, &n.to_string());
            }
            Kind::Choice(list) => {
                let i = list.iter().position(|x| *x == cur).unwrap_or(0) as i32;
                let n = (i + dir).rem_euclid(list.len() as i32) as usize;
                self.set(f.path, list[n]);
            }
            _ => {}
        }
    }

    fn reset(&mut self) {
        if self.is_presets() || self.is_autostart() || self.is_rules() || self.is_monitors() {
            return;
        }
        if self.is_keys() {
            let id = BINDS[self.sel[self.tab]].id;
            self.s.keybinds.remove(id);
            self.say("Atalho restaurado ao padrão", true);
        } else if let Some(f) = self.field() {
            if !f.path.is_empty() {
                if let Some(d) = Settings::default().get(f.path) {
                    self.set(f.path, &d);
                }
            }
        }
    }

    fn activate(&mut self) {
        if self.is_monitors() {
            let rows = self.mon_rows();
            if let Some(name) = rows.get(self.sel[self.tab]).cloned() {
                let items = ["Resolução…", "Escala…", "Rotação…", "Posição…", "Definir como primário", "Ligar/Desligar", "Remover configuração"].iter().map(|x| x.to_string()).collect();
                self.mode = Mode::Pick { target: Target::MonAction(name.clone()), title: format!("Monitor {name}"), items, filter: String::new(), idx: 0, current: String::new() };
            } else {
                self.redetect();
            }
            return;
        }
        if self.is_autostart() || self.is_rules() {
            let i = self.sel[self.tab];
            if self.is_autostart() {
                match self.s.autostart.get(i) {
                    Some(e) => self.mode = Mode::Text { path: format!("auto:edit:{i}"), title: "Comando".into(), buf: e.cmd.clone() },
                    None => self.mode = Mode::Text { path: "auto:new".into(), title: "Novo comando de autostart".into(), buf: String::new() },
                }
            } else {
                match self.s.rules.get(i) {
                    Some(r) => self.mode = Mode::Text { path: format!("rule:edit:{i}"), title: "Regra: Classe | opacidade | estado | workspace".into(), buf: lists::fmt_rule(r) },
                    None => self.mode = Mode::Text { path: "rule:new".into(), title: "Regra: Classe | opacidade | estado | workspace".into(), buf: String::new() },
                }
            }
            return;
        }
        if self.is_presets() {
            if let Some(info) = self.presets.get(self.sel[self.tab]).cloned() {
                match presets::applied(&self.s, &info) {
                    Ok(mut ns) => {
                        if info.full && !ns.wallpaper.is_empty() {
                            self.pending_wall = Some(std::mem::take(&mut ns.wallpaper));
                        }
                        self.s = ns;
                        self.refresh_accent();
                        let nota = if info.full { "perfil completo: TODAS as configurações foram substituídas" } else { "atalhos, apps, autostart e regras não mudam" };
                        self.say(format!("'{}' carregado — revise e salve com 's' ({nota})", info.label()), true);
                    }
                    Err(e) => self.say(format!("{e:#}"), false),
                }
            }
            return;
        }
        if self.is_keys() {
            self.start_capture();
            return;
        }
        let Some(f) = self.field() else { return };
        let cur = self.s.get(f.path).unwrap_or_default();
        match f.kind {
            Kind::Bool => self.adjust(1),
            Kind::Int { .. } | Kind::Text | Kind::Time | Kind::Bezier => {
                self.mode = Mode::Text { path: f.path.into(), title: f.label.into(), buf: cur };
            }
            Kind::NightPreview => {
                night::preview_detached(&self.s);
                self.say("Mostrando o filtro por 6 segundos (com os valores atuais, mesmo sem salvar)…", true);
            }
            Kind::ClipStats => {}
            Kind::AddSound => self.mode = Mode::Text { path: "sound:add".into(), title: "Caminho do arquivo de som (.wav .ogg .mp3 .flac)".into(), buf: String::new() },
            Kind::ClipClear => self.mode = Mode::ConfirmClip,
            Kind::InstallFonts => match fonts::install(None) {
                Ok((c, k)) => self.say(format!("Fontes: {c} instalada(s), {k} já existiam — aparecem nos seletores"), true),
                Err(e) => self.say(format!("{e:#}"), false),
            },
            Kind::Wallpaper => {
                let dir = paths::expand(&self.s.theme.wallpaper_dir);
                let items = list_images(&dir);
                if items.is_empty() {
                    self.say(format!("Nenhuma imagem em {}", dir.display()), false);
                } else {
                    self.mode = Mode::Pick { target: Target::Wallpaper, title: "Wallpaper".into(), items, filter: String::new(), idx: 0, current: String::new() };
                }
            }
            kind => {
                let items = schema::options(kind);
                let idx = items.iter().position(|i| *i == cur).unwrap_or(0);
                self.mode = Mode::Pick { target: Target::Path(f.path.into()), title: f.label.into(), items, filter: String::new(), idx, current: cur };
            }
        }
    }

    /// Toca o som associado ao campo selecionado (botão ▶ / Espaço), mesmo com os sons desligados: é uma prévia.
    fn play_current_sound(&mut self) {
        let Some(f) = self.field() else { return };
        let name = self.s.get(f.path).unwrap_or_default();
        sound::ensure_builtin();
        if name.trim().is_empty() {
            self.say("Este evento está sem som (desligado): Enter escolhe um", false);
        } else if sound::resolve(&name).is_none() {
            self.say(format!("Som '{name}' não encontrado (foi apagado? Enter escolhe outro)"), false);
        } else {
            sound::preview(&name, self.s.sounds.volume);
            self.say(format!("▶ {name}"), true);
        }
    }

    fn commit_list_edit(&mut self, path: &str, text: &str) {
        let parts: Vec<&str> = path.split(':').collect();
        let idx = parts.get(2).and_then(|x| x.parse::<usize>().ok());
        if parts[0] == "auto" {
            if text.is_empty() {
                self.say("Comando vazio", false);
                return;
            }
            match idx {
                Some(i) if i < self.s.autostart.len() => self.s.autostart[i].cmd = text.to_string(),
                _ => {
                    self.s.autostart.push(AutoEntry { cmd: text.to_string(), enabled: true });
                    self.sel[self.tab] = self.s.autostart.len() - 1;
                }
            }
            self.say("Autostart atualizado (salve com 's')", true);
        } else {
            match lists::parse_rule(text) {
                Ok(r) => {
                    match idx {
                        Some(i) if i < self.s.rules.len() => self.s.rules[i] = r,
                        _ => {
                            self.s.rules.push(r);
                            self.sel[self.tab] = self.s.rules.len() - 1;
                        }
                    }
                    self.say("Regra atualizada (salve com 's')", true);
                }
                Err(e) => self.say(format!("{e:#}"), false),
            }
        }
    }

    /// Índices de BINDS que casam com o texto (descrição, grupo ou combinação atual), até 12.
    fn find_binds(&self, q: &str) -> Vec<usize> {
        keybinds::search(&self.s, q)
    }

    fn start_capture(&mut self) {
        let b = &BINDS[self.sel[self.tab]];
        let key = keybinds::key_of(&self.s, b).to_string();
        let mut mods = [false; 4];
        let parts: Vec<&str> = key.split('+').map(str::trim).collect();
        for p in &parts {
            if let Some(i) = MODS.iter().position(|m| m.eq_ignore_ascii_case(p)) {
                mods[i] = true;
            }
        }
        let pattern = keybinds::is_pattern(b);
        let suffix = parts.last().map(|s| s.to_string()).unwrap_or_default();
        self.mode = Mode::Capture(Capture { id: b.id, mods, pattern, suffix });
    }

    /// Valida (a MESMA validação do diálogo, da digitação manual e da persistência) e aplica. Devolve `false` e explica se recusou; o valor
    /// anterior fica intacto. Se a combinação colide com outra ação, abre o diálogo de escolha em vez de aplicar.
    fn set_keybind(&mut self, id: &'static str, combo: String) -> bool {
        let Some(b) = BINDS.iter().find(|b| b.id == id) else { return false };
        let combo = combo.trim().to_string();
        if let Err(e) = keybinds::validate_combo(&combo) {
            self.say(format!("Atalho recusado: {e}. O valor anterior foi mantido."), false);
            return false;
        }
        if keybinds::is_pattern(b) != combo.contains('{') {
            self.say(format!("Atalho recusado: «{}» usa um padrão {{a,b}}; mantenha as chaves e mude só os modificadores. O valor anterior foi mantido.", b.desc), false);
            return false;
        }
        let mut t = self.s.clone();
        keybinds::set_override(&mut t, b, &combo);
        let conflicts = keybinds::conflicts_detail(&t, id);
        if !conflicts.is_empty() {
            self.mode = Mode::KeyConflict { id, combo, conflicts };
            return false;
        }
        keybinds::set_override(&mut self.s, b, &combo);
        if keybinds::unanalyzable(&self.s).contains(&id) {
            self.say("Atalho alterado — sintaxe avançada: o Nori não analisa colisões nela (salve com 's' para aplicar)", true);
        } else {
            self.say("Atalho alterado (salve com 's' para aplicar)", true);
        }
        true
    }

    // ── teclado ─────────────────────────────────────────────────────────────
    /// Toda tecla passa por aqui: se ela mudou o rascunho (ou o wallpaper pendente), vira UMA entrada do histórico.
    /// Navegar, rolar, pré-visualizar e cancelar não mudam nada e portanto não criam entrada.
    fn on_key(&mut self, k: KeyEvent) {
        let before = (self.s.clone(), self.pending_wall.clone());
        self.on_key_inner(k);
        self.record_history(before);
    }

    fn on_mouse(&mut self, m: MouseEvent) {
        let before = (self.s.clone(), self.pending_wall.clone());
        self.on_mouse_inner(m);
        self.record_history(before);
    }

    fn record_history(&mut self, before: (Settings, Option<String>)) {
        if !std::mem::take(&mut self.skip_hist) && (self.s != before.0 || self.pending_wall != before.1) {
            let ch = edits::diff(&before.0, &self.s);
            let mut label = edits::label(&ch);
            if self.pending_wall != before.1 {
                label = if ch.is_empty() { "wallpaper pendente".into() } else { format!("{label} + wallpaper") };
            }
            let after = edits::Snap { s: self.s.clone(), wall: self.pending_wall.clone() };
            self.hist.push(edits::Entry { label, before: edits::Snap { s: before.0, wall: before.1 }, after });
        }
        self.refresh_changes();
    }

    fn refresh_changes(&mut self) {
        self.changes = edits::diff(&self.saved, &self.s).len() + usize::from(self.pending_wall.is_some());
    }

    fn undo(&mut self) {
        match self.hist.undo() {
            Some((snap, label)) => {
                self.s = snap.s;
                self.pending_wall = snap.wall;
                self.skip_hist = true;
                self.say(format!("Desfeito: {label}  ({} para desfazer · Ctrl+R refaz)", self.hist.undo.len()), true);
            }
            None => self.say("Nada a desfazer", false),
        }
    }

    fn redo(&mut self) {
        match self.hist.redo() {
            Some((snap, label)) => {
                self.s = snap.s;
                self.pending_wall = snap.wall;
                self.skip_hist = true;
                self.say(format!("Refeito: {label}"), true);
            }
            None => self.say("Nada a refazer", false),
        }
    }

    /// `:diff`: monta a lista de mudanças e os arquivos que o salvamento tocaria (só leitura).
    fn open_diff(&mut self) {
        let items = edits::diff(&self.saved, &self.s);
        let mut files: Vec<String> = vec![];
        if !items.is_empty() || self.pending_wall.is_some() {
            if self.s.to_toml_text().ok().as_deref() != self.base_text.as_deref() {
                files.push(paths::settings_file().display().to_string());
            }
            match apply::plan(&self.s, self.pending_wall.as_deref()) {
                Ok(p) => {
                    for (path, content) in p.files.iter().chain(std::iter::once(&p.palette_json)) {
                        if std::fs::read_to_string(path).ok().as_deref() != Some(content.as_str()) {
                            files.push(path.display().to_string());
                        }
                    }
                }
                Err(e) => files.push(format!("(não consegui calcular os arquivos gerados: {e:#})")),
            }
        }
        if items.is_empty() && self.pending_wall.is_none() {
            self.say("Sem alterações em relação ao último salvamento", true);
        } else {
            self.mode = Mode::Diff { items, files, sel: 0 };
        }
    }

    fn on_key_inner(&mut self, k: KeyEvent) {
        self.last_input = Instant::now();
        if k.modifiers.contains(KeyModifiers::CONTROL) && k.code == KeyCode::Char('c') {
            self.request_quit();
            return;
        }
        let mode = std::mem::replace(&mut self.mode, Mode::Browse);
        match mode {
            Mode::Browse => self.key_browse(k),
            Mode::Cmd { mut buf } => match k.code {
                KeyCode::Esc => {}
                KeyCode::Enter => self.run_cmd(&buf),
                KeyCode::Backspace => {
                    if buf.pop().is_some() {
                        self.mode = Mode::Cmd { buf };
                    }
                }
                KeyCode::Char(c) => {
                    buf.push(c);
                    self.mode = Mode::Cmd { buf };
                }
                _ => self.mode = Mode::Cmd { buf },
            },
            Mode::Search { mut buf, mut idx } => {
                let found = schema::search(&buf, 12);
                match k.code {
                    KeyCode::Esc => {}
                    KeyCode::Enter => {
                        if let Some(&(t, f)) = found.get(idx) {
                            self.tab = t;
                            self.sel[t] = f;
                        }
                    }
                    KeyCode::Up => {
                        idx = idx.saturating_sub(1);
                        self.mode = Mode::Search { buf, idx };
                    }
                    KeyCode::Down => {
                        idx = (idx + 1).min(found.len().saturating_sub(1));
                        self.mode = Mode::Search { buf, idx };
                    }
                    KeyCode::Backspace => {
                        buf.pop();
                        self.mode = Mode::Search { buf, idx: 0 };
                    }
                    KeyCode::Char(c) => {
                        buf.push(c);
                        self.mode = Mode::Search { buf, idx: 0 };
                    }
                    _ => self.mode = Mode::Search { buf, idx },
                }
            }
            Mode::KeyFind { mut buf, mut idx } => {
                let found = self.find_binds(&buf);
                match k.code {
                    KeyCode::Esc => {}
                    KeyCode::Enter => {
                        if let Some(&i) = found.get(idx) {
                            self.sel[self.tab] = i;
                        }
                    }
                    KeyCode::Up => {
                        idx = idx.saturating_sub(1);
                        self.mode = Mode::KeyFind { buf, idx };
                    }
                    KeyCode::Down => {
                        idx = (idx + 1).min(found.len().saturating_sub(1));
                        self.mode = Mode::KeyFind { buf, idx };
                    }
                    KeyCode::Backspace => {
                        buf.pop();
                        self.mode = Mode::KeyFind { buf, idx: 0 };
                    }
                    KeyCode::Char(c) => {
                        buf.push(c);
                        self.mode = Mode::KeyFind { buf, idx: 0 };
                    }
                    _ => self.mode = Mode::KeyFind { buf, idx },
                }
            }
            Mode::Text { path, title, mut buf } => match k.code {
                KeyCode::Esc => {}
                KeyCode::Enter => {
                    if path == "sound:add" {
                        match sound::add(buf.trim(), None) {
                            Ok(name) => self.say(format!("Som '{name}' adicionado: escolha-o nos eventos (Enter num evento → lista)"), true),
                            Err(e) => self.say(format!("{e:#}"), false),
                        }
                    } else if path.starts_with("auto:") || path.starts_with("rule:") {
                        self.commit_list_edit(&path, buf.trim());
                    } else if matches!(schema::find(&path).map(|f| f.kind), Some(Kind::Bezier)) {
                        match motion::parse_bezier(buf.trim()) {
                            Some(_) => self.set(&path, &buf.trim().to_string()),
                            None => self.say("Curva inválida: use 4 números x1,y1,x2,y2 com x1 e x2 entre 0 e 1 (ex.: 0.34,1.56,0.64,1)", false),
                        }
                    } else if matches!(schema::find(&path).map(|f| f.kind), Some(Kind::Time)) {
                        match night::validate_time(buf.trim()) {
                            Ok(()) => self.set(&path, &buf.trim().to_string()),
                            Err(e) => self.say(format!("{e:#}"), false),
                        }
                    } else if path == "preset:new" || path == "preset:new_full" {
                        let name = buf.trim().to_string();
                        let full = path == "preset:new_full";
                        match presets::save(&self.s, &name, full) {
                            Ok(()) => {
                                self.reload_presets();
                                let oque = if full { "Todas as configurações salvas como perfil" } else { "Visual atual salvo como preset" };
                                self.say(format!("{oque} '{name}'"), true);
                            }
                            Err(e) => self.say(format!("{e:#}"), false),
                        }
                    } else if let Some(id) = path.strip_prefix("keybinds.") {
                        if let Some(b) = BINDS.iter().find(|b| b.id == id) {
                            self.set_keybind(b.id, buf.trim().to_string());
                        }
                    } else {
                        self.set(&path, buf.trim());
                    }
                }
                KeyCode::Backspace => {
                    buf.pop();
                    self.mode = Mode::Text { path, title, buf };
                }
                KeyCode::Char(c) => {
                    buf.push(c);
                    self.mode = Mode::Text { path, title, buf };
                }
                _ => self.mode = Mode::Text { path, title, buf },
            },
            Mode::Pick { target, title, items, mut filter, mut idx, current } => {
                let n = filtered(&items, &filter).len();
                let was = idx;
                match k.code {
                    KeyCode::Esc => return,
                    // seletor de sons: Tab toca o destacado (o mesmo que o botão ▶ Tocar)
                    KeyCode::Tab if matches!(&target, Target::Path(p) if matches!(schema::find(p).map(|f| f.kind), Some(Kind::Sound))) => {
                        if let Some(name) = filtered(&items, &filter).get(idx) {
                            sound::preview(name, self.s.sounds.volume);
                        }
                    }
                    KeyCode::Up => idx = idx.saturating_sub(1),
                    KeyCode::Down => idx = (idx + 1).min(n.saturating_sub(1)),
                    KeyCode::PageUp => idx = idx.saturating_sub(10),
                    KeyCode::PageDown => idx = (idx + 10).min(n.saturating_sub(1)),
                    KeyCode::Backspace => {
                        filter.pop();
                        idx = 0;
                    }
                    KeyCode::Char(c) => {
                        filter.push(c);
                        idx = 0;
                    }
                    KeyCode::Enter => {
                        let f = filtered(&items, &filter);
                        let chosen = f.get(idx).map(|s| s.to_string()).or_else(|| (!filter.is_empty()).then(|| filter.clone()));
                        if let Some(c) = chosen {
                            self.pick_done(&target, &c);
                        }
                        return;
                    }
                    _ => {}
                }
                // seletor de sons: ouve o item destacado ao navegar (e o primeiro da lista filtrada ao digitar)
                if let Target::Path(p) = &target {
                    if matches!(schema::find(p).map(|f| f.kind), Some(Kind::Sound)) && (idx != was || matches!(k.code, KeyCode::Char(_) | KeyCode::Backspace)) {
                        if let Some(name) = filtered(&items, &filter).get(idx) {
                            sound::preview(name, self.s.sounds.volume);
                        }
                    }
                }
                self.mode = Mode::Pick { target, title, items, filter, idx, current };
            }
            Mode::Capture(c) => self.key_capture(c, k),
            Mode::ConfirmClip => match k.code {
                KeyCode::Char('s') | KeyCode::Char('S') | KeyCode::Enter => match clip::clear() {
                    Ok(n) => self.say(format!("{n} item(ns) do histórico apagado(s)"), true),
                    Err(e) => self.say(format!("{e:#}"), false),
                },
                _ => {}
            },
            Mode::DisplayConfirm { deadline, revert, token } => match k.code {
                KeyCode::Char('s') | KeyCode::Char('S') | KeyCode::Char('y') | KeyCode::Enter => {
                    if self.s.monitors == self.saved.monitors {
                        display::confirm_ok(&token);
                        self.say("Configuração de tela mantida", true);
                    } else if self.commit_monitors_only() {
                        display::confirm_ok(&token);
                        self.saved.monitors = self.s.monitors.clone();
                        self.say("Configuração de tela mantida", true);
                    } else {
                        // não deu para gravar: a tela volta ao estado anterior
                        let erro = self.status.as_ref().map(|(m, _)| m.clone()).unwrap_or_default();
                        self.revert_display(revert, &token);
                        if !self.status.as_ref().map(|(_, ok)| *ok).unwrap_or(false) {
                            self.say(format!("A configuração de tela NÃO foi gravada e as telas voltaram ao estado anterior: {erro}"), false);
                        }
                    }
                    self.finish_quit_after();
                }
                KeyCode::Char('n') | KeyCode::Char('N') | KeyCode::Esc => self.revert_display(revert, &token),
                _ => self.mode = Mode::DisplayConfirm { deadline, revert, token },
            },

            Mode::Diff { mut items, files, mut sel } => {
                match k.code {
                    KeyCode::Esc | KeyCode::Char('q') => return,
                    KeyCode::Down | KeyCode::Char('j') => sel = (sel + 1).min(items.len().saturating_sub(1)),
                    KeyCode::Up | KeyCode::Char('k') => sel = sel.saturating_sub(1),
                    KeyCode::Enter | KeyCode::Char('x') | KeyCode::Char('u') => {
                        if let Some(c) = items.get(sel).cloned() {
                            match c.revert(&mut self.s) {
                                Ok(()) => self.say(format!("Revertido: {}", c.path), true),
                                Err(e) => self.say(format!("Não consegui reverter {}: {e:#}", c.path), false),
                            }
                            items = edits::diff(&self.saved, &self.s);
                            sel = sel.min(items.len().saturating_sub(1));
                            if items.is_empty() {
                                return;
                            }
                        }
                    }
                    _ => {}
                }
                self.mode = Mode::Diff { items, files, sel };
            }
            Mode::ConfirmDefaults { tab } => {
                if matches!(k.code, KeyCode::Char('s') | KeyCode::Char('S')) {
                    let d = Settings::default();
                    if tab < SECTIONS.len() {
                        let nome = SECTIONS[tab].name;
                        for f in SECTIONS[tab].fields {
                            if f.path.is_empty() {
                                continue;
                            }
                            if let Some(v) = d.get(f.path) {
                                if self.s.get(f.path).as_deref() != Some(v.as_str()) {
                                    let _ = self.s.set(f.path, &v);
                                }
                            }
                        }
                        self.say(format!("Seção «{nome}» voltou ao padrão (rascunho; u desfaz, :w confirma)"), true);
                    } else {
                        self.s.keybinds.clear();
                        self.say("Todos os atalhos voltaram ao padrão (rascunho; u desfaz, :w confirma)", true);
                    }
                } else {
                    self.say("Restauração cancelada: nada mudou", true);
                }
            }
            Mode::KeyConflict { id, combo, conflicts } => match k.code {
                KeyCode::Char('o') | KeyCode::Char('O') => self.start_capture(),
                KeyCode::Char('t') | KeyCode::Char('T') => {
                    let other = conflicts[0].id;
                    let same = BINDS.iter().find(|b| b.id == other).is_some_and(|b| keybinds::normalize(keybinds::key_of(&self.s, b)) == keybinds::normalize(&combo));
                    if conflicts.len() != 1 || !same {
                        self.say("Só dá para trocar quando UMA outra ação usa exatamente essa combinação", false);
                        self.mode = Mode::KeyConflict { id, combo, conflicts };
                    } else {
                        match keybinds::swap(&mut self.s, id, other) {
                            Ok(()) => self.say("Combinações trocadas entre as duas ações (salve com 's' para aplicar)", true),
                            Err(e) => {
                                self.say(format!("Troca recusada: {e}"), false);
                                self.mode = Mode::KeyConflict { id, combo, conflicts };
                            }
                        }
                    }
                }
                KeyCode::Char('c') | KeyCode::Char('C') | KeyCode::Esc => {
                    let cur = BINDS.iter().find(|b| b.id == id).map(|b| keybinds::key_of(&self.s, b).to_string()).unwrap_or_default();
                    self.say(format!("Mudança cancelada: o atalho continua {cur}"), true);
                }
                _ => self.mode = Mode::KeyConflict { id, combo, conflicts },
            },
            Mode::External { disk } => match k.code {
                KeyCode::Char('r') | KeyCode::Char('R') => self.reload_from_disk(),
                KeyCode::Char('d') | KeyCode::Char('D') => {
                    let mine = self.s.to_toml_text().unwrap_or_default();
                    let lines = line_diff(&disk, &mine);
                    self.mode = Mode::Info { title: "settings.toml: disco (-) × seu rascunho (+)".into(), lines, top: 0 };
                }
                KeyCode::Char('s') | KeyCode::Char('S') => self.save_with(true),
                KeyCode::Esc => self.say("Salvamento cancelado: nada foi gravado (o rascunho continua aqui)", true),
                _ => self.mode = Mode::External { disk },
            },
            Mode::Info { title, lines, mut top } => {
                let max = lines.len().saturating_sub(1);
                match k.code {
                    KeyCode::Esc | KeyCode::Char('q') => return,
                    KeyCode::Down | KeyCode::Char('j') => top = (top + 1).min(max),
                    KeyCode::Up | KeyCode::Char('k') => top = top.saturating_sub(1),
                    KeyCode::PageDown | KeyCode::Char(' ') => top = (top + 15).min(max),
                    KeyCode::PageUp => top = top.saturating_sub(15),
                    KeyCode::Home | KeyCode::Char('g') => top = 0,
                    KeyCode::End | KeyCode::Char('G') => top = max,
                    _ => {}
                }
                self.mode = Mode::Info { title, lines, top };
            }
            Mode::ConfirmQuit => match k.code {
                KeyCode::Char('s') | KeyCode::Char('S') => {
                    self.save_apply();
                    self.quit_if_saved();
                }
                KeyCode::Char('d') | KeyCode::Char('D') => self.quit = true,
                _ => {}
            },
        }
    }

    fn pick_done(&mut self, target: &Target, chosen: &str) {
        match target {
            Target::MonAction(name) => {
                let name = name.clone();
                let out = self.outputs.iter().find(|o| o.name == name).cloned();
                let others: Vec<String> = display::connected(&self.outputs).iter().filter(|o| o.name != name).map(|o| o.name.clone()).collect();
                let open = |this: &mut Self, field: &'static str, title: &str, items: Vec<String>| {
                    this.mode = Mode::Pick { target: Target::MonField(name.clone(), field), title: title.to_string(), items, filter: String::new(), idx: 0, current: String::new() };
                };
                match chosen {
                    "Resolução…" => {
                        let mut items = vec!["auto (nativo)".to_string()];
                        if let Some(o) = &out {
                            for m in &o.modes {
                                let rates: Vec<String> = m.rates.iter().take(3).map(|r| format!("{r:.0}")).collect();
                                items.push(format!("{}x{}  ({} Hz){}", m.w, m.h, rates.join("/"), if m.preferred { "  ← nativo" } else { "" }));
                            }
                        }
                        open(self, "mode", &format!("Resolução — {name}"), items);
                    }
                    "Escala…" => open(self, "scale", &format!("Escala (zoom da interface) — {name}"), ["100%  (normal)", "110%", "125%", "133%", "150%", "175%", "200%", "250%", "300%", "75%  (mais espaço)", "50%"].iter().map(|x| x.to_string()).collect()),
                    "Rotação…" => open(self, "rotate", &format!("Rotação — {name}"), ["normal", "left", "right", "inverted"].iter().map(|x| x.to_string()).collect()),
                    "Posição…" => {
                        let mut items = vec!["automático (à direita do anterior)".to_string()];
                        for o in &others {
                            items.push(format!("à direita de {o}"));
                            items.push(format!("à esquerda de {o}"));
                            items.push(format!("acima de {o}"));
                            items.push(format!("abaixo de {o}"));
                            items.push(format!("espelhar {o}"));
                        }
                        open(self, "position", &format!("Posição — {name}"), items);
                    }
                    "Definir como primário" => {
                        self.set_mon(&name, |c| c.primary = true);
                        for m in self.s.monitors.iter_mut().filter(|m| m.name != name) {
                            m.primary = false;
                        }
                        self.say(format!("{name} será o principal (salve com 's' para aplicar)"), true);
                    }
                    "Ligar/Desligar" => {
                        self.set_mon(&name, |c| c.enabled = !c.enabled);
                        self.say("Alterado (salve com 's' para aplicar)", true);
                    }
                    _ => {
                        self.s.monitors.retain(|m| m.name != name);
                        self.say("Configuração removida (a tela volta ao automático)", true);
                    }
                }
            }
            Target::MonField(name, field) => {
                let name = name.clone();
                let val = chosen.to_string();
                match *field {
                    "mode" => {
                        let m = if val.starts_with("auto") { "auto".to_string() } else { val.split_whitespace().next().unwrap_or("auto").to_string() };
                        self.set_mon(&name, |c| c.mode = m);
                    }
                    "scale" => {
                        let n: u32 = val.chars().take_while(|c| c.is_ascii_digit()).collect::<String>().parse().unwrap_or(100);
                        self.set_mon(&name, |c| c.scale = n);
                    }
                    "rotate" => self.set_mon(&name, |c| c.rotate = val),
                    _ => {
                        let pos = if val.starts_with("automático") {
                            "auto".to_string()
                        } else if let Some(o) = val.strip_prefix("à direita de ") {
                            format!("right-of:{o}")
                        } else if let Some(o) = val.strip_prefix("à esquerda de ") {
                            format!("left-of:{o}")
                        } else if let Some(o) = val.strip_prefix("acima de ") {
                            format!("above:{o}")
                        } else if let Some(o) = val.strip_prefix("abaixo de ") {
                            format!("below:{o}")
                        } else if let Some(o) = val.strip_prefix("espelhar ") {
                            format!("same-as:{o}")
                        } else {
                            val
                        };
                        self.set_mon(&name, |c| c.position = pos);
                    }
                }
                self.say("Alterado — veja o diagrama; salve com 's' para aplicar (pede confirmação)", true);
            }
            Target::Tab => {
                if let Some(i) = (0..schema::tab_count()).find(|i| format!("{:>2}  {}", i + 1, schema::tab_name(*i)) == chosen) {
                    self.goto_tab(i);
                }
            }
            Target::Path(p) if matches!(schema::find(p).map(|f| f.kind), Some(Kind::Icon(_))) => {
                // "(do pacote)" volta ao pacote; "<glifo>  nome" usa o glifo; texto digitado vale como está
                let v = if chosen.starts_with("(do pacote)") { String::new() } else { chosen.split("  ").next().unwrap_or("").to_string() };
                self.set(p, &v);
            }
            Target::Path(p) if matches!(schema::find(p).map(|f| f.kind), Some(Kind::Sound)) => {
                let v = if chosen == sound::OFF_LABEL { "" } else { chosen };
                self.set(p, v);
            }
            Target::Path(p) => self.set(p, chosen),
            Target::Wallpaper => {
                let dir = paths::expand(&self.s.theme.wallpaper_dir);
                let file = dir.join(chosen);
                let r = apply::set_wallpaper(&file.display().to_string()).and_then(|_| apply::run(&self.s, true));
                match r {
                    Ok(rep) => {
                        let (a, sw, pal) = load_palette();
                        self.accent = a;
                        self.swatches = sw;
                        self.pal = pal;
                        self.say(format!("Wallpaper aplicado — paleta {}", rep.palette_name), true);
                    }
                    Err(e) => self.say(format!("Erro: {e:#}"), false),
                }
            }
        }
    }

    fn key_capture(&mut self, mut c: Capture, k: KeyEvent) {
        // Um passo só: 1-4 ligam/desligam Super/Ctrl/Alt/Shift; a primeira tecla “normal” fecha o atalho.
        // Ctrl/Alt/Shift que o terminal informar junto com a tecla também entram.
        match k.code {
            KeyCode::Esc => return,
            KeyCode::Char('e') if k.modifiers.contains(KeyModifiers::CONTROL) => {
                let cur = BINDS.iter().find(|b| b.id == c.id).map(|b| keybinds::key_of(&self.s, b).to_string()).unwrap_or_default();
                self.mode = Mode::Text { path: format!("keybinds.{}", c.id), title: "Atalho (sintaxe sxhkd)".into(), buf: cur };
                return;
            }
            KeyCode::Char(d @ '1'..='4') if k.modifiers.is_empty() => c.mods[d as usize - '1' as usize] ^= true,
            KeyCode::Backspace if c.mods.iter().any(|m| *m) => c.mods = [false; 4],
            code => {
                if c.pattern {
                    // atalhos do tipo Super+{1-9}: só os modificadores mudam
                    if code == KeyCode::Enter {
                        if c.mods.iter().all(|m| !m) {
                            self.say("Esse atalho precisa de pelo menos um modificador", false);
                        } else {
                            let combo = combine(&c.mods, &c.suffix);
                            if self.set_keybind(c.id, combo) || matches!(self.mode, Mode::KeyConflict { .. }) {
                                return;
                            }
                        }
                    }
                } else if let Some(sym) = keysym(code) {
                    let mut mods = c.mods;
                    if k.modifiers.contains(KeyModifiers::CONTROL) {
                        mods[1] = true;
                    }
                    if k.modifiers.contains(KeyModifiers::ALT) {
                        mods[2] = true;
                    }
                    if k.modifiers.contains(KeyModifiers::SHIFT) || code == KeyCode::BackTab || matches!(code, KeyCode::Char(ch) if ch.is_uppercase()) {
                        mods[3] = true;
                    }
                    // a validação única recusa (e explica) letra solta; conflito abre o diálogo
                    if self.set_keybind(c.id, combine(&mods, &sym)) || matches!(self.mode, Mode::KeyConflict { .. }) {
                        return;
                    }
                } else {
                    self.say("Tecla não reconhecida — use Ctrl+E para digitar a combinação", false);
                }
            }
        }
        self.mode = Mode::Capture(c);
    }

    fn goto_tab(&mut self, i: usize) {
        if i < schema::tab_count() {
            self.tab = i;
        }
    }

    /// Mouse: clique na barra lateral escolhe a seção; clique nos campos seleciona a linha, ◀ ▶ mudam o valor, o interruptor liga/desliga e
    /// um duplo clique edita; a roda rola a lista (sobre a lateral, troca de seção).
    fn on_mouse_inner(&mut self, m: MouseEvent) {
        self.last_input = Instant::now();
        if let (Mode::Pick { items, filter, idx, .. }, MouseEventKind::Down(MouseButton::Left)) = (&self.mode, m.kind) {
            let b = self.play_btn.get();
            if b.width > 0 && m.column >= b.x && m.column < b.x + b.width && m.row == b.y {
                if let Some(name) = filtered(items, filter).get(*idx) {
                    sound::preview(name, self.s.sounds.volume);
                }
            }
            return;
        }
        if !matches!(self.mode, Mode::Browse) {
            return;
        }
        let over_side = m.column < self.side_rect.x + self.side_rect.width;
        match m.kind {
            MouseEventKind::Down(MouseButton::Left) => {
                let r = self.side_list;
                if over_side {
                    if m.column >= r.x && m.column < r.x + r.width && m.row >= r.y && m.row < r.y + r.height {
                        if let Some(Some(t)) = self.side_rows.get((m.row - r.y) as usize) {
                            self.tab = *t;
                            self.focus_side = false;
                        }
                    }
                    return;
                }
                let a = self.main_area.get();
                if m.column < a.x || m.column >= a.x + a.width || m.row < a.y || m.row >= a.y + a.height {
                    return;
                }
                self.focus_side = false;
                if !self.main_direct.get() {
                    return;
                }
                let idx = self.main_state.borrow().offset() + (m.row - a.y) as usize;
                if idx >= self.tab_len() {
                    return;
                }
                let was = self.sel[self.tab] == idx;
                self.sel[self.tab] = idx;
                let double = self.last_click.is_some_and(|(t, i)| i == idx && t.elapsed() < Duration::from_millis(450));
                self.last_click = Some((Instant::now(), idx));
                // coluna do valor: depois do rótulo (1 + 34 caracteres)
                let vx = a.x + 35;
                let fld = if self.is_special_list() { None } else { self.field() };
                if let (Some(f), true) = (fld, m.column >= vx) {
                    let (txt, _) = self.value_text(f);
                    let w = txt.chars().count() as u16;
                    match f.kind {
                        Kind::Bool => self.adjust(1),
                        Kind::Sound => {
                            // ▶ (as duas primeiras colunas do valor) toca; o resto abre a lista no 2º clique
                            if m.column <= vx + 1 {
                                self.play_current_sound();
                            } else if double || was {
                                self.activate();
                            }
                        }
                        Kind::Int { .. } | Kind::Choice(_) => {
                            if m.column == vx {
                                self.adjust(-1);
                            } else if m.column + 1 >= vx + w.min(40) {
                                self.adjust(1);
                            } else if double {
                                self.activate();
                            }
                        }
                        _ => {
                            if double || was {
                                self.activate();
                            }
                        }
                    }
                } else if double {
                    self.activate();
                }
            }
            MouseEventKind::ScrollDown => {
                if over_side {
                    self.step_tab(1)
                } else {
                    self.focus_side = false;
                    self.move_rows(3)
                }
            }
            MouseEventKind::ScrollUp => {
                if over_side {
                    self.step_tab(-1)
                } else {
                    self.focus_side = false;
                    self.move_rows(-3)
                }
            }
            _ => {}
        }
    }

    fn request_quit(&mut self) {
        if self.dirty() { self.mode = Mode::ConfirmQuit } else { self.quit = true }
    }

    // ── navegação estilo vim ────────────────────────────────────────────────
    fn rows_len(&self) -> usize {
        if self.focus_side { schema::tab_count() } else { self.tab_len() }
    }

    fn cur_row(&self) -> usize {
        if self.focus_side { self.tab } else { self.sel[self.tab] }
    }

    fn goto_row(&mut self, r: usize) {
        let n = self.rows_len().max(1);
        let r = r.min(n - 1);
        if self.focus_side {
            self.tab = r;
        } else {
            self.sel[self.tab] = r;
        }
    }

    fn move_rows(&mut self, delta: i64) {
        let cur = self.cur_row() as i64;
        self.goto_row((cur + delta).clamp(0, self.rows_len().max(1) as i64 - 1) as usize);
    }

    fn step_tab(&mut self, dir: i64) {
        let n = schema::tab_count() as i64;
        self.tab = ((self.tab as i64 + dir).rem_euclid(n)) as usize;
    }

    /// Tecla no modo de navegação: prefixos numéricos, sequências (gg, gt, gT, dd), foco lateral/campos e a linha de comando; o resto vai para `key_browse_classic`.
    fn key_browse(&mut self, k: KeyEvent) {
        let ctrl = k.modifiers.contains(KeyModifiers::CONTROL);
        // segunda tecla de uma sequência
        if let Some(p) = self.pending.take() {
            if let KeyCode::Char(c) = k.code {
                let n = self.count.max(1);
                self.count = 0;
                match (p, c) {
                    ('g', 'g') => return self.goto_row(0),
                    ('g', 't') => return (0..n).for_each(|_| self.step_tab(1)),
                    ('g', 'T') => return (0..n).for_each(|_| self.step_tab(-1)),
                    ('g', 'l') => {
                        let items: Vec<String> = (0..schema::tab_count()).map(|i| format!("{:>2}  {}", i + 1, schema::tab_name(i))).collect();
                        self.mode = Mode::Pick { target: Target::Tab, title: "Ir para a seção".into(), items, filter: String::new(), idx: self.tab, current: String::new() };
                        return;
                    }
                    ('g', '/') => return self.mode = Mode::Search { buf: String::new(), idx: 0 },
                    ('d', 'd') => return self.key_browse_classic(KeyEvent::new(KeyCode::Char('d'), KeyModifiers::NONE)),
                    _ => {} // sequência desconhecida: cancela e trata a tecla normalmente
                }
            } else {
                self.count = 0;
            }
        }
        // prefixo numérico: 5j, 12G… (o 0 sozinho não conta)
        if let KeyCode::Char(c @ '0'..='9') = k.code {
            if !ctrl && !(c == '0' && self.count == 0) {
                self.count = (self.count * 10 + (c as usize - '0' as usize)).min(9999);
                return;
            }
        }
        let n = self.count.max(1);
        let had_count = self.count > 0;
        self.count = 0;
        let in_list_tab = self.is_autostart() || self.is_rules() || self.is_presets();
        match k.code {
            KeyCode::Char('g') if !ctrl => self.pending = Some('g'),
            KeyCode::Char('G') => self.goto_row(if had_count { n - 1 } else { usize::MAX / 2 }),
            KeyCode::Char('d') if ctrl => self.move_rows(10),
            KeyCode::Char('u') if ctrl => self.move_rows(-10),
            // desfazer/refazer só na navegação (nos campos de texto as letras são do texto); Ctrl+R vem ANTES de r (restaurar)
            KeyCode::Char('r') if ctrl => self.redo(),
            KeyCode::Char('u') if k.modifiers.is_empty() => self.undo(),
            KeyCode::Char('f') if ctrl => self.move_rows(20),
            KeyCode::Char('b') if ctrl => self.move_rows(-20),
            KeyCode::PageDown => self.move_rows(10),
            KeyCode::PageUp => self.move_rows(-10),
            KeyCode::Char('d') if in_list_tab && !ctrl => self.pending = Some('d'),
            KeyCode::Char('H') => (0..n).for_each(|_| self.step_tab(-1)),
            KeyCode::Char('L') => (0..n).for_each(|_| self.step_tab(1)),
            KeyCode::Char(':') => self.mode = Mode::Cmd { buf: String::new() },
            KeyCode::Esc => {
                if self.focus_side {
                    self.request_quit();
                } else {
                    self.focus_side = true; // volta para a barra lateral
                }
            }
            KeyCode::Backspace if !self.focus_side => self.focus_side = true,
            // foco na barra lateral: j/k percorrem as seções, l/Enter entram nos campos
            KeyCode::Char('j') | KeyCode::Down if self.focus_side => self.move_rows(n as i64),
            KeyCode::Char('k') | KeyCode::Up if self.focus_side => self.move_rows(-(n as i64)),
            KeyCode::Char('l') | KeyCode::Right | KeyCode::Enter if self.focus_side => self.focus_side = false,
            KeyCode::Char('h') | KeyCode::Left if self.focus_side => {}
            // foco nos campos: j/k movem (com contagem); h/l mudam o valor (com contagem)
            KeyCode::Char('j') | KeyCode::Down => self.move_rows(n as i64),
            KeyCode::Char('k') | KeyCode::Up => self.move_rows(-(n as i64)),
            KeyCode::Char('h') | KeyCode::Left | KeyCode::Char('-') if !self.is_special_list() => (0..n).for_each(|_| self.adjust(-1)),
            KeyCode::Char('l') | KeyCode::Right | KeyCode::Char('+') if !self.is_special_list() => (0..n).for_each(|_| self.adjust(1)),
            KeyCode::Home => self.goto_row(0),
            KeyCode::End => self.goto_row(usize::MAX / 2),
            _ => self.key_browse_classic(k),
        }
    }

    /// Abas cujo conteúdo não é uma lista de campos editáveis por valor.
    fn is_special_list(&self) -> bool {
        self.is_autostart() || self.is_rules() || self.is_presets() || self.is_monitors() || self.is_keys()
    }

    /// Executa um comando da linha `:` (w, q, q!, wq, set CAMINHO VALOR, get CAMINHO, tab NOME, N).
    fn run_cmd(&mut self, line: &str) {
        let line = line.trim();
        let (cmd, rest) = line.split_once(char::is_whitespace).map(|(a, b)| (a, b.trim())).unwrap_or((line, ""));
        match cmd {
            "" => {}
            "w" | "write" => self.save_apply(),
            "q" | "quit" => self.request_quit(),
            "q!" | "quit!" => self.quit = true,
            "wq" | "x" => {
                self.save_apply();
                self.quit_if_saved();
            }
            "set" => match rest.split_once(char::is_whitespace) {
                Some((path, val)) => self.set(path, val.trim()),
                None => self.say("uso: :set caminho valor   (ex.: :set bar.position top)", false),
            },
            "get" => match self.s.get(rest) {
                Some(v) => self.say(format!("{rest} = {v}"), true),
                None => self.say(format!("campo desconhecido: {rest}"), false),
            },
            "tab" | "t" => {
                let q = rest.to_lowercase();
                match (0..schema::tab_count()).find(|&i| schema::tab_name(i).to_lowercase().starts_with(&q) || schema::tab_name(i).to_lowercase().contains(&q)) {
                    Some(i) => {
                        self.tab = i;
                        self.focus_side = false;
                    }
                    None => self.say(format!("nenhuma seção com '{rest}'"), false),
                }
            }
            "diff" => self.open_diff(),
            "check" => {
                let r = edits::check(&self.s, &self.saved);
                let lines: Vec<String> = r.iter().map(|(l, m)| format!("{} {m}", match l { edits::Level::Error => "- ✘", edits::Level::Warn => "  !", edits::Level::Info => "  ✔" })).collect();
                let errs = r.iter().filter(|(l, _)| *l == edits::Level::Error).count();
                let warns = r.iter().filter(|(l, _)| *l == edits::Level::Warn).count();
                let mut all = vec![format!("  {errs} erro(s) · {warns} aviso(s) — nada foi gravado nem executado"), String::new()];
                all.extend(lines);
                self.mode = Mode::Info { title: ":check".into(), lines: all, top: 0 };
            }
            "history" => {
                let bks = crate::backup::list();
                if bks.is_empty() {
                    self.say("Ainda não há backups do settings.toml", false);
                } else if let Ok(n) = rest.parse::<usize>() {
                    match crate::backup::nth(n).and_then(|b| crate::backup::read(&b).map(|s| (b, s))) {
                        Ok((b, old)) => {
                            let mut lines = vec![format!("  Backup {n} ({}, há {}) → rascunho atual: o que mudaria ao carregá-lo", b.path.file_name().map(|f| f.to_string_lossy().to_string()).unwrap_or_default(), crate::backup::age(b.ts)), String::new()];
                            let d = edits::diff(&self.s, &old);
                            if d.is_empty() {
                                lines.push("  (idêntico ao rascunho)".into());
                            }
                            lines.extend(d.iter().map(|c| format!("  {}", c.line())));
                            lines.push(String::new());
                            lines.push(format!("  :restore {n} carrega no rascunho (só :w confirma)"));
                            self.mode = Mode::Info { title: format!(":history {n}"), lines, top: 0 };
                        }
                        Err(e) => self.say(format!("{e:#}"), false),
                    }
                } else {
                    let mut lines = vec!["  N   quando              alterações vs rascunho   (:history N compara · :restore N carrega)".to_string(), String::new()];
                    for (i, b) in bks.iter().enumerate() {
                        let d = crate::backup::read(b).map(|s| edits::diff(&self.s, &s).len().to_string()).unwrap_or_else(|_| "inválido".into());
                        lines.push(format!("  {:<3} há {:<16} {d}", i + 1, crate::backup::age(b.ts)));
                    }
                    self.mode = Mode::Info { title: ":history".into(), lines, top: 0 };
                }
            }
            "restore" => match rest.parse::<usize>() {
                Err(_) => self.say("uso: :restore N   (N = número em :history; 1 = o mais recente)", false),
                Ok(n) => match crate::backup::nth(n).and_then(|b| crate::backup::read(&b)) {
                    Err(e) => self.say(format!("{e:#}"), false),
                    Ok(old) => {
                        let before: std::collections::HashSet<String> = self.saved.validate().into_iter().collect();
                        let bad: Vec<String> = old.validate().into_iter().filter(|e| !before.contains(e)).collect();
                        if !bad.is_empty() {
                            self.say(format!("Backup {n} recusado (inválido): {}", bad.join("; ")), false);
                        } else {
                            self.s = old;
                            self.say(format!("Backup {n} carregado no RASCUNHO. Nada foi gravado: :w confirma, u desfaz."), true);
                        }
                    }
                },
            },
            "defaults" => {
                if self.tab < SECTIONS.len() || self.is_keys() {
                    self.mode = Mode::ConfirmDefaults { tab: self.tab };
                } else {
                    self.say("Esta aba não tem um padrão por seção (use as ações da própria aba)", false);
                }
            }
            "h" | "help" => self.say(":w salva+aplica · :q sai · :q! descarta · :wq · :diff · :check · :history · :restore N · :defaults · u desfaz · Ctrl+R refaz · :set chave valor · :tab nome", true),
            n if n.parse::<usize>().is_ok() => {
                let r = n.parse::<usize>().unwrap_or(1).max(1) - 1;
                self.goto_row(r);
            }
            o => self.say(format!("comando desconhecido: {o}  (:help lista os comandos)"), false),
        }
    }

    fn key_browse_classic(&mut self, k: KeyEvent) {
        let n = self.tab_len();
        match k.code {
            KeyCode::Char('q') | KeyCode::Esc => self.request_quit(),
            KeyCode::Tab | KeyCode::Char(']') => self.tab = (self.tab + 1) % schema::tab_count(),
            KeyCode::BackTab | KeyCode::Char('[') => self.tab = (self.tab + schema::tab_count() - 1) % schema::tab_count(),
            KeyCode::Char(c @ '1'..='9') => self.goto_tab(c as usize - '1' as usize),
            KeyCode::Char('0') => self.goto_tab(9),
            KeyCode::F(n @ 1..=12) => self.goto_tab(n as usize - 1),
            KeyCode::PageDown => self.tab = (self.tab + 1) % schema::tab_count(),
            KeyCode::PageUp => self.tab = (self.tab + schema::tab_count() - 1) % schema::tab_count(),
            KeyCode::Up | KeyCode::Char('k') => self.sel[self.tab] = self.sel[self.tab].saturating_sub(1),
            KeyCode::Down | KeyCode::Char('j') => self.sel[self.tab] = (self.sel[self.tab] + 1).min(n - 1),
            KeyCode::Home => self.sel[self.tab] = 0,
            KeyCode::End => self.sel[self.tab] = n - 1,
            KeyCode::Left | KeyCode::Char('h') | KeyCode::Char('-') => self.adjust(-1),
            KeyCode::Right | KeyCode::Char('l') | KeyCode::Char('+') => self.adjust(1),
            KeyCode::Char(' ') if self.is_autostart() => {
                let i = self.sel[self.tab];
                if let Some(e) = self.s.autostart.get_mut(i) {
                    e.enabled = !e.enabled;
                }
            }
            KeyCode::Char(' ') if matches!(self.field().map(|f| f.kind), Some(Kind::Sound)) => self.play_current_sound(),
            KeyCode::Char(' ') => {
                if matches!(self.field().map(|f| f.kind), Some(Kind::Bool)) { self.adjust(1) } else { self.activate() }
            }
            KeyCode::Enter => self.activate(),
            KeyCode::Char('r') if self.is_monitors() => self.redetect(),
            KeyCode::Char('m') | KeyCode::Char('e') | KeyCode::Char('x') | KeyCode::Char('i') if self.is_monitors() => {
                if self.outputs.is_empty() {
                    self.redetect();
                    return;
                }
                let cfgs = match k.code {
                    KeyCode::Char('m') => display::preset_mirror(&self.outputs),
                    KeyCode::Char('e') => display::preset_extend(&self.outputs),
                    KeyCode::Char('x') => display::preset_external(&self.outputs),
                    _ => display::preset_internal(&self.outputs),
                };
                if cfgs.is_empty() {
                    self.say("Nenhum monitor conectado", false);
                } else {
                    let prev = self.saved.monitors.clone();
                    self.s.monitors = cfgs;
                    // nada de gravar antes: `apply_display` aplica, confere e só o Enter da confirmação persiste
                    self.apply_display(prev);
                }
            }
            KeyCode::Char('a') if self.is_monitors() => {
                let prev = self.saved.monitors.clone();
                self.apply_display(prev);
            }
            KeyCode::Char('r') => self.reset(),
            KeyCode::Char('s') => self.save_apply(),
            KeyCode::Char('/') if self.is_keys() => self.mode = Mode::KeyFind { buf: String::new(), idx: 0 },
            KeyCode::Char('/') => self.mode = Mode::Search { buf: String::new(), idx: 0 },
            KeyCode::Char('g') => {
                let items: Vec<String> = (0..schema::tab_count()).map(|i| format!("{:>2}  {}", i + 1, schema::tab_name(i))).collect();
                self.mode = Mode::Pick { target: Target::Tab, title: "Ir para a seção".into(), items, filter: String::new(), idx: self.tab, current: String::new() };
            }
            KeyCode::Char('p') => self.show_prev = !self.show_prev,
            KeyCode::Char('n') | KeyCode::Char('a') if self.is_autostart() => self.mode = Mode::Text { path: "auto:new".into(), title: "Novo comando de autostart".into(), buf: String::new() },
            KeyCode::Char('n') | KeyCode::Char('a') if self.is_rules() => self.mode = Mode::Text { path: "rule:new".into(), title: "Regra: Classe | opacidade | estado | workspace".into(), buf: String::new() },
            KeyCode::Char('d') if self.is_autostart() || self.is_rules() => {
                let i = self.sel[self.tab];
                if self.is_autostart() && i < self.s.autostart.len() {
                    self.s.autostart.remove(i);
                } else if self.is_rules() && i < self.s.rules.len() {
                    self.s.rules.remove(i);
                }
                self.sel[self.tab] = i.min(self.tab_len().saturating_sub(1)).min(i);
                if self.sel[self.tab] >= self.tab_len() {
                    self.sel[self.tab] = 0;
                }
            }
            KeyCode::Char('n') if self.is_presets() => self.mode = Mode::Text { path: "preset:new".into(), title: "Nome do novo preset (só o visual)".into(), buf: String::new() },
            KeyCode::Char('N') if self.is_presets() => self.mode = Mode::Text { path: "preset:new_full".into(), title: "Nome do perfil completo (TODAS as configurações)".into(), buf: String::new() },
            KeyCode::Char('d') if self.is_presets() => {
                if let Some(info) = self.presets.get(self.sel[self.tab]).cloned() {
                    match presets::delete(&info) {
                        Ok(()) => {
                            self.reload_presets();
                            self.sel[self.tab] = self.sel[self.tab].min(self.presets.len().saturating_sub(1));
                            self.say(format!("'{}' apagado", info.label()), true);
                        }
                        Err(e) => self.say(format!("{e:#}"), false),
                    }
                }
            }
            _ => {}
        }
    }

    // ── desenho ─────────────────────────────────────────────────────────────
    fn draw(&mut self, f: &mut Frame) {
        let area = f.area();
        let [title, body, foot] = Layout::vertical([Constraint::Length(1), Constraint::Min(5), Constraint::Length(3)]).areas(area);
        let acc = Style::new().fg(self.accent);

        let dirty = if self.dirty() { Span::styled(format!("  ● {} alteração(ões) não salva(s)", self.changes.max(1)), Style::new().fg(Color::Yellow)) } else { Span::raw("") };
        let crumb = if self.tab < schema::tab_count() { format!("{} › {}", schema::GROUPS[schema::group_of(schema::tab_name(self.tab))].0, schema::tab_name(self.tab)) } else { String::new() };
        f.render_widget(Paragraph::new(Line::from(vec![Span::styled(" nori ", acc.add_modifier(Modifier::BOLD | Modifier::REVERSED)), Span::raw(format!(" configurador · {crumb}")), dirty])), title);

        let [side, main] = Layout::horizontal([Constraint::Length(30), Constraint::Min(30)]).areas(body);
        self.side_rect = side;
        // a Nori em cima (se houver altura), com o humor do momento
        let art_h: u16 = if side.height >= 38 { 12 } else { 0 };
        let [art_area, list_area] = Layout::vertical([Constraint::Length(art_h), Constraint::Min(8)]).areas(side);
        if art_h > 0 {
            let mood = if matches!(self.status, Some((_, false))) { "nori-grande-brava.png" } else if self.last_input.elapsed() > Duration::from_secs(45) { "nori-grande-sono.png" } else { "nori-grande.png" };
            if self.art.as_ref().map(|(f, _)| f.as_str()) != Some(mood) {
                self.art = Some((mood.to_string(), mascot_lines(mood, 28, 10)));
            }
            let blk = Block::new().borders(Borders::ALL).border_style(acc);
            let inner = blk.inner(art_area);
            f.render_widget(blk, art_area);
            // resolução total (kitty/ghostty); nos demais terminais, meios-blocos
            if !self.prev.mascot(f, inner, mood) {
                if let Some((_, lines)) = &self.art {
                    f.render_widget(Paragraph::new(lines.clone()).alignment(ratatui::layout::Alignment::Center), inner);
                }
            }
        }
        // abas agrupadas, com ícone
        let mut rows_items: Vec<ListItem> = vec![];
        self.side_rows.clear();
        let mut last_group = usize::MAX;
        let mut visual = 0usize;
        for i in 0..schema::tab_count() {
            let name = schema::tab_name(i);
            let g = schema::group_of(name);
            if g != last_group {
                last_group = g;
                let (gname, gicon) = schema::GROUPS[g];
                rows_items.push(ListItem::new(Line::styled(format!(" {gicon} {}", gname.to_uppercase()), acc.add_modifier(Modifier::BOLD | Modifier::DIM))));
                self.side_rows.push(None);
            }
            if i == self.tab {
                visual = rows_items.len();
            }
            rows_items.push(ListItem::new(format!("   {} {}", schema::tab_icon(name), name)));
            self.side_rows.push(Some(i));
        }
        let blk = Block::new().borders(Borders::ALL).title(" Seções ").border_style(if self.focus_side { acc.add_modifier(Modifier::BOLD) } else { Style::new().add_modifier(Modifier::DIM) });
        self.side_list = blk.inner(list_area);
        f.render_stateful_widget(
            List::new(rows_items).block(blk).highlight_style(Style::new().fg(Color::Black).bg(self.accent).add_modifier(Modifier::BOLD)),
            list_area,
            &mut ListState::default().with_selected(Some(visual)),
        );

        self.draw_main(f, main);
        self.draw_footer(f, foot);

        let mode = std::mem::replace(&mut self.mode, Mode::Browse);
        match &mode {
            Mode::Browse => {}
            Mode::Text { title, buf, .. } => {
                let r = centered(area, 64, 5);
                f.render_widget(Clear, r);
                f.render_widget(Paragraph::new(vec![Line::from(format!(" {buf}█")), Line::raw(""), Line::styled(" Enter confirma · Esc cancela", Style::new().add_modifier(Modifier::DIM))]).block(Block::bordered().title(format!(" {title} ")).border_style(acc)), r);
            }
            Mode::Pick { target, title, items, filter, idx, current } => self.draw_pick(f, area, target, title, items, filter, *idx, current),
            Mode::Capture(c) => self.draw_capture(f, area, c),
            Mode::Cmd { buf } => {
                let r = Rect { x: area.x, y: area.y + area.height.saturating_sub(1), width: area.width, height: 1 };
                f.render_widget(Clear, r);
                f.render_widget(Paragraph::new(Line::from(vec![Span::styled(":", acc.add_modifier(Modifier::BOLD)), Span::raw(format!("{buf}█"))])), r);
            }
            Mode::Search { buf, idx } => {
                let found = schema::search(buf, 12);
                let r = centered(area, 78, (found.len() as u16).clamp(1, 12) + 4);
                f.render_widget(Clear, r);
                let mut lines = vec![Line::from(vec![Span::styled(" 󰍉 ", acc), Span::raw(format!("{buf}█"))]), Line::raw("")];
                if found.is_empty() {
                    lines.push(Line::styled(if buf.is_empty() { " digite para buscar em todas as configurações (ex.: borda, volume, wifi)" } else { " nada encontrado" }, Style::new().add_modifier(Modifier::DIM)));
                }
                for (n, (t, fi)) in found.iter().enumerate() {
                    let fld = &schema::SECTIONS[*t].fields[*fi];
                    let sel = n == *idx;
                    let st = if sel { Style::new().fg(Color::Black).bg(self.accent) } else { Style::new() };
                    lines.push(Line::from(vec![Span::styled(format!(" {:<34}", format!("{} {}", schema::tab_icon(schema::SECTIONS[*t].name), fld.label.trim())), st), Span::styled(format!(" {} ", schema::SECTIONS[*t].name), st.add_modifier(Modifier::DIM))]));
                }
                f.render_widget(Paragraph::new(lines).block(Block::bordered().title(" Buscar configuração · Enter vai até ela · Esc cancela ").border_style(acc)), r);
            }
            Mode::KeyFind { buf, idx } => {
                let found = self.find_binds(buf);
                let win = 12usize;
                let r = centered(area, 78, found.len().clamp(1, win) as u16 + 4);
                f.render_widget(Clear, r);
                let mut lines = vec![Line::from(vec![Span::styled(" 󰍉 ", acc), Span::raw(format!("{buf}█")), Span::styled(format!("   {} resultado(s)", found.len()), Style::new().add_modifier(Modifier::DIM))]), Line::raw("")];
                // a janela acompanha a seleção: todos os resultados são alcançáveis, só 12 aparecem por vez
                let start = (*idx).saturating_sub(win - 1).min(found.len().saturating_sub(win.min(found.len())));
                if found.is_empty() {
                    lines.push(Line::styled(" nada encontrado — tente o nome da ação ou a tecla (ex.: terminal, volume, super)", Style::new().add_modifier(Modifier::DIM)));
                }
                for (n, &i) in found.iter().enumerate().skip(start).take(win) {
                    let b = &BINDS[i];
                    let st = if n == *idx { Style::new().fg(Color::Black).bg(self.accent) } else { Style::new() };
                    lines.push(Line::styled(format!(" {} {}", pad(b.desc, 40), keybinds::key_of(&self.s, b)), st));
                }
                f.render_widget(Paragraph::new(lines).block(Block::bordered().title(" Buscar atalho · Enter vai até ele · Esc cancela ").border_style(acc)), r);
            }
            Mode::ConfirmClip => {
                let r = centered(area, 58, 6);
                f.render_widget(Clear, r);
                let (n, b, _) = clip::stats();
                f.render_widget(Paragraph::new(vec![Line::raw(format!(" Apagar TODO o histórico do clipboard? ({n} itens, {} KB)", b / 1024)), Line::raw(""), Line::raw(" Isso não pode ser desfeito."), Line::raw(" [s] apagar   [outra tecla] cancelar")]).block(Block::bordered().title(" Limpar histórico ").border_style(Style::new().fg(Color::Red))), r);
            }
            Mode::DisplayConfirm { deadline, .. } => {
                let left = deadline.saturating_duration_since(Instant::now()).as_secs() + 1;
                let r = centered(area, 64, 7);
                f.render_widget(Clear, r);
                f.render_widget(Paragraph::new(vec![Line::raw(" A configuração de tela mudou."), Line::raw(" Se você não está enxergando isto, espere: ela volta sozinha."), Line::raw(""), Line::styled(format!(" Revertendo em {left} s se não confirmar"), Style::new().fg(Color::Yellow).add_modifier(Modifier::BOLD)), Line::raw(" [s] manter   [n] reverter agora")]).block(Block::bordered().title(" Manter esta tela? ").border_style(Style::new().fg(Color::Yellow))), r);
            }
            Mode::Diff { items, files, sel } => {
                f.render_widget(Clear, area);
                let mut lines: Vec<Line> = vec![Line::styled(format!(" {} alteração(ões) desde o último salvamento{}", items.len(), if self.pending_wall.is_some() { " · wallpaper pendente" } else { "" }), Style::new().add_modifier(Modifier::BOLD)), Line::raw("")];
                for (i, c) in items.iter().enumerate() {
                    let st = if i == *sel { Style::new().fg(Color::Black).bg(self.accent) } else { Style::new() };
                    lines.push(Line::styled(format!("  {}", c.line()), st));
                }
                lines.push(Line::raw(""));
                lines.push(Line::styled(" Arquivos que o salvamento tocaria:", Style::new().add_modifier(Modifier::BOLD)));
                for p in files.iter().take(30) {
                    lines.push(Line::styled(format!("   {p}"), Style::new().add_modifier(Modifier::DIM)));
                }
                if files.is_empty() {
                    lines.push(Line::styled("   (nenhum: o disco já está igual)", Style::new().add_modifier(Modifier::DIM)));
                }
                f.render_widget(Paragraph::new(lines).block(Block::bordered().title(" :diff · ↑↓ escolhe · x/Enter desfaz ESTE item · Esc fecha ").border_style(Style::new().fg(self.accent))), area);
            }
            Mode::ConfirmDefaults { tab } => {
                let r = centered(area, 64, 5);
                f.render_widget(Clear, r);
                let nome = if *tab < SECTIONS.len() { SECTIONS[*tab].name.to_string() } else { "Atalhos".to_string() };
                f.render_widget(Paragraph::new(vec![Line::raw(format!(" Restaurar a seção «{nome}» ao padrão?")), Line::raw(" As outras seções ficam como estão."), Line::raw(" [s] restaurar   [outra tecla] cancelar")]).block(Block::bordered().title(" Padrões ").border_style(Style::new().fg(Color::Yellow))), r);
            }
            Mode::KeyConflict { id, combo, conflicts } => {
                let me = BINDS.iter().find(|b| b.id == *id).map(|b| b.desc).unwrap_or("");
                let r = centered(area, 86, (conflicts.len() as u16).min(6) + 7);
                f.render_widget(Clear, r);
                let mut lines = vec![Line::raw(format!(" «{me}» ({id}) ficaria com  {combo}")), Line::raw(" mas essa combinação já é de:"), Line::raw("")];
                for c in conflicts.iter().take(6) {
                    lines.push(Line::styled(format!("   • «{}»  ({})  ·  em  {}", c.desc, c.id, c.combo), Style::new().fg(Color::Yellow)));
                }
                lines.push(Line::raw(""));
                lines.push(Line::raw(" [o] escolher outra tecla   [t] trocar as duas   [c] cancelar (nada muda)"));
                f.render_widget(Paragraph::new(lines).block(Block::bordered().title(" Atalho em conflito ").border_style(Style::new().fg(Color::Yellow))), r);
            }
            Mode::External { .. } => {
                let r = centered(area, 76, 9);
                f.render_widget(Clear, r);
                f.render_widget(
                    Paragraph::new(vec![
                        Line::raw(" O settings.toml mudou no disco depois que você abriu o configurador."),
                        Line::raw(" Nada foi gravado. Escolha:"),
                        Line::raw(""),
                        Line::raw(" [r] recarregar do disco (o seu rascunho vai para backups/rascunho-<hora>.toml)"),
                        Line::raw(" [d] ver as diferenças (disco × rascunho)"),
                        Line::raw(" [s] sobrescrever com o rascunho (a versão do disco vai para o backup)"),
                        Line::raw(" [Esc] cancelar"),
                    ])
                    .block(Block::bordered().title(" Edição externa ").border_style(Style::new().fg(Color::Yellow))),
                    r,
                );
            }
            Mode::Info { title, lines, top } => {
                f.render_widget(Clear, area);
                let h = area.height.saturating_sub(2) as usize;
                let body: Vec<Line> = lines.iter().skip(*top).take(h).map(|l| { let st = match l.chars().next() { Some('+') => Style::new().fg(Color::Green), Some('-') => Style::new().fg(Color::Red), _ => Style::new() }; Line::styled(l.clone(), st) }).collect();
                f.render_widget(Paragraph::new(body).block(Block::bordered().title(format!(" {title} · ↑↓ PgUp PgDn · Esc fecha ")).border_style(Style::new().fg(self.accent))), area);
            }
            Mode::ConfirmQuit => {
                let r = centered(area, 56, 5);
                f.render_widget(Clear, r);
                f.render_widget(Paragraph::new(vec![Line::raw(" Há alterações não salvas."), Line::raw(""), Line::raw(" [s] salvar e sair   [d] descartar   [outra] voltar")]).block(Block::bordered().title(" Sair ").border_style(Style::new().fg(Color::Yellow))), r);
            }
        }
        self.mode = mode;
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_pick(&mut self, f: &mut Frame, area: Rect, target: &Target, title: &str, items: &[String], filter: &str, idx: usize, current: &str) {
        let acc = Style::new().fg(self.accent);
        let list = filtered(items, filter);
        let sel = (!list.is_empty()).then(|| idx.min(list.len() - 1));
        let hovered = sel.map(|i| list[i].clone());
        let kind = match target {
            Target::Path(p) => schema::find(p).map(|x| x.kind),
            Target::Wallpaper => Some(Kind::Wallpaper),
            Target::Tab | Target::MonAction(_) | Target::MonField(..) => None,
        };
        let has_prev = matches!(kind, Some(Kind::Font | Kind::MonoFont | Kind::Theme | Kind::Wallpaper)) && area.width >= 100;
        let (w, h) = if has_prev { (area.width.saturating_sub(6).min(132), area.height.saturating_sub(4).min(34)) } else { (56, (list.len() as u16 + 4).clamp(6, 22)) };
        let r = centered(area, w, h);
        f.render_widget(Clear, r);
        let blk = Block::bordered().title(format!(" {title} ")).border_style(acc);
        let inner = blk.inner(r);
        f.render_widget(blk, r);
        let (lpane, ppane) = if has_prev {
            let [a, b] = Layout::horizontal([Constraint::Length(40), Constraint::Min(20)]).areas(inner);
            (a, Some(b))
        } else {
            (inner, None)
        };
        let [fl, ll] = Layout::vertical([Constraint::Length(2), Constraint::Min(1)]).areas(lpane);
        let hint = if list.is_empty() && !filter.is_empty() { "  Enter usa o texto" } else { "" };
        f.render_widget(Paragraph::new(vec![Line::from(vec![Span::styled(" ❯ ", acc), Span::raw(format!("{filter}█")), Span::styled(hint, Style::new().add_modifier(Modifier::DIM))])]), fl);
        // seletor de sons: botão ▶ Tocar (clique ou Tab) + dica
        self.play_btn.set(Rect::default());
        if matches!(kind, Some(Kind::Sound)) && fl.width > 24 {
            let label = " ▶ Tocar ";
            let bw = label.chars().count() as u16;
            let br = Rect { x: fl.x + fl.width - bw - 1, y: fl.y, width: bw, height: 1 };
            f.render_widget(Paragraph::new(Span::styled(label, Style::new().fg(Color::Black).bg(self.accent).add_modifier(Modifier::BOLD))), br);
            self.play_btn.set(br);
            f.render_widget(Paragraph::new(Span::styled(" ↑↓ ouve · Tab ou ▶ toca · Enter escolhe", Style::new().add_modifier(Modifier::DIM))), Rect { x: fl.x, y: fl.y + 1, width: fl.width, height: 1 });
        }
        let rows: Vec<ListItem> = list.iter().map(|i| ListItem::new(if i == current { format!(" ✓ {i}") } else { format!("   {i}") })).collect();
        f.render_stateful_widget(List::new(rows).highlight_style(Style::new().fg(Color::Black).bg(self.accent)), ll, &mut ListState::default().with_selected(sel));

        if let (Some(pp), Some(name)) = (ppane, hovered) {
            let pp = Rect { x: pp.x + 1, width: pp.width.saturating_sub(1), ..pp };
            self.draw_preview_pane(f, pp, kind, &name);
        }
    }

    fn draw_preview_pane(&mut self, f: &mut Frame, area: Rect, kind: Option<Kind>, name: &str) {
        let dim = Style::new().add_modifier(Modifier::DIM);
        let pal = self.live_pal();
        let pc = |k: &str, d: &str| pal.get(k).cloned().unwrap_or_else(|| d.to_string());
        let [img_area, info] = Layout::vertical([Constraint::Min(4), Constraint::Length(4)]).areas(area);
        match kind {
            Some(Kind::Theme) => {
                if let Ok(tp) = palette::builtin(name) {
                    f.render_widget(Mock { s: &self.s, pal: &tp, focus: Focus::None }, area);
                }
            }
            Some(Kind::Font | Kind::MonoFont) if !self.prev.graphics() => {
                let t = std::env::var("TERM_PROGRAM").or_else(|_| std::env::var("TERM")).unwrap_or_default();
                let msg = format!(" A prévia de fonte precisa de um terminal com gráficos (ghostty, kitty).\n Este ({t}) só tem halfblocks, onde texto vira ruído.\n\n Você ainda pode escolher a fonte pelo nome.");
                f.render_widget(Paragraph::new(msg).style(dim).wrap(Wrap { trim: false }), area);
            }
            Some(Kind::Font | Kind::MonoFont) => {
                self.prev.request_font(name, &pc("bg", "#1e1e2e"), &pc("text", "#cdd6f4"), &pc("primary", "#cba6f7"));
                let key = Previews::font_key(name);
                if !self.prev.render(f, img_area, &key) {
                    let msg = match self.prev.slot(&key) {
                        Some(Slot::Failed(e)) => format!(" {e}"),
                        _ => " renderizando prévia…".to_string(),
                    };
                    f.render_widget(Paragraph::new(Line::styled(msg, dim)).wrap(Wrap { trim: true }), img_area);
                }
                let icons = if self.prev.has_icons(name) {
                    Span::styled(" ícones Nerd Font: sim ✓", Style::new().fg(Color::Green))
                } else {
                    Span::styled(" ícones Nerd Font: não — a barra usa a Symbols Nerd Font como fallback", Style::new().fg(Color::Yellow))
                };
                f.render_widget(Paragraph::new(vec![Line::styled(format!(" {name}"), Style::new().fg(self.accent).add_modifier(Modifier::BOLD)), Line::from(icons), Line::styled(format!(" ligaduras: {}  ·  imagem via {}", if crate::themes::has_ligatures(name) { "✔ provável" } else { "não" }, self.prev.protocol_name()), dim)]), info);
            }
            Some(Kind::Wallpaper) => {
                let path = paths::expand(&self.s.theme.wallpaper_dir).join(name).display().to_string();
                self.prev.request_wall(&path, &self.s);
                let key = Previews::wall_key(&path);
                if !self.prev.render(f, img_area, &key) {
                    let msg = match self.prev.slot(&key) {
                        Some(Slot::Failed(e)) => format!(" {e}"),
                        _ => " carregando…".to_string(),
                    };
                    f.render_widget(Paragraph::new(Line::styled(msg, dim)), img_area);
                }
                let mut spans = vec![Span::raw(" ")];
                match self.prev.slot(&key) {
                    Some(Slot::Ready { palette: Some(p), .. }) => {
                        for role in ["bg", "surface", "primary", "secondary", "tertiary", "text"] {
                            if let Some(c) = p.get(role).and_then(|h| mock::hex(h)) {
                                spans.push(Span::styled("      ", Style::new().bg(Color::Rgb(c.0, c.1, c.2))));
                                spans.push(Span::raw(" "));
                            }
                        }
                        spans.push(Span::styled(" paleta do matugen", dim));
                    }
                    _ if self.prev.is_pending(&key) => spans.push(Span::styled("calculando paleta…", dim)),
                    _ => {}
                }
                f.render_widget(Paragraph::new(vec![Line::styled(format!(" {name}"), Style::new().fg(self.accent).add_modifier(Modifier::BOLD)), Line::from(spans)]), info);
            }
            _ => {}
        }
    }

    fn draw_capture(&self, f: &mut Frame, area: Rect, c: &Capture) {
        let r = centered(area, 80, 11);
        f.render_widget(Clear, r);
        let desc = BINDS.iter().find(|b| b.id == c.id).map(|b| b.desc).unwrap_or("");
        let acc = Style::new().fg(self.accent);
        let mut mods = vec![Span::raw(" ")];
        for (i, m) in MODS.iter().enumerate() {
            let on = c.mods[i];
            let st = if on { Style::new().fg(Color::Black).bg(self.accent).add_modifier(Modifier::BOLD) } else { Style::new().add_modifier(Modifier::DIM) };
            mods.push(Span::styled(format!(" {} {m} ", i + 1), st));
            mods.push(Span::raw(" "));
        }
        let dim = Style::new().add_modifier(Modifier::DIM);
        let hint: Vec<Line> = if c.pattern {
            vec![Line::styled(" 1-4 ligam/desligam os modificadores · Enter confirma · Esc cancela", dim), Line::styled(format!(" (a tecla final “{}” é fixa neste atalho)", c.suffix), dim)]
        } else {
            vec![Line::styled(" 1-4 ligam/desligam os modificadores · depois pressione a tecla principal", dim), Line::styled(" Backspace limpa os modificadores · Ctrl+E digita à mão · Esc cancela", dim)]
        };
        let preview = if c.pattern { combine(&c.mods, &c.suffix) } else { combine(&c.mods, "…") };
        let now = BINDS.iter().find(|b| b.id == c.id).map(|b| keybinds::key_of(&self.s, b).to_string()).unwrap_or_default();
        let def = BINDS.iter().find(|b| b.id == c.id).map(|b| b.key).unwrap_or("");
        let mut lines = vec![Line::raw(format!(" {desc}")), Line::styled(format!(" atual: {now}   ·   padrão: {def}"), dim), Line::from(mods), Line::raw(""), Line::from(vec![Span::raw(" Resultado: "), Span::styled(preview, acc.add_modifier(Modifier::BOLD))]), Line::raw("")];
        lines.extend(hint);
        f.render_widget(Paragraph::new(lines).block(Block::bordered().title(" Remapear atalho ").border_style(acc)), r);
    }

    fn draw_main(&self, f: &mut Frame, full: Rect) {
        let acc = Style::new().fg(self.accent);
        let want_prev = self.show_prev && !self.is_keys() && !self.is_autostart() && !self.is_rules();
        let (area, pv) = if want_prev && full.width >= 112 {
            let [a, b] = Layout::horizontal([Constraint::Length(68), Constraint::Min(30)]).areas(full);
            (a, Some(b))
        } else if want_prev && full.height >= 36 {
            let [a, b] = Layout::vertical([Constraint::Min(14), Constraint::Length(16)]).areas(full);
            (a, Some(b))
        } else {
            (full, None)
        };
        if let Some(pa) = pv {
            let blk = Block::new().borders(Borders::ALL).title(" Prévia ao vivo ").border_style(acc);
            let inner = blk.inner(pa);
            f.render_widget(blk, pa);
            let focus = match schema::tab_name(self.tab) {
                "Barra" | "Ícones" => Focus::Bar,
                "Launcher" => Focus::Launcher,
                "Canvas" => Focus::Canvas,
                _ => Focus::None,
            };
            if schema::tab_name(self.tab) == "Movimento" {
                let pal = self.live_pal();
                f.render_widget(mock::MotionDemo { m: &self.s.motion, on: self.s.appearance.animations, t: self.t0.elapsed().as_secs_f32(), pal: &pal }, inner);
            } else if self.is_monitors() {
                let pal = self.live_pal();
                // layout planejado a partir das configurações; sem config, mostra o estado atual
                let layout: Vec<display::Placed> = match display::plan(&self.s, &self.outputs) {
                    Some(p) => p.layout,
                    None => display::connected(&self.outputs)
                        .iter()
                        .filter_map(|o| o.geo.map(|(w, h, x, y)| display::Placed { name: o.name.clone(), x, y, w, h, primary: o.primary, zoom: 100, mirror_of: None }))
                        .collect(),
                };
                if layout.is_empty() {
                    f.render_widget(Paragraph::new(" Diagrama indisponível (sem servidor X).").style(Style::new().add_modifier(Modifier::DIM)), inner);
                } else {
                    f.render_widget(mock::MonitorsMock { layout: &layout, pal: &pal }, inner);
                }
            } else if let (true, Some(ps)) = (self.is_presets(), self.preset_preview()) {
                // mostra o preset sob o cursor aplicado, com as cores dele
                let pal = if ps.theme.matugen { self.live_pal() } else { palette::builtin(&ps.theme.static_theme).unwrap_or_else(|_| self.live_pal()) };
                f.render_widget(Mock { s: &ps, pal: &pal, focus }, inner);
            } else {
                let pal = self.live_pal();
                f.render_widget(Mock { s: &self.s, pal: &pal, focus }, inner);
            }
        }
        let blk = Block::new().borders(Borders::ALL).title(format!(" {} ", schema::tab_name(self.tab))).border_style(if self.focus_side { Style::new().add_modifier(Modifier::DIM) } else { acc.add_modifier(Modifier::BOLD) });
        let inner = blk.inner(area);
        f.render_widget(blk, area);


        let show_sw = self.tab < SECTIONS.len() && SECTIONS[self.tab].name == "Tema" && !self.swatches.is_empty();
        let (list_area, sw_area) = if show_sw {
            let [a, b] = Layout::vertical([Constraint::Min(3), Constraint::Length(3)]).areas(inner);
            (a, Some(b))
        } else {
            (inner, None)
        };

        let mut rows: Vec<ListItem> = vec![];
        let mut visual = 0usize;
        self.main_direct.set(self.is_presets() || self.is_autostart() || !(self.is_monitors() || self.is_rules() || self.is_keys()));
        if self.is_presets() {
            for (i, info) in self.presets.iter().enumerate() {
                if i == self.sel[self.tab] {
                    visual = rows.len();
                }
                let name = &info.name;
                let tag = if info.builtin { "embutido" } else if info.full { "perfil completo" } else { "visual" };
                let sum = self.preset_cache.get(&info.label()).map(|p| format!("barra {} · gap {} · {}", p.bar.position, p.appearance.gap, if p.theme.matugen { "matugen".to_string() } else { p.theme.static_theme.clone() })).unwrap_or_default();
                rows.push(ListItem::new(Line::from(vec![Span::raw(format!(" {}", pad(name, 16))), Span::styled(pad(tag, 17), Style::new().add_modifier(Modifier::DIM)), Span::styled(sum, Style::new().fg(self.accent))])));
            }
        } else if self.is_monitors() {
            let names = self.mon_rows();
            if names.is_empty() {
                rows.push(ListItem::new(Line::styled("  (nenhuma saída detectada — rode o serp dentro da sessão gráfica; 'r' detecta de novo)", Style::new().add_modifier(Modifier::DIM))));
            } else {
                rows.push(ListItem::new(Line::styled(format!(" {}{}{}{}{}", pad("Saída", 12), pad("Resolução", 13), pad("Escala", 8), pad("Rotação", 10), "Posição"), Style::new().add_modifier(Modifier::DIM))));
            }
            for (i, name) in names.iter().enumerate() {
                if i == self.sel[self.tab] {
                    visual = rows.len();
                }
                let out = self.outputs.iter().find(|o| &o.name == name);
                let cfg = self.s.monitors.iter().find(|m| &m.name == name);
                let connected = out.map(|o| o.connected).unwrap_or(false);
                let cur = out.and_then(|o| o.geo).map(|(w, h, _, _)| format!("{w}x{h}")).unwrap_or_else(|| "—".into());
                let mode = cfg.map(|c| if c.mode == "auto" { cur.clone() } else { c.mode.clone() }).unwrap_or(cur);
                let (scale, rot, pos, on, prim) = cfg.map(|c| (format!("{}%", c.scale), c.rotate.clone(), c.position.clone(), c.enabled, c.primary)).unwrap_or(("100%".into(), "normal".into(), "auto".into(), true, out.map(|o| o.primary).unwrap_or(false)));
                let dim = if connected && on { Style::new() } else { Style::new().add_modifier(Modifier::DIM) };
                let tag = format!("{}{}{}", if prim { " ★principal" } else { "" }, if !on { " (desligado)" } else { "" }, if !connected { " (desconectado)" } else { "" });
                rows.push(ListItem::new(Line::from(vec![Span::styled(format!(" {}{}{}{}{}", pad(name, 12), pad(&mode, 13), pad(&scale, 8), pad(&rot, 10), pos), dim), Span::styled(tag, Style::new().fg(self.accent))])));
            }
        } else if self.is_autostart() {
            if self.s.autostart.is_empty() {
                rows.push(ListItem::new(Line::styled("  (vazio — pressione n para adicionar um comando)", Style::new().add_modifier(Modifier::DIM))));
            }
            for (i, e) in self.s.autostart.iter().enumerate() {
                if i == self.sel[self.tab] {
                    visual = rows.len();
                }
                let (mark, st) = if e.enabled { ("[x]", Style::new()) } else { ("[ ]", Style::new().add_modifier(Modifier::DIM)) };
                rows.push(ListItem::new(Line::from(vec![Span::styled(format!(" {mark} "), Style::new().fg(self.accent)), Span::styled(e.cmd.clone(), st)])));
            }
        } else if self.is_rules() {
            if self.s.rules.is_empty() {
                rows.push(ListItem::new(Line::styled("  (vazio — pressione n; descubra a classe com `xprop WM_CLASS`)", Style::new().add_modifier(Modifier::DIM))));
            } else {
                rows.push(ListItem::new(Line::styled(format!(" {}{}{}{}", pad("Classe", 26), pad("Opacidade", 12), pad("Estado", 12), "Workspace"), Style::new().add_modifier(Modifier::DIM))));
            }
            for (i, r) in self.s.rules.iter().enumerate() {
                if i == self.sel[self.tab] {
                    visual = rows.len();
                }
                let ws = if r.desktop.is_empty() { "—".to_string() } else { r.desktop.clone() };
                rows.push(ListItem::new(Line::from(vec![Span::raw(format!(" {}", pad(&r.class, 26))), Span::styled(pad(&format!("{}%", r.opacity), 12), Style::new().fg(self.accent)), Span::raw(pad(&r.state, 12)), Span::raw(ws)])));
            }
        } else if self.is_keys() {
            let mut last = "";
            for (i, b) in BINDS.iter().enumerate() {
                if b.group != last {
                    rows.push(ListItem::new(Line::styled(format!(" {}", b.group), acc.add_modifier(Modifier::BOLD))));
                    last = b.group;
                }
                if i == self.sel[self.tab] {
                    visual = rows.len();
                }
                let key = keybinds::key_of(&self.s, b);
                let modified = self.s.keybinds.contains_key(b.id);
                let conflict = !keybinds::conflicts(&self.s, b.id).is_empty();
                let mut spans = vec![Span::raw(format!("   {}", pad(b.desc, 36))), Span::styled(pad(key, 36), if modified { Style::new().fg(Color::Yellow) } else { Style::new() })];
                if conflict {
                    spans.push(Span::styled("⚠ conflito", Style::new().fg(Color::Red)));
                } else if modified {
                    spans.push(Span::styled("alterado", Style::new().add_modifier(Modifier::DIM)));
                }
                rows.push(ListItem::new(Line::from(spans)));
            }
        } else {
            for (i, fld) in SECTIONS[self.tab].fields.iter().enumerate() {
                if i == self.sel[self.tab] {
                    visual = rows.len();
                }
                let active = schema::is_active(&self.s, fld);
                let dim = if active { Style::new() } else { Style::new().add_modifier(Modifier::DIM) };
                let (val, vst) = self.value_text(fld);
                let note = if active { "" } else { "  (inativo)" };
                rows.push(ListItem::new(Line::from(vec![Span::styled(format!(" {}", pad(fld.label, 34)), dim), Span::styled(val, vst.patch(dim)), Span::styled(note, Style::new().add_modifier(Modifier::DIM))])));
            }
        }
        {
            let mut st = self.main_state.borrow_mut();
            st.select(Some(visual));
            f.render_stateful_widget(List::new(rows).highlight_style(Style::new().add_modifier(Modifier::REVERSED)), list_area, &mut *st);
        }
        self.main_area.set(list_area);

        if let Some(a) = sw_area {
            let mut spans = vec![Span::raw(" ")];
            for (name, c) in &self.swatches {
                spans.push(Span::styled("      ", Style::new().bg(*c)));
                spans.push(Span::styled(format!(" {name} "), Style::new().add_modifier(Modifier::DIM)));
            }
            f.render_widget(Paragraph::new(vec![Line::raw(" Paleta atual"), Line::from(spans)]).wrap(Wrap { trim: false }), a);
        }
    }

    /// Valor que vem do disco, relido no máximo a cada 1,5 s (o desenho roda a cada 60 ms).
    fn cached(&self, key: &'static str, f: impl FnOnce() -> String) -> String {
        let mut c = self.vcache.borrow_mut();
        if let Some((t, v)) = c.get(key) {
            if t.elapsed() < Duration::from_millis(1500) {
                return v.clone();
            }
        }
        let v = f();
        c.insert(key, (Instant::now(), v.clone()));
        v
    }

    /// Ajuda do campo; se ele está INATIVO por causa de uma dependência, diz qual e como resolver.
    fn field_help(&self, x: &Field) -> String {
        let mut t = format!(" {}", x.help);
        if !schema::is_active(&self.s, x) {
            if let Some((p, v)) = x.needs {
                let pai = SECTIONS.iter().flat_map(|sec| sec.fields.iter().map(move |f| (sec.name, f))).find(|(_, f)| f.path == p);
                let onde = pai.map(|(sec, f)| format!(" — mude «{}» na aba {sec}", f.label.trim())).unwrap_or_default();
                t.push_str(&format!("  ·  INATIVO: precisa de {p} = {v}{onde}"));
            }
        }
        t
    }

    fn value_text(&self, f: &Field) -> (String, Style) {
        let v = self.s.get(f.path).unwrap_or_default();
        if f.path == "fonts.mono" {
            let lig = if crate::themes::has_ligatures(&v) { "  ✔lig" } else { "" };
            return (format!("{v}{lig}"), Style::new().fg(self.accent));
        }
        if f.path == "bar.preset" || f.path == "notifications.preset" {
            let ok = if f.path == "bar.preset" { self.s.bar.matches_preset() } else { self.s.notifications.matches_preset() };
            let tag = if ok { String::new() } else { "  (personalizado)".to_string() };
            return (format!("◀ {v} ▶{tag}"), Style::new().fg(self.accent));
        }
        if f.path == "launcher.preset" {
            let tag = if self.s.launcher.matches_preset() { String::new() } else { "  (personalizado)".to_string() };
            return (format!("◀ {v} ▶{tag}"), Style::new().fg(self.accent));
        }
        if f.path == "motion.preset" {
            let tag = if self.s.motion.matches_preset() { String::new() } else { "  (personalizado)".to_string() };
            return (format!("◀ {v} ▶{tag}"), Style::new().fg(self.accent));
        }
        match f.kind {
            Kind::Bool => if v == "true" { ("━━●  ligado".into(), Style::new().fg(Color::Green).add_modifier(Modifier::BOLD)) } else { ("●━━  desligado".into(), Style::new().fg(Color::DarkGray)) },
            Kind::Int { .. } => (format!("◀ {v} {} ▶", f.unit), Style::new().fg(self.accent)),
            Kind::Choice(_) => (format!("◀ {v} ▶"), Style::new().fg(self.accent)),
            Kind::Icon(role) => {
                let own = !v.trim().is_empty();
                (format!("{}   {}", icons::effective(&self.s, role), if own { "(personalizado)" } else { "(do pacote)" }), Style::new().fg(self.accent))
            }
            Kind::NightPreview => ("Enter para ver".into(), Style::new().fg(self.accent)),
            Kind::ClipClear => ("Enter para apagar tudo".into(), Style::new().fg(Color::Red)),
            Kind::ClipStats => {
                // lê o disco no máximo a cada 1,5 s: o laço de desenho não pode fazer I/O a cada quadro
                let t = self.cached("clipstats", || {
                    let (n, b, old) = clip::stats();
                    format!("{n} itens · {} KB · mais antigo há {}", b / 1024, clip::age(old))
                });
                (t, Style::new().fg(self.accent))
            }
            Kind::InstallFonts => ("Enter para instalar".into(), Style::new().fg(self.accent)),
            Kind::AddSound => ("Enter para adicionar".into(), Style::new().fg(self.accent)),
            Kind::Sound => (if v.trim().is_empty() { "(desligado)".to_string() } else { format!("▶ {v}") }, Style::new().fg(if v.trim().is_empty() { Color::DarkGray } else { self.accent })),
            Kind::Wallpaper => {
                let cur = self.cached("wallpaper", || std::fs::read_to_string(paths::wallpaper_state()).ok().and_then(|p| std::path::Path::new(p.trim()).file_name().map(|n| n.to_string_lossy().to_string())).unwrap_or_else(|| "(nenhum)".into()));
                (cur, Style::new().fg(self.accent))
            }
            _ => (v, Style::new().fg(self.accent)),
        }
    }

    fn draw_footer(&self, f: &mut Frame, area: Rect) {
        let dim = Style::new().add_modifier(Modifier::DIM);
        let help = if self.is_monitors() {
            " Enter edita o monitor · m duplica (projetor) · e estende · x só externo · i só interna · a aplica · r detecta de novo · s salva+aplica".to_string()
        } else if self.is_autostart() {
            " Enter edita · n adiciona · d apaga · Espaço liga/desliga · roda no login do bspwm (não repete se já estiver aberto)".to_string()
        } else if self.is_rules() {
            " Enter edita · n adiciona · d apaga · formato: Classe | opacidade | tiled/floating/fullscreen | workspace 1-10".to_string()
        } else if self.is_presets() {
            " Enter carrega (sem salvar) · n salva o VISUAL como preset · N salva TUDO como perfil completo · d apaga (só os seus)".to_string()
        } else if self.is_keys() {
            let b = &BINDS[self.sel[self.tab]];
            let c = keybinds::conflicts(&self.s, b.id);
            if c.is_empty() {
                format!(" Padrão: {}   ·   Enter muda o atalho (marque os modificadores e aperte a tecla) · r volta ao padrão", b.key)
            } else {
                format!(" ⚠ Mesma combinação de: {}   ·   Enter muda o atalho · r volta ao padrão ({})", c.join(", "), b.key)
            }
        } else {
            self.field().map(|x| self.field_help(x)).unwrap_or_default()
        };
        let status = match &self.status {
            Some((m, true)) => Line::styled(format!(" ✓ {m}"), Style::new().fg(Color::Green)),
            Some((m, false)) => Line::styled(format!(" ✗ {m}"), Style::new().fg(Color::Red)),
            None => Line::raw(""),
        };
        let pend = format!("{}{}", if self.count > 0 { self.count.to_string() } else { String::new() }, self.pending.map(|c| c.to_string()).unwrap_or_default());
        let keys_txt = if self.focus_side { " -- SEÇÕES -- j/k move · l/Enter entra · gg/G · / busca · : comando · s salva · q sai" } else { " -- CAMPOS -- j/k move · h/l valor · Esc volta · gg/G · Ctrl+d/u · / busca · : comando · s salva · q sai" };
        let keys = format!("{keys_txt}{}", if pend.is_empty() { String::new() } else { format!("      [{pend}]") });
        f.render_widget(Paragraph::new(vec![Line::styled(help, dim), status, Line::styled(keys, dim)]), area);
    }
}

fn combine(mods: &[bool; 4], key: &str) -> String {
    let mut parts: Vec<&str> = MODS.iter().zip(mods).filter(|(_, on)| **on).map(|(m, _)| *m).collect();
    parts.push(key);
    parts.join(" + ")
}

fn filtered(items: &[String], filter: &str) -> Vec<String> {
    let f = filter.to_lowercase();
    items.iter().filter(|i| i.to_lowercase().contains(&f)).cloned().collect()
}

fn list_images(dir: &std::path::Path) -> Vec<String> {
    let mut v: Vec<String> = std::fs::read_dir(dir)
        .map(|rd| {
            rd.flatten()
                .filter(|e| e.path().is_file())
                .filter(|e| matches!(e.path().extension().and_then(|x| x.to_str()).map(|s| s.to_lowercase()).as_deref(), Some("jpg" | "jpeg" | "png" | "webp")))
                .map(|e| e.file_name().to_string_lossy().to_string())
                .collect()
        })
        .unwrap_or_default();
    v.sort();
    v
}

/// Diferença por linhas entre dois textos: "- " só em `a`, "+ " só em `b`, "  " contexto próximo (LCS; limitado para textos enormes).
fn line_diff(a: &str, b: &str) -> Vec<String> {
    let (x, y): (Vec<&str>, Vec<&str>) = (a.lines().take(3000).collect(), b.lines().take(3000).collect());
    let (n, m) = (x.len(), y.len());
    let mut t = vec![vec![0u16; m + 1]; n + 1];
    for i in (0..n).rev() {
        for j in (0..m).rev() {
            t[i][j] = if x[i] == y[j] { t[i + 1][j + 1] + 1 } else { t[i + 1][j].max(t[i][j + 1]) };
        }
    }
    let (mut i, mut j) = (0, 0);
    let mut raw: Vec<(char, &str)> = vec![];
    while i < n || j < m {
        if i < n && j < m && x[i] == y[j] {
            raw.push((' ', x[i]));
            i += 1;
            j += 1;
        } else if j < m && (i == n || t[i][j + 1] >= t[i + 1][j]) {
            raw.push(('+', y[j]));
            j += 1;
        } else {
            raw.push(('-', x[i]));
            i += 1;
        }
    }
    // só as mudanças, com 1 linha de contexto
    let mut out = vec![];
    for (k, (c, l)) in raw.iter().enumerate() {
        let near = |d: isize| { let q = k as isize + d; q >= 0 && (q as usize) < raw.len() && raw[q as usize].0 != ' ' };
        if *c != ' ' || near(-1) || near(1) {
            out.push(format!("{c} {l}"));
        }
    }
    if out.is_empty() {
        out.push("(sem diferenças)".into());
    }
    out
}

pub fn run() -> Result<()> {
    let mut term: DefaultTerminal = ratatui::init();
    let _ = ratatui::crossterm::execute!(std::io::stdout(), EnableMouseCapture);
    let res = (|| -> Result<()> {
        let mut app = App::new(Previews::new())?;
        let mut redraw = true;
        while !app.quit {
            if redraw {
                term.draw(|f| app.draw(f))?;
                redraw = false;
            }
            if event::poll(Duration::from_millis(60))? {
                match event::read()? {
                    Event::Key(k) if k.kind == KeyEventKind::Press => {
                        app.on_key(k);
                        app.refresh_accent();
                    }
                    Event::Mouse(m) => {
                        app.on_mouse(m);
                        app.refresh_accent();
                    }
                    _ => {}
                }
                redraw = true;
            }
            if app.prev.poll() {
                redraw = true;
            }
            // confirmação de tela: expira sozinha e precisa redesenhar a contagem
            if app.tick() || matches!(app.mode, Mode::DisplayConfirm { .. }) || schema::tab_name(app.tab) == "Movimento" {
                redraw = true;
            }
        }
        Ok(())
    })();
    let _ = ratatui::crossterm::execute!(std::io::stdout(), DisableMouseCapture);
    ratatui::restore();
    res
}
