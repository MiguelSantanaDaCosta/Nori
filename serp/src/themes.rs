// SPDX-License-Identifier: MIT
// Copyright (c) 2026 Nori contributors
//! Tema em todas as ferramentas: nvim, VS Code, Qt (qt5ct/qt6ct) e GTK/navegadores (claro/escuro),
//! mais as fontes de código (ligaduras). Tudo derivado da mesma paleta do `serp apply`.
use crate::{config::Settings, palette::Palette, paths};
use serde_json::{Map, Value, json};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

// ───────────────────────── cores ─────────────────────────

pub fn rgb(h: &str) -> (f64, f64, f64) {
    let h = h.trim_start_matches('#');
    let p = |i: usize| h.get(i..i + 2).and_then(|x| u8::from_str_radix(x, 16).ok()).unwrap_or(0) as f64;
    (p(0), p(2), p(4))
}

/// Mistura `a` (peso 1-t) e `b` (peso t).
pub fn mix(a: &str, b: &str, t: f64) -> String {
    let (x, y) = (rgb(a), rgb(b));
    let m = |p: f64, q: f64| (p * (1.0 - t) + q * t).round().clamp(0.0, 255.0) as u8;
    format!("#{:02x}{:02x}{:02x}", m(x.0, y.0), m(x.1, y.1), m(x.2, y.2))
}

pub fn luminance(h: &str) -> f64 {
    let (r, g, b) = rgb(h);
    (0.2126 * r + 0.7152 * g + 0.0722 * b) / 255.0
}

pub fn is_light(p: &Palette) -> bool {
    p.get("bg").map(|b| luminance(b) > 0.55).unwrap_or(false)
}

fn g<'a>(p: &'a Palette, k: &str) -> &'a str {
    p.get(k).map(String::as_str).unwrap_or("#808080")
}

/// Papéis de sintaxe derivados dos papéis de cor da paleta.
pub struct Syntax {
    pub fg: String,
    pub comment: String,
    pub keyword: String,
    pub func: String,
    pub string: String,
    pub number: String,
    pub typ: String,
    pub constant: String,
    pub warn: String,
    pub error: String,
    pub info: String,
}

pub fn syntax(p: &Palette) -> Syntax {
    let (pr, se, te, er) = (g(p, "primary"), g(p, "secondary"), g(p, "tertiary"), g(p, "error"));
    Syntax {
        fg: g(p, "text").into(),
        comment: g(p, "outline").into(),
        keyword: pr.into(),
        func: se.into(),
        string: te.into(),
        number: mix(er, pr, 0.4),
        typ: mix(pr, se, 0.5),
        constant: mix(er, te, 0.45),
        warn: mix(te, er, 0.5),
        error: er.into(),
        info: se.into(),
    }
}

// ───────────────────────── nvim ─────────────────────────

pub fn nvim_palette(p: &Palette) -> String {
    let sx = syntax(p);
    let mut s = String::from("-- GERADO pelo serp (não edite): paleta atual. Os nvim abertos recarregam sozinhos.\nreturn {\n");
    s += &format!("  dark = {},\n", !is_light(p));
    for k in ["bg", "surface", "surface_hi", "surface_hst", "text", "subtext", "outline", "primary", "secondary", "tertiary", "error"] {
        s += &format!("  {k} = \"{}\",\n", g(p, k));
    }
    for (k, v) in [("comment", &sx.comment), ("keyword", &sx.keyword), ("func", &sx.func), ("string", &sx.string), ("number", &sx.number), ("typ", &sx.typ), ("constant", &sx.constant), ("warn", &sx.warn)] {
        s += &format!("  {k} = \"{v}\",\n");
    }
    s + "}\n"
}

