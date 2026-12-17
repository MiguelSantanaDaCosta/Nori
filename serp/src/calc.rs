// SPDX-License-Identifier: MIT
// Copyright (c) 2026 Nori contributors
//! Calculadora do launcher: modo "script" do rofi (`serp calc rofi`) com histórico. Usa o `qalc` (unidades, moedas,
//! funções) quando existe e, senão, um avaliador próprio (+ - * / ^ % parênteses, pi, e, sqrt, sin, cos, tan, ln, log, abs).
use anyhow::{Result, anyhow, bail};
use std::io::Write;
use std::process::{Command, Stdio};

// ───────────────────────── avaliador próprio ─────────────────────────

struct P<'a> {
    s: &'a [u8],
    i: usize,
}

impl P<'_> {
    fn ws(&mut self) {
        while self.s.get(self.i).is_some_and(|c| c.is_ascii_whitespace()) {
            self.i += 1;
        }
    }
    fn eat(&mut self, c: u8) -> bool {
        self.ws();
        if self.s.get(self.i) == Some(&c) {
            self.i += 1;
            true
        } else {
            false
        }
    }
    fn expr(&mut self) -> Result<f64> {
        let mut v = self.term()?;
        loop {
            if self.eat(b'+') {
                v += self.term()?;
            } else if self.eat(b'-') {
                v -= self.term()?;
            } else {
                return Ok(v);
            }
        }
    }
    fn term(&mut self) -> Result<f64> {
        let mut v = self.unary()?;
        loop {
            self.ws();
            if self.s.get(self.i) == Some(&b'*') && self.s.get(self.i + 1) == Some(&b'*') {
                self.i += 2;
                let e = self.unary()?;
                v = v.powf(e);
            } else if self.eat(b'*') || self.eat(b'x') {
                v *= self.unary()?;
            } else if self.eat(b'/') {
                let d = self.unary()?;
                if d == 0.0 {
                    bail!("divisão por zero");
                }
                v /= d;
            } else if self.eat(b'%') {
                let d = self.unary()?;
                if d == 0.0 {
                    bail!("divisão por zero");
                }
                v %= d;
            } else {
                return Ok(v);
            }
        }
    }
    fn unary(&mut self) -> Result<f64> {
        if self.eat(b'-') {
            return Ok(-self.unary()?);
        }
        if self.eat(b'+') {
            return self.unary();
        }
        self.power()
    }
    fn power(&mut self) -> Result<f64> {
        let b = self.atom()?;
        if self.eat(b'^') {
            let e = self.unary()?; // associa à direita
            return Ok(b.powf(e));
        }
        Ok(b)
    }
    fn atom(&mut self) -> Result<f64> {
        self.ws();
        if self.eat(b'(') {
            let v = self.expr()?;
            if !self.eat(b')') {
                bail!("falta fechar o parêntese");
            }
            return Ok(v);
        }
        let st = self.i;
        if self.s.get(self.i).is_some_and(|c| c.is_ascii_digit() || *c == b'.' || *c == b',') {
            while self.s.get(self.i).is_some_and(|c| c.is_ascii_digit() || *c == b'.' || *c == b',') {
                self.i += 1;
            }
            return std::str::from_utf8(&self.s[st..self.i])?.replace(',', ".").parse().map_err(|_| anyhow!("número inválido"));
        }
        while self.s.get(self.i).is_some_and(|c| c.is_ascii_alphabetic()) {
            self.i += 1;
        }
        let name = std::str::from_utf8(&self.s[st..self.i])?.to_lowercase();
        match name.as_str() {
            "" => bail!("expressão incompleta"),
            "pi" => Ok(std::f64::consts::PI),
            "e" => Ok(std::f64::consts::E),
            f => {
                if !self.eat(b'(') {
                    bail!("'{f}' desconhecido");
                }
                let a = self.expr()?;
                if !self.eat(b')') {
                    bail!("falta fechar o parêntese");
                }
                Ok(match f {
                    "sqrt" | "raiz" => a.sqrt(),
                    "sin" | "sen" => a.to_radians().sin(),
                    "cos" => a.to_radians().cos(),
                    "tan" => a.to_radians().tan(),
                    "ln" => a.ln(),
                    "log" => a.log10(),
                    "abs" => a.abs(),
                    "round" => a.round(),
                    _ => bail!("função '{f}' desconhecida"),
                })
            }
        }
    }
}

pub fn fmt(v: f64) -> String {
    if v.is_nan() || v.is_infinite() {
        return "indefinido".into();
    }
    if v.fract() == 0.0 && v.abs() < 1e15 {
        return format!("{}", v as i64);
    }
    let s = format!("{v:.10}");
    s.trim_end_matches('0').trim_end_matches('.').to_string()
}

pub fn eval_builtin(expr: &str) -> Result<String> {
    let mut p = P { s: expr.as_bytes(), i: 0 };
    let v = p.expr()?;
    p.ws();
    if p.i != p.s.len() {
        bail!("não entendi '{}'", &expr[p.i..]);
    }
    Ok(fmt(v))
}

