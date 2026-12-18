// SPDX-License-Identifier: MIT
// Copyright (c) 2026 Nori contributors
//! Revisar e desfazer edições do configurador: diferença campo a campo entre dois estados (para `:diff`, `:history` e para rotular o
//! histórico), histórico em memória com limite (desfazer/refazer) e a verificação `:check` — sem escrever arquivo nem rodar comando.
use crate::config::Settings;
use crate::schema::{self, SECTIONS};
use serde_json::Value;
use std::collections::BTreeMap;

/// Quantas operações o histórico guarda (as mais antigas saem primeiro).
pub const MAX_HISTORY: usize = 100;

#[derive(Clone, Debug, PartialEq)]
pub struct Change {
    pub path: String,
    pub section: String,
    pub old: Option<Value>,
    pub new: Option<Value>,
}

fn flatten(prefix: &str, v: &Value, out: &mut BTreeMap<String, Value>) {
    match v {
        Value::Object(m) if !m.is_empty() => {
            for (k, x) in m {
                flatten(&if prefix.is_empty() { k.clone() } else { format!("{prefix}.{k}") }, x, out);
            }
        }
        _ => {
            out.insert(prefix.to_string(), v.clone());
        }
    }
}

fn section_of(path: &str) -> String {
    if let Some(sec) = SECTIONS.iter().find(|sec| sec.fields.iter().any(|f| f.path == path)) {
        return sec.name.to_string();
    }
    match path.split('.').next().unwrap_or("") {
        "keybinds" => "Atalhos".into(),
        "autostart" => "Autostart".into(),
        "rules" => "Regras de apps".into(),
        "monitors" => "Monitores".into(),
        o => o.to_string(),
    }
}

/// Tudo o que mudou de `a` para `b`, por caminho (`secao.campo`). Listas (autostart, regras, monitores) contam como UMA propriedade.
pub fn diff(a: &Settings, b: &Settings) -> Vec<Change> {
    let (mut fa, mut fb) = (BTreeMap::new(), BTreeMap::new());
    flatten("", &a.to_value(), &mut fa);
    flatten("", &b.to_value(), &mut fb);
    let mut out = vec![];
    for k in fa.keys().chain(fb.keys()).collect::<std::collections::BTreeSet<_>>() {
        let (x, y) = (fa.get(k), fb.get(k));
        if x != y && !(matches!(x, None | Some(Value::Null)) && matches!(y, None | Some(Value::Null))) {
            out.push(Change { path: k.clone(), section: section_of(k), old: x.cloned(), new: y.cloned() });
        }
    }
    out
}

/// Campos cujo valor não deve aparecer em tela nem em log (chaves de API, localização…): mostrados como «•••».
pub fn is_private(path: &str) -> bool {
    let p = path.to_lowercase();
    ["key", "token", "secret", "password", "senha", "location", "city", "cidade", "lat", "lon", "api", "autostart", "hook"].iter().any(|w| p.contains(w))
}

pub fn show(path: &str, v: &Option<Value>) -> String {
    let Some(v) = v else { return "(ausente)".into() };
    if is_private(path) {
        return "•••".into();
    }
    match v {
        Value::String(s) if s.is_empty() => "(vazio)".into(),
        Value::String(s) => s.clone(),
        Value::Array(a) => format!("({} item(ns))", a.len()),
        o => o.to_string(),
    }
}

impl Change {
    pub fn line(&self) -> String {
        format!("{} · {}: {} → {}", self.section, self.path, show(&self.path, &self.old), show(&self.path, &self.new))
    }
    /// Volta SÓ esta propriedade ao valor antigo.
    pub fn revert(&self, s: &mut Settings) -> anyhow::Result<()> {
        let mut root = s.to_value();
        let parts: Vec<&str> = self.path.split('.').collect();
        let (last, parents) = parts.split_last().ok_or_else(|| anyhow::anyhow!("caminho vazio"))?;
        let mut cur = &mut root;
        for p in parents {
            cur = cur.get_mut(*p).ok_or_else(|| anyhow::anyhow!("seção sumiu: {p}"))?;
        }
        let obj = cur.as_object_mut().ok_or_else(|| anyhow::anyhow!("não é uma seção"))?;
        match &self.old {
            Some(v) => {
                obj.insert((*last).to_string(), v.clone());
            }
            None => {
                obj.remove(*last);
            }
        }
        *s = serde_json::from_value(root)?;
        Ok(())
    }
}