/// `colors/serp.lua`: estático (aponta para a paleta gerada e a vigia).
pub fn nvim_colorscheme(palette_path: &Path) -> String {
    format!(
        r#"-- serp: colorscheme gerado pelo `serp` (não edite). Ative com:  vim.cmd.colorscheme("serp")
-- Segue a paleta do rice: ao trocar wallpaper/tema/claro-escuro, o nvim aberto recarrega sozinho.
local palette_file = "{}"
local function load()
  local ok, c = pcall(dofile, palette_file)
  return ok and c or nil
end
local function apply()
  local c = load()
  if not c then return end
  vim.cmd("highlight clear")
  if vim.fn.exists("syntax_on") == 1 then vim.cmd("syntax reset") end
  vim.o.termguicolors = true
  vim.o.background = c.dark and "dark" or "light"
  vim.g.colors_name = "serp"
  local hl = function(g, o) vim.api.nvim_set_hl(0, g, o) end
  local function bg(color) return color end
  hl("Normal", {{ fg = c.text, bg = c.bg }})
  hl("NormalNC", {{ fg = c.text, bg = c.bg }})
  hl("NormalFloat", {{ fg = c.text, bg = c.surface }})
  hl("FloatBorder", {{ fg = c.outline, bg = c.surface }})
  hl("FloatTitle", {{ fg = c.primary, bg = c.surface, bold = true }})
  hl("Cursor", {{ fg = c.bg, bg = c.primary }})
  hl("CursorLine", {{ bg = c.surface }})
  hl("CursorColumn", {{ bg = c.surface }})
  hl("ColorColumn", {{ bg = c.surface }})
  hl("LineNr", {{ fg = c.outline }})
  hl("CursorLineNr", {{ fg = c.primary, bold = true }})
  hl("SignColumn", {{ bg = c.bg }})
  hl("FoldColumn", {{ fg = c.outline, bg = c.bg }})
  hl("Folded", {{ fg = c.subtext, bg = c.surface }})
  hl("EndOfBuffer", {{ fg = c.bg }})
  hl("NonText", {{ fg = c.surface_hst }})
  hl("Whitespace", {{ fg = c.surface_hi }})
  hl("VertSplit", {{ fg = c.surface_hi }})
  hl("WinSeparator", {{ fg = c.surface_hi }})
  hl("StatusLine", {{ fg = c.text, bg = c.surface_hi }})
  hl("StatusLineNC", {{ fg = c.subtext, bg = c.surface }})
  hl("TabLine", {{ fg = c.subtext, bg = c.surface }})
  hl("TabLineSel", {{ fg = c.bg, bg = c.primary, bold = true }})
  hl("TabLineFill", {{ bg = c.surface }})
  hl("WinBar", {{ fg = c.subtext, bg = c.bg }})
  hl("Visual", {{ bg = c.surface_hst }})
  hl("VisualNOS", {{ bg = c.surface_hst }})
  hl("Search", {{ fg = c.bg, bg = c.warn }})
  hl("IncSearch", {{ fg = c.bg, bg = c.primary }})
  hl("CurSearch", {{ fg = c.bg, bg = c.primary }})
  hl("MatchParen", {{ fg = c.primary, bold = true, underline = true }})
  hl("Pmenu", {{ fg = c.text, bg = c.surface }})
  hl("PmenuSel", {{ fg = c.bg, bg = c.primary }})
  hl("PmenuSbar", {{ bg = c.surface_hi }})
  hl("PmenuThumb", {{ bg = c.outline }})
  hl("WildMenu", {{ fg = c.bg, bg = c.primary }})
  hl("Directory", {{ fg = c.secondary }})
  hl("Title", {{ fg = c.primary, bold = true }})
  hl("ErrorMsg", {{ fg = c.error, bold = true }})
  hl("WarningMsg", {{ fg = c.warn }})
  hl("MoreMsg", {{ fg = c.tertiary }})
  hl("Question", {{ fg = c.tertiary }})
  hl("SpecialKey", {{ fg = c.outline }})
  -- sintaxe clássica
  hl("Comment", {{ fg = c.comment, italic = true }})
  hl("Constant", {{ fg = c.constant }})
  hl("String", {{ fg = c.string }})
  hl("Character", {{ fg = c.string }})
  hl("Number", {{ fg = c.number }})
  hl("Boolean", {{ fg = c.number }})
  hl("Float", {{ fg = c.number }})
  hl("Identifier", {{ fg = c.text }})
  hl("Function", {{ fg = c.func }})
  hl("Statement", {{ fg = c.keyword }})
  hl("Conditional", {{ fg = c.keyword }})
  hl("Repeat", {{ fg = c.keyword }})
  hl("Label", {{ fg = c.keyword }})
  hl("Operator", {{ fg = c.subtext }})
  hl("Keyword", {{ fg = c.keyword }})
  hl("Exception", {{ fg = c.keyword }})
  hl("PreProc", {{ fg = c.secondary }})
  hl("Include", {{ fg = c.keyword }})
  hl("Define", {{ fg = c.keyword }})
  hl("Macro", {{ fg = c.secondary }})
  hl("Type", {{ fg = c.typ }})
  hl("StorageClass", {{ fg = c.keyword }})
  hl("Structure", {{ fg = c.typ }})
  hl("Typedef", {{ fg = c.typ }})
  hl("Special", {{ fg = c.secondary }})
  hl("SpecialChar", {{ fg = c.constant }})
  hl("Delimiter", {{ fg = c.subtext }})
  hl("Todo", {{ fg = c.bg, bg = c.warn, bold = true }})
  hl("Underlined", {{ underline = true }})
  hl("Error", {{ fg = c.error }})
  -- treesitter
  hl("@variable", {{ fg = c.text }})
  hl("@variable.builtin", {{ fg = c.error }})
  hl("@variable.parameter", {{ fg = c.text, italic = true }})
  hl("@property", {{ fg = c.secondary }})
  hl("@field", {{ fg = c.secondary }})
  hl("@constant", {{ fg = c.constant }})
  hl("@constant.builtin", {{ fg = c.number }})
  hl("@function", {{ fg = c.func }})
  hl("@function.builtin", {{ fg = c.func, italic = true }})
  hl("@function.call", {{ fg = c.func }})
  hl("@constructor", {{ fg = c.typ }})
  hl("@keyword", {{ fg = c.keyword }})
  hl("@keyword.return", {{ fg = c.keyword, italic = true }})
  hl("@string", {{ fg = c.string }})
  hl("@string.escape", {{ fg = c.constant }})
  hl("@type", {{ fg = c.typ }})
  hl("@type.builtin", {{ fg = c.typ, italic = true }})
  hl("@tag", {{ fg = c.keyword }})
  hl("@tag.attribute", {{ fg = c.func }})
  hl("@punctuation", {{ fg = c.subtext }})
  hl("@comment", {{ fg = c.comment, italic = true }})
  hl("@markup.heading", {{ fg = c.primary, bold = true }})
  hl("@markup.link", {{ fg = c.secondary, underline = true }})
  -- diagnósticos e LSP
  for kind, col in pairs({{ Error = c.error, Warn = c.warn, Info = c.secondary, Hint = c.tertiary, Ok = c.tertiary }}) do
    hl("Diagnostic" .. kind, {{ fg = col }})
    hl("DiagnosticVirtualText" .. kind, {{ fg = col }})
    hl("DiagnosticUnderline" .. kind, {{ undercurl = true, sp = col }})
  end
  hl("LspReferenceText", {{ bg = c.surface_hi }})
  hl("LspReferenceRead", {{ bg = c.surface_hi }})
  hl("LspReferenceWrite", {{ bg = c.surface_hi }})
  -- diff e git
  hl("DiffAdd", {{ bg = c.surface, fg = c.tertiary }})
  hl("DiffChange", {{ bg = c.surface, fg = c.warn }})
  hl("DiffDelete", {{ bg = c.surface, fg = c.error }})
  hl("DiffText", {{ bg = c.surface_hst }})
  hl("GitSignsAdd", {{ fg = c.tertiary }})
  hl("GitSignsChange", {{ fg = c.warn }})
  hl("GitSignsDelete", {{ fg = c.error }})
  hl("Added", {{ fg = c.tertiary }})
  hl("Changed", {{ fg = c.warn }})
  hl("Removed", {{ fg = c.error }})
end

apply()

-- hot-reload: quando o `serp apply` regrava a paleta, reaplica neste nvim
if not vim.g.serp_watching then
  local uv = vim.uv or vim.loop
  local w = uv.new_fs_event()
  if w then
    vim.g.serp_watching = true
    local pending = false
    w:start(palette_file, {{}}, vim.schedule_wrap(function()
      if pending or vim.g.colors_name ~= "serp" then return end
      pending = true
      vim.defer_fn(function()
        pending = false
        if vim.g.colors_name == "serp" then apply() end
      end, 80)
    end))
  end
end
"#,
        palette_path.display()
    )
}