/// qalc se existir (unidades/moedas/funções), senão o avaliador próprio.
pub fn eval(expr: &str) -> Result<String> {
    let expr = expr.trim();
    if expr.is_empty() {
        bail!("vazio");
    }
    // o qalc entende qualquer palavra como unidade ("banana" vira micrômetros^8): só aceita o que parece conta
    let low = expr.to_lowercase();
    if !expr.chars().any(|c| c.is_ascii_digit()) && !low.split(|c: char| !c.is_alphabetic()).any(|w| w == "pi" || w == "e") {
        bail!("isso não parece uma conta");
    }
    let norm = |t: &str| t.chars().filter(|c| !c.is_whitespace()).collect::<String>();
    if let Ok(o) = Command::new("qalc").args(["-t", expr]).stdin(Stdio::null()).stderr(Stdio::null()).output() {
        let t = String::from_utf8_lossy(&o.stdout).trim().to_string();
        // o qalc devolve a própria entrada quando não entende, ou avisos entre linhas: cai no avaliador próprio
        if o.status.success() && !t.is_empty() && !t.contains('\n') && norm(&t) != norm(expr) && !t.to_lowercase().contains("error") {
            return Ok(t.trim_start_matches("= ").to_string());
        }
    }
    eval_builtin(expr)
}

// ───────────────────────── histórico e modo rofi ─────────────────────────

fn history_file() -> std::path::PathBuf {
    dirs::home_dir().unwrap_or_default().join(".local/share/bspwm-serp/calc-history")
}

fn load_history() -> Vec<String> {
    std::fs::read_to_string(history_file()).unwrap_or_default().lines().map(String::from).filter(|l| l.contains(" = ")).collect()
}

fn push_history(entry: &str) {
    let mut h = load_history();
    h.retain(|x| x != entry);
    h.insert(0, entry.to_string());
    h.truncate(40);
    let f = history_file();
    if let Some(d) = f.parent() {
        let _ = std::fs::create_dir_all(d);
    }
    let _ = std::fs::write(&f, h.join("\n"));
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(&f, std::fs::Permissions::from_mode(0o600));
    }
}

fn copy(text: &str) {
    if let Ok(mut c) = Command::new("xclip").args(["-selection", "clipboard"]).stdin(Stdio::piped()).stdout(Stdio::null()).stderr(Stdio::null()).spawn() {
        if let Some(mut i) = c.stdin.take() {
            let _ = i.write_all(text.as_bytes());
        }
        // o xclip fica servindo a seleção em segundo plano; não esperamos
    }
}

/// Protocolo de script do rofi: sem argumento lista o histórico; com argumento recebe a linha escolhida
/// (ROFI_RETV=1) ou o texto digitado (ROFI_RETV=2).
pub fn rofi_mode(arg: Option<&str>) -> Result<()> {
    let retv: u32 = std::env::var("ROFI_RETV").ok().and_then(|v| v.parse().ok()).unwrap_or(0);
    let mut out = String::from("\0prompt\x1f󰃬 Calc\n\0message\x1fDigite uma conta e Enter · escolher um resultado copia · Ctrl+Tab volta ao launcher\n");
    let mut head: Vec<String> = vec![];
    if let Some(a) = arg.filter(|a| !a.is_empty()) {
        if retv == 1 {
            // linha do histórico/resultado escolhida: copia só o resultado e fecha
            if let Some((_, res)) = a.rsplit_once(" = ") {
                copy(res.trim());
            }
            return Ok(());
        }
        match eval(a) {
            Ok(r) => {
                let e = format!("{} = {}", a.trim(), r);
                push_history(&e);
                head.push(e);
            }
            Err(err) => head.push(format!("⚠ {err}")),
        }
    }
    let new = head.first().cloned();
    for l in head.into_iter().chain(load_history().into_iter().filter(|h| Some(h) != new.as_ref())) {
        out.push_str(&l);
        out.push('\n');
    }
    print!("{out}");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn contas_basicas_e_precedencia() {
        assert_eq!(eval_builtin("2+2").unwrap(), "4");
        assert_eq!(eval_builtin("2+3*4").unwrap(), "14");
        assert_eq!(eval_builtin("(2+3)*4").unwrap(), "20");
        assert_eq!(eval_builtin("10/4").unwrap(), "2.5");
        assert_eq!(eval_builtin("10 % 4").unwrap(), "2");
        assert_eq!(eval_builtin("-3 + 5").unwrap(), "2");
    }

    #[test]
    fn potencia_associa_a_direita_e_aceita_duas_notacoes() {
        assert_eq!(eval_builtin("2^3^2").unwrap(), "512");
        assert_eq!(eval_builtin("2**10").unwrap(), "1024");
        assert_eq!(eval_builtin("-2^2").unwrap(), "-4");
    }

    #[test]
    fn funcoes_e_constantes() {
        assert_eq!(eval_builtin("sqrt(81)").unwrap(), "9");
        assert_eq!(eval_builtin("sin(90)").unwrap(), "1");
        assert!(eval_builtin("pi").unwrap().starts_with("3.14159"));
        assert_eq!(eval_builtin("log(1000)").unwrap(), "3");
        assert_eq!(eval_builtin("abs(-7)").unwrap(), "7");
    }

    #[test]
    fn virgula_decimal_e_erros_claros() {
        assert_eq!(eval_builtin("1,5*2").unwrap(), "3");
        assert!(eval_builtin("1/0").unwrap_err().to_string().contains("zero"));
        assert!(eval_builtin("2+").is_err() && eval_builtin("(2+3").is_err() && eval_builtin("foo(2)").is_err());
        assert!(eval_builtin("2 3").is_err(), "sobras depois da conta");
    }

    #[test]
    fn qalc_nao_transforma_palavra_em_unidade() {
        assert!(eval("banana").is_err());
        assert!(eval("1/0").is_err(), "divisão por zero é erro, não '1 / 0'");
        assert_eq!(eval("2+2").unwrap(), "4");
    }

    #[test]
    fn formatacao() {
        assert_eq!(fmt(0.1 + 0.2), "0.3");
        assert_eq!(fmt(f64::NAN), "indefinido");
        assert_eq!(fmt(3.0), "3");
    }
}