/// Rótulo curto de uma operação (para o histórico e a barra de status).
pub fn label(changes: &[Change]) -> String {
    match changes {
        [] => "sem mudança".into(),
        [c] => c.line(),
        [c, ..] => format!("{} alterações (ex.: {})", changes.len(), c.path),
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Snap {
    pub s: Settings,
    pub wall: Option<String>,
}

#[derive(Clone, Debug)]
pub struct Entry {
    pub label: String,
    pub before: Snap,
    pub after: Snap,
}

/// Desfazer/refazer em memória. Cada ENTRADA é uma operação do usuário (um campo, um preset, a troca de dois atalhos…).
#[derive(Default)]
pub struct History {
    pub undo: Vec<Entry>,
    pub redo: Vec<Entry>,
}

impl History {
    pub fn push(&mut self, e: Entry) {
        self.redo.clear(); // edição nova depois de desfazer: só a sequência de refazer some
        self.undo.push(e);
        if self.undo.len() > MAX_HISTORY {
            self.undo.remove(0);
        }
    }
    pub fn undo(&mut self) -> Option<(Snap, String)> {
        let e = self.undo.pop()?;
        let r = (e.before.clone(), e.label.clone());
        self.redo.push(e);
        Some(r)
    }
    pub fn redo(&mut self) -> Option<(Snap, String)> {
        let e = self.redo.pop()?;
        let r = (e.after.clone(), e.label.clone());
        self.undo.push(e);
        Some(r)
    }
    pub fn clear(&mut self) {
        self.undo.clear();
        self.redo.clear();
    }
}

// ───────────────────────── :check ─────────────────────────
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Level {
    Error,
    Warn,
    Info,
}

pub fn in_path(cmd: &str) -> bool {
    std::env::var_os("PATH").is_some_and(|p| std::env::split_paths(&p).any(|d| d.join(cmd).is_file()))
}

/// Programa que cada recurso precisa: (caminho do campo, valor que liga o recurso, comando, o que fazer).
const NEEDS_TOOL: [(&str, &str, &str, &str); 6] = [
    ("theme.matugen", "true", "matugen", "instale o matugen (`./install.sh --component nucleo --deps`) ou desligue theme.matugen para usar o tema fixo"),
    ("clipboard.enabled", "true", "xclip", "instale o xclip ou desligue o histórico do clipboard"),
    ("night.enabled", "true", "redshift", "instale o redshift ou desligue o modo noturno"),
    ("battery.warn", "true", "notify-send", "instale libnotify (notify-send) ou desligue o aviso de bateria"),
    ("weather.enabled", "true", "curl", "o clima usa HTTP interno; sem rede o módulo mostra 'indisponível' (nada a instalar)"),
    ("lock.enabled", "true", "i3lock", "instale o i3lock (plano B do bloqueio) ou use só o bloqueio do Nori"),
];

/// Valida tipos, faixas, dependências e conflitos SEM escrever arquivos nem rodar comandos (só consulta o PATH).
pub fn check(s: &Settings, saved: &Settings) -> Vec<(Level, String)> {
    let mut out = vec![];
    let before: std::collections::HashSet<String> = saved.validate().into_iter().collect();
    for e in s.validate() {
        let nota = if before.contains(&e) { " (já estava assim antes das suas edições)" } else { "" };
        out.push((Level::Error, format!("{e}{nota}")));
    }
    // atalhos: colisões e sintaxe que não é analisada
    let mut seen = std::collections::HashSet::new();
    for b in crate::keybinds::BINDS {
        for c in crate::keybinds::conflicts_detail(s, b.id) {
            let par = if b.id < c.id { (b.id, c.id) } else { (c.id, b.id) };
            if seen.insert(par) {
                out.push((Level::Error, format!("atalhos em conflito: «{}» ({}) e «{}» ({}) usam {}", b.desc, b.id, c.desc, c.id, c.combo)));
            }
        }
    }
    for id in crate::keybinds::unanalyzable(s) {
        out.push((Level::Warn, format!("o atalho {id} usa sintaxe avançada: o Nori não analisa colisões nele")));
    }
    // dependências: o que você mudou mas está inativo porque o campo-pai está desligado
    for ch in diff(saved, s) {
        if let Some((sec, f)) = SECTIONS.iter().find_map(|sec| sec.fields.iter().find(|f| f.path == ch.path).map(|f| (sec, f))) {
            if let Some((p, v)) = f.needs {
                if s.get(p).as_deref() != Some(v) {
                    let pai = SECTIONS.iter().flat_map(|x| x.fields.iter().map(move |f2| (x, f2))).find(|(_, f2)| f2.path == p);
                    let onde = pai.map(|(x, f2)| format!("aba {} → «{}»", x.name, f2.label.trim())).unwrap_or_else(|| p.to_string());
                    out.push((Level::Warn, format!("«{}» (aba {}) foi alterado, mas está INATIVO: precisa de {p} = {v}. Para resolver, mude {onde}", f.label.trim(), sec.name)));
                }
            }
        }
    }
    for (p, v, cmd, fix) in NEEDS_TOOL {
        if s.get(p).as_deref() == Some(v) && !in_path(cmd) {
            out.push((Level::Warn, format!("{p} está ligado mas «{cmd}» não está instalado: {fix}")));
        }
    }
    if out.iter().all(|(l, _)| *l == Level::Info) {
        out.push((Level::Info, "tudo certo: tipos, faixas, dependências e atalhos conferem".into()));
    }
    let _ = schema::tab_count; // (o esquema é a fonte da verdade dos limites)
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn with(path: &str, v: &str) -> Settings {
        let mut s = Settings::default();
        s.set(path, v).unwrap();
        s
    }

    #[test]
    fn diff_mostra_secao_propriedade_antigo_e_novo() {
        let a = Settings::default();
        let b = with("bar.position", "top");
        let d = diff(&a, &b);
        assert_eq!(d.len(), 1, "{d:?}");
        assert_eq!(d[0].path, "bar.position");
        assert!(!d[0].section.is_empty());
        let l = d[0].line();
        assert!(l.contains("bar.position") && l.contains("→") && l.contains("top"), "{l}");
        assert!(diff(&a, &a).is_empty());
    }

    #[test]
    fn desfazer_um_item_nao_mexe_nos_outros() {
        let mut b = with("bar.position", "top");
        b.set("bar.width", "40").unwrap();
        let d = diff(&Settings::default(), &b);
        assert_eq!(d.len(), 2);
        let c = d.iter().find(|c| c.path == "bar.position").unwrap().clone();
        c.revert(&mut b).unwrap();
        assert_eq!(b.bar.position, Settings::default().bar.position);
        assert_eq!(b.bar.width, 40, "o outro item continua");
    }

    #[test]
    fn campos_privados_ficam_ocultos() {
        let mut b = Settings::default();
        b.weather.location = "Rua Secreta, Cidade X".into();
        let d = diff(&Settings::default(), &b);
        let l = d.iter().find(|c| c.path == "weather.location").unwrap().line();
        assert!(!l.contains("Secreta") && l.contains("•••"), "{l}");
        assert!(is_private("weather.api_key") && is_private("autostart") && !is_private("bar.position"));
    }

    #[test]
    fn historico_agrupa_limita_e_refazer_some_depois_de_edicao_nova() {
        let snap = |p: &str| Snap { s: with("bar.position", p), wall: None };
        let mut h = History::default();
        h.push(Entry { label: "a".into(), before: snap("left"), after: snap("top") });
        h.push(Entry { label: "b".into(), before: snap("top"), after: snap("right") });
        let (s, l) = h.undo().unwrap();
        assert_eq!((s.s.bar.position.as_str(), l.as_str()), ("top", "b"));
        assert_eq!(h.redo.len(), 1);
        h.push(Entry { label: "c".into(), before: snap("top"), after: snap("bottom") });
        assert!(h.redo.is_empty(), "nova edição limpa só o refazer");
        assert_eq!(h.undo.len(), 2, "o desfazer continua");
        for i in 0..MAX_HISTORY + 20 {
            h.push(Entry { label: i.to_string(), before: snap("left"), after: snap("top") });
        }
        assert_eq!(h.undo.len(), MAX_HISTORY, "limite documentado");
        assert_eq!(h.undo.last().unwrap().label, (MAX_HISTORY + 19).to_string(), "as mais antigas saem");
    }

    #[test]
    fn check_explica_dependencia_indisponivel_e_atalho_em_conflito() {
        let saved = Settings::default();
        let mut s = saved.clone();
        s.set("weather.location", "Curitiba").unwrap(); // precisa de weather.enabled = true (desligado por padrão)
        let r = check(&s, &saved);
        assert!(r.iter().any(|(l, m)| *l == Level::Warn && m.contains("INATIVO") && m.contains("weather.enabled")), "{r:?}");
        s.keybinds.insert("terminal".into(), "super + ctrl + p".into());
        let r = check(&s, &saved);
        assert!(r.iter().any(|(l, m)| *l == Level::Error && m.contains("em conflito") && m.contains("terminal")), "{r:?}");
        let ok = check(&saved, &saved);
        assert!(ok.iter().all(|(l, _)| *l != Level::Error), "{ok:?}");
    }
}