// ───────────────────────── VS Code ─────────────────────────

pub fn vscode_theme(p: &Palette) -> Value {
    let sx = syntax(p);
    let (bg, sf, hi, hst, tx, sub, ol) = (g(p, "bg"), g(p, "surface"), g(p, "surface_hi"), g(p, "surface_hst"), g(p, "text"), g(p, "subtext"), g(p, "outline"));
    let (pr, se, te, er) = (g(p, "primary"), g(p, "secondary"), g(p, "tertiary"), g(p, "error"));
    let on_pr = g(p, "on_primary");
    let sel = mix(bg, pr, 0.25);
    let tok = |scope: Value, color: &str, style: &str| {
        let mut o = Map::new();
        o.insert("scope".into(), scope);
        let mut st = Map::new();
        st.insert("foreground".into(), json!(color));
        if !style.is_empty() {
            st.insert("fontStyle".into(), json!(style));
        }
        o.insert("settings".into(), Value::Object(st));
        Value::Object(o)
    };
    json!({
        "name": "Serp",
        "type": if is_light(p) { "light" } else { "dark" },
        "colors": {
            "editor.background": bg, "editor.foreground": tx,
            "editor.lineHighlightBackground": sf, "editor.selectionBackground": sel,
            "editor.inactiveSelectionBackground": mix(bg, pr, 0.12), "editor.findMatchBackground": mix(bg, sx.warn.as_str(), 0.45),
            "editorCursor.foreground": pr, "editorLineNumber.foreground": ol, "editorLineNumber.activeForeground": pr,
            "editorIndentGuide.background1": hi, "editorIndentGuide.activeBackground1": hst,
            "editorWhitespace.foreground": hi, "editorBracketMatch.border": pr, "editorBracketMatch.background": hi,
            "editorWidget.background": sf, "editorSuggestWidget.background": sf, "editorSuggestWidget.selectedBackground": hi,
            "editorHoverWidget.background": sf, "editorGroupHeader.tabsBackground": bg, "editorGroup.border": hi,
            "sideBar.background": sf, "sideBar.foreground": sub, "sideBarTitle.foreground": tx, "sideBarSectionHeader.background": bg,
            "activityBar.background": bg, "activityBar.foreground": pr, "activityBar.inactiveForeground": ol,
            "activityBarBadge.background": pr, "activityBarBadge.foreground": on_pr,
            "statusBar.background": sf, "statusBar.foreground": sub, "statusBar.noFolderBackground": sf,
            "titleBar.activeBackground": bg, "titleBar.activeForeground": sub, "titleBar.inactiveBackground": bg,
            "tab.activeBackground": bg, "tab.activeForeground": tx, "tab.inactiveBackground": sf, "tab.inactiveForeground": ol,
            "tab.activeBorderTop": pr, "tab.border": bg,
            "list.activeSelectionBackground": hi, "list.activeSelectionForeground": tx, "list.hoverBackground": sf,
            "list.inactiveSelectionBackground": sf, "list.highlightForeground": pr,
            "input.background": sf, "input.foreground": tx, "input.border": hi, "inputOption.activeBorder": pr,
            "button.background": pr, "button.foreground": on_pr, "button.hoverBackground": mix(pr, tx, 0.15),
            "focusBorder": pr, "foreground": tx, "descriptionForeground": ol, "errorForeground": er,
            "panel.background": bg, "panel.border": hi, "panelTitle.activeForeground": tx, "panelTitle.activeBorder": pr,
            "terminal.background": bg, "terminal.foreground": tx, "terminalCursor.foreground": pr,
            "terminal.ansiRed": er, "terminal.ansiGreen": te, "terminal.ansiBlue": se, "terminal.ansiMagenta": pr,
            "terminal.ansiYellow": sx.warn, "terminal.ansiCyan": sx.typ,
            "scrollbarSlider.background": mix(bg, tx, 0.12), "scrollbarSlider.hoverBackground": mix(bg, tx, 0.2),
            "badge.background": hi, "badge.foreground": tx, "progressBar.background": pr,
            "gitDecoration.modifiedResourceForeground": sx.warn, "gitDecoration.untrackedResourceForeground": te,
            "gitDecoration.deletedResourceForeground": er, "gitDecoration.conflictingResourceForeground": er,
            "editorError.foreground": er, "editorWarning.foreground": sx.warn, "editorInfo.foreground": se,
            "menu.background": sf, "menu.foreground": tx, "menu.selectionBackground": hi,
            "peekViewEditor.background": sf, "peekViewResult.background": bg, "peekViewTitle.background": sf,
        },
        "tokenColors": [
            tok(json!(["comment", "punctuation.definition.comment"]), &sx.comment, "italic"),
            tok(json!(["keyword", "storage", "storage.type", "keyword.control"]), &sx.keyword, ""),
            tok(json!(["string", "string.quoted"]), &sx.string, ""),
            tok(json!(["constant.numeric", "constant.language"]), &sx.number, ""),
            tok(json!(["constant", "support.constant"]), &sx.constant, ""),
            tok(json!(["entity.name.function", "support.function", "meta.function-call"]), &sx.func, ""),
            tok(json!(["entity.name.type", "entity.name.class", "support.type", "support.class"]), &sx.typ, ""),
            tok(json!(["variable", "variable.other"]), &sx.fg, ""),
            tok(json!(["variable.parameter"]), &sx.fg, "italic"),
            tok(json!(["variable.other.property", "support.type.property-name", "meta.object-literal.key"]), &sx.func, ""),
            tok(json!(["keyword.operator", "punctuation"]), g(p, "subtext"), ""),
            tok(json!(["entity.name.tag"]), &sx.keyword, ""),
            tok(json!(["entity.other.attribute-name"]), &sx.func, "italic"),
            tok(json!(["markup.heading", "entity.name.section"]), &sx.keyword, "bold"),
            tok(json!(["markup.bold"]), &sx.fg, "bold"),
            tok(json!(["markup.italic"]), &sx.fg, "italic"),
            tok(json!(["markup.underline.link", "string.other.link"]), &sx.func, "underline"),
            tok(json!(["invalid"]), &sx.error, ""),
        ],
    })
}

pub fn vscode_package() -> Value {
    json!({
        "name": "serp-theme", "displayName": "Serp", "description": "Tema gerado pelo serp a partir da paleta do rice",
        "version": "1.0.0", "publisher": "serp", "engines": { "vscode": "^1.60.0" }, "categories": ["Themes"],
        "contributes": { "themes": [{ "label": "Serp", "uiTheme": "vs-dark", "path": "./themes/serp-color-theme.json" }] }
    })
}

/// Mescla chaves nossas em um settings.json (JSON estrito). `None` se o arquivo tem comentários/lixo.
pub fn merge_json_settings(existing: &str, set: &[(&str, Value)]) -> Option<String> {
    let mut v: Value = if existing.trim().is_empty() { json!({}) } else { serde_json::from_str(existing).ok()? };
    let o = v.as_object_mut()?;
    for (k, val) in set {
        o.insert((*k).to_string(), val.clone());
    }
    serde_json::to_string_pretty(&v).ok()
}

// ───────────────────────── Qt ─────────────────────────

fn argb(h: &str) -> String {
    format!("#ff{}", h.trim_start_matches('#'))
}

/// Esquema de cores do qt5ct/qt6ct (21 papéis, na ordem do Qt: WindowText, Button, Light, Midlight, Dark, Mid,
/// Text, BrightText, ButtonText, Base, Window, Shadow, Highlight, HighlightedText, Link, LinkVisited,
/// AlternateBase, NoRole, ToolTipBase, ToolTipText, PlaceholderText).
pub fn qt_scheme(p: &Palette) -> String {
    let (bg, sf, hi, tx, sub, ol, pr, se) = (g(p, "bg"), g(p, "surface"), g(p, "surface_hi"), g(p, "text"), g(p, "subtext"), g(p, "outline"), g(p, "primary"), g(p, "secondary"));
    let on_pr = g(p, "on_primary");
    let light = mix(sf, tx, 0.3);
    let dark = mix(bg, "#000000", 0.4);
    let active = [tx, sf, &light, hi, &dark, ol, tx, tx, tx, bg, sf, "#000000", pr, on_pr, se, pr, hi, "#000000", sf, tx, ol];
    let disabled: Vec<String> = active.iter().enumerate().map(|(i, c)| if matches!(i, 0 | 6 | 8) { ol.to_string() } else { c.to_string() }).collect();
    let _ = sub;
    let fmt = |v: Vec<String>| v.iter().map(|c| argb(c)).collect::<Vec<_>>().join(", ");
    let act: Vec<String> = active.iter().map(|s| s.to_string()).collect();
    format!("[ColorScheme]\nactive_colors={}\ndisabled_colors={}\ninactive_colors={}\n", fmt(act.clone()), fmt(disabled), fmt(act))
}

/// Define `key=value` em `[section]` de um .ini, preservando o resto.
pub fn ini_set(text: &str, section: &str, key: &str, value: &str) -> String {
    let header = format!("[{section}]");
    let mut out: Vec<String> = vec![];
    let (mut in_sec, mut done, mut found_sec) = (false, false, false);
    for l in text.lines() {
        let t = l.trim();
        if t.starts_with('[') && t.ends_with(']') {
            if in_sec && !done {
                out.push(format!("{key}={value}"));
                done = true;
            }
            in_sec = t == header;
            found_sec |= in_sec;
        } else if in_sec && t.split('=').next().map(str::trim) == Some(key) {
            out.push(format!("{key}={value}"));
            done = true;
            continue;
        }
        out.push(l.to_string());
    }
    if found_sec && !done {
        out.push(format!("{key}={value}"));
    } else if !found_sec {
        if out.last().is_some_and(|l| !l.is_empty()) {
            out.push(String::new());
        }
        out.push(header);
        out.push(format!("{key}={value}"));
    }
    out.join("\n") + "\n"
}

// ───────────────────────── fontes de código ─────────────────────────

/// Famílias conhecidas por ter ligaduras (o fontconfig não informa isso de forma confiável).
const LIGATURE_FAMILIES: &[&str] = &[
    "jetbrains mono", "jetbrainsmono", "fira code", "firacode", "cascadia", "iosevka", "victor mono", "hasklig", "hasklug",
    "monaspace", "juliamono", "maple mono", "geist mono", "recursive", "commit mono", "fantasque", "lilex", "mononoki", "ibm plex mono",
];

pub fn has_ligatures(family: &str) -> bool {
    let f = family.to_lowercase();
    // "NL" = variante sem ligaduras (ex.: JetBrainsMonoNL)
    if f.contains("mononl") || f.contains(" nl ") || f.ends_with(" nl") {
        return false;
    }
    LIGATURE_FAMILIES.iter().any(|k| f.contains(k))
}

// ───────────────────────── instalação ─────────────────────────

fn write_if_changed(p: &Path, content: &str) -> bool {
    if std::fs::read_to_string(p).map(|o| o == content).unwrap_or(false) {
        return false;
    }
    if let Some(d) = p.parent() {
        let _ = std::fs::create_dir_all(d);
    }
    std::fs::write(p, content).is_ok()
}

fn backup_once(p: &Path) {
    let bak = PathBuf::from(format!("{}.serp-bak", p.display()));
    if p.exists() && !bak.exists() {
        let _ = std::fs::copy(p, bak);
    }
}

fn gset(schema: &str, key: &str, val: &str) {
    let _ = Command::new("gsettings").args(["set", schema, key, val]).stdout(Stdio::null()).stderr(Stdio::null()).status();
}

fn gget(schema: &str, key: &str) -> String {
    Command::new("gsettings").args(["get", schema, key]).stderr(Stdio::null()).output().map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string()).unwrap_or_default()
}

fn theme_installed(name: &str) -> bool {
    let home = dirs::home_dir().unwrap_or_default();
    [home.join(".themes").join(name), home.join(".local/share/themes").join(name), PathBuf::from("/usr/share/themes").join(name)].iter().any(|p| p.is_dir())
}

/// Gera/atualiza os arquivos nas ferramentas e sincroniza claro/escuro. Devolve os nomes do que mudou.
pub fn install(s: &Settings, pal: &Palette) -> Vec<&'static str> {
    let mut changed = vec![];
    let home = dirs::home_dir().unwrap_or_default();
    let t = &s.apps_theme;
    let light = is_light(pal);

    if t.nvim {
        let pf = paths::root().join("generated/nvim-palette.lua");
        let a = write_if_changed(&pf, &nvim_palette(pal));
        let b = write_if_changed(&home.join(".config/nvim/colors/serp.lua"), &nvim_colorscheme(&pf));
        if a || b {
            changed.push("nvim");
        }
    }
    if t.vscode {
        let theme = serde_json::to_string_pretty(&vscode_theme(pal)).unwrap_or_default();
        let pkg = serde_json::to_string_pretty(&vscode_package()).unwrap_or_default();
        let mut any = false;
        for dir in [".vscode", ".vscode-oss"] {
            if !home.join(dir).is_dir() {
                continue;
            }
            let ext = home.join(dir).join("extensions/serp.serp-theme-1.0.0");
            let mut pk: Value = serde_json::from_str(&pkg).unwrap_or(json!({}));
            pk["contributes"]["themes"][0]["uiTheme"] = json!(if light { "vs" } else { "vs-dark" });
            any |= write_if_changed(&ext.join("package.json"), &serde_json::to_string_pretty(&pk).unwrap_or_default());
            any |= write_if_changed(&ext.join("themes/serp-color-theme.json"), &theme);
        }
        if any {
            changed.push("vscode");
        }
        // configurações do editor (só chaves nossas, JSON estrito, com backup)
        let mut keys: Vec<(&str, Value)> = vec![];
        if t.vscode_activate {
            keys.push(("workbench.colorTheme", json!("Serp")));
        }
        if t.vscode_fonts {
            keys.push(("editor.fontFamily", json!(format!("'{}', monospace", s.fonts.mono))));
            keys.push(("editor.fontSize", json!(s.fonts.mono_size + 1)));
            keys.push(("editor.fontLigatures", json!(s.fonts.ligatures)));
            keys.push(("terminal.integrated.fontFamily", json!(format!("'{}'", s.fonts.mono))));
        }
        if !keys.is_empty() {
            for dir in [".config/Code/User", ".config/Code - OSS/User", ".config/VSCodium/User"] {
                let d = home.join(dir);
                if !d.is_dir() {
                    continue;
                }
                let f = d.join("settings.json");
                let cur = std::fs::read_to_string(&f).unwrap_or_default();
                if let Some(new) = merge_json_settings(&cur, &keys) {
                    if new.trim() != cur.trim() {
                        backup_once(&f);
                        if std::fs::write(&f, new).is_ok() {
                            changed.push("vscode-settings");
                        }
                    }
                }
            }
        }
    }
    if t.qt {
        let scheme = qt_scheme(pal);
        for tool in ["qt5ct", "qt6ct"] {
            let base = home.join(".config").join(tool);
            if !base.is_dir() {
                continue;
            }
            let sf = base.join("colors/serp.conf");
            let a = write_if_changed(&sf, &scheme);
            let conf = base.join(format!("{tool}.conf"));
            let cur = std::fs::read_to_string(&conf).unwrap_or_default();
            let mut new = ini_set(&cur, "Appearance", "custom_palette", "true");
            new = ini_set(&new, "Appearance", "color_scheme_path", &sf.display().to_string());
            new = ini_set(&new, "Appearance", "style", "Fusion");
            if new.trim() != cur.trim() {
                backup_once(&conf);
                let _ = std::fs::write(&conf, new);
            }
            if a {
                changed.push("qt");
            }
        }
    }
    if t.gtk_sync {
        let want = if light { "'prefer-light'" } else { "'prefer-dark'" };
        if gget("org.gnome.desktop.interface", "color-scheme") != want {
            gset("org.gnome.desktop.interface", "color-scheme", want);
            changed.push("gtk");
        }
        let cur = gget("org.gnome.desktop.interface", "gtk-theme");
        if cur.contains("adw-gtk3") {
            let name = if light { "adw-gtk3" } else { "adw-gtk3-dark" };
            if theme_installed(name) && cur != format!("'{name}'") {
                gset("org.gnome.desktop.interface", "gtk-theme", name);
            }
        }
    }
    changed
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pal(bg: &str) -> Palette {
        let mut p = Palette::new();
        for (k, v) in [("bg", bg), ("surface", "#313244"), ("surface_hi", "#45475a"), ("surface_hst", "#585b70"), ("text", "#cdd6f4"), ("subtext", "#a6adc8"), ("outline", "#6c7086"), ("primary", "#cba6f7"), ("secondary", "#89b4fa"), ("tertiary", "#a6e3a1"), ("error", "#f38ba8"), ("on_primary", "#181825")] {
            p.insert(k.into(), v.into());
        }
        p
    }

    #[test]
    fn claro_ou_escuro() {
        assert!(!is_light(&pal("#181825")));
        assert!(is_light(&pal("#eff1f5")));
    }

    #[test]
    fn mistura_de_cores() {
        assert_eq!(mix("#000000", "#ffffff", 0.5), "#808080");
        assert_eq!(mix("#102030", "#102030", 0.7), "#102030");
    }

    #[test]
    fn nvim_tem_paleta_e_vigia() {
        let p = nvim_palette(&pal("#181825"));
        assert!(p.contains("dark = true") && p.contains("bg = \"#181825\""));
        let c = nvim_colorscheme(Path::new("/x/p.lua"));
        assert!(c.contains("local palette_file = \"/x/p.lua\"") && c.contains("fs_event") && c.contains("colors_name = \"serp\""));
        // chaves do Lua balanceadas
        assert_eq!(c.matches('{').count(), c.matches('}').count());
    }

    #[test]
    fn vscode_json_valido() {
        let t = vscode_theme(&pal("#181825"));
        assert_eq!(t["type"], "dark");
        assert_eq!(t["colors"]["editor.background"], "#181825");
        assert!(t["tokenColors"].as_array().unwrap().len() > 10);
        assert_eq!(vscode_theme(&pal("#eff1f5"))["type"], "light");
    }

    #[test]
    fn mescla_settings_json() {
        let r = merge_json_settings("{\"a\":1}", &[("b", json!(2))]).unwrap();
        let v: Value = serde_json::from_str(&r).unwrap();
        assert_eq!((v["a"].as_i64(), v["b"].as_i64()), (Some(1), Some(2)));
        assert!(merge_json_settings("{\n // comentário\n \"a\": 1 }", &[]).is_none());
        assert!(merge_json_settings("", &[("x", json!(true))]).is_some());
    }

    #[test]
    fn qt_com_21_papeis() {
        let q = qt_scheme(&pal("#181825"));
        for l in q.lines().filter(|l| l.contains("_colors=")) {
            assert_eq!(l.split('=').nth(1).unwrap().split(", ").count(), 21, "{l}");
        }
        assert!(q.starts_with("[ColorScheme]"));
    }

    #[test]
    fn ini_preserva_e_define() {
        let t = "[Appearance]\nicon_theme=Adwaita\nstyle=Breeze\n\n[Other]\nx=1\n";
        let r = ini_set(t, "Appearance", "style", "Fusion");
        assert!(r.contains("style=Fusion") && r.contains("icon_theme=Adwaita") && r.contains("[Other]\nx=1"));
        let r2 = ini_set(t, "Appearance", "custom_palette", "true");
        assert!(r2.find("custom_palette=true").unwrap() < r2.find("[Other]").unwrap());
        assert!(ini_set("", "Appearance", "k", "v").contains("[Appearance]\nk=v"));
        // idempotente
        assert_eq!(ini_set(&r, "Appearance", "style", "Fusion"), r);
    }

    #[test]
    fn ligaduras_por_familia() {
        assert!(has_ligatures("JetBrainsMono Nerd Font"));
        assert!(has_ligatures("Fira Code"));
        assert!(!has_ligatures("JetBrainsMonoNL Nerd Font"));
        assert!(!has_ligatures("DejaVu Sans Mono"));
    }
}
