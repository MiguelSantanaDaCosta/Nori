// SPDX-License-Identifier: MIT
// Copyright (c) 2026 Nori contributors
//! Estado e ações da central de controle, SEM X11 (por isso testável com backends simulados):
//!   · [`Backend`]/[`run_bounded`]: todo comando externo roda com prazo e limite de saída; o que estoura é morto e recolhido;
//!   · provedores separados ([`Prov`]) que devolvem resultado tipado ([`Data`] ou [`ProvErr`]) com a GERAÇÃO da solicitação;
//!   · [`Model`]: aplica respostas, descarta as obsoletas, mantém o valor LOCAL do controle em uso (arraste ou comando pendente) e
//!     reverte a indicação otimista se o comando falhar;
//!   · [`Executor`]: concorrência limitada, valores de controles deslizantes coalescidos por alvo (vale o último), ações discretas
//!     (mudo, alternar Wi-Fi…) em ordem e nunca descartadas, fila com limite real, encerramento que entrega o valor final.
use crate::controlcenter::{self as cc, AppVol, Media, Notif, St};
use std::collections::{HashMap, HashSet, VecDeque};
use std::io::Read;
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::Sender;
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};

/// Toda thread de trabalho da central tem este nome: dá para contar o que sobrou depois de fechar o painel.
pub const THREAD_NAME: &str = "nori-cc";

pub fn spawn_named<T: Send + 'static>(f: impl FnOnce() -> T + Send + 'static) -> std::thread::JoinHandle<T> {
    std::thread::Builder::new().name(THREAD_NAME.into()).spawn(f).expect("não consegui criar a thread")
}

/// Quantas threads da central existem agora neste processo.
pub fn live_threads() -> usize {
    std::fs::read_dir("/proc/self/task").map(|r| r.flatten().filter(|e| std::fs::read_to_string(e.path().join("comm")).map(|c| c.trim() == THREAD_NAME).unwrap_or(false)).count()).unwrap_or(0)
}

/// Saída máxima aceita de um comando (o excedente é descartado e o resultado vira erro).
pub const MAX_OUT: usize = 256 * 1024;
/// Prazo padrão de uma consulta e de uma ação.
pub const QUERY_TIMEOUT: Duration = Duration::from_millis(2500);
pub const ACTION_TIMEOUT: Duration = Duration::from_millis(4000);
/// Tamanho máximo da fila de ações discretas.
pub const QUEUE_MAX: usize = 64;
/// Quantas ações o executor roda ao mesmo tempo.
pub const MAX_PAR: usize = 3;

#[derive(Clone, Debug, PartialEq)]
pub enum RunErr {
    Missing(String),
    Timeout,
    Failed(String),
    TooBig,
}

impl std::fmt::Display for RunErr {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            RunErr::Missing(p) => write!(f, "«{p}» não está instalado"),
            RunErr::Timeout => write!(f, "o comando demorou demais e foi encerrado"),
            RunErr::Failed(m) => write!(f, "{m}"),
            RunErr::TooBig => write!(f, "saída grande demais"),
        }
    }
}

/// Executa comandos externos. A real é [`Sys`]; os testes usam uma que atrasa, falha ou devolve texto pronto.
pub trait Backend: Send + Sync {
    fn run(&self, prog: &str, args: &[String], timeout: Duration) -> Result<String, RunErr>;
}

pub struct Sys;

impl Backend for Sys {
    fn run(&self, prog: &str, args: &[String], timeout: Duration) -> Result<String, RunErr> {
        run_bounded(prog, args, timeout)
    }
}

/// Roda `prog` com prazo e limite de saída. Estouro de prazo: o processo é morto E recolhido (sem zumbi). Status ≠ 0 vira erro.
pub fn run_bounded(prog: &str, args: &[String], timeout: Duration) -> Result<String, RunErr> {
    let mut child = Command::new(prog).args(args).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn().map_err(|e| {
        if e.kind() == std::io::ErrorKind::NotFound { RunErr::Missing(prog.to_string()) } else { RunErr::Failed(format!("{prog}: {e}")) }
    })?;
    let mut so = child.stdout.take().expect("stdout canalizado");
    let reader = spawn_named(move || {
        let mut buf = Vec::new();
        let mut chunk = [0u8; 8192];
        let mut big = false;
        loop {
            match so.read(&mut chunk) {
                Ok(0) | Err(_) => break,
                Ok(n) => {
                    if buf.len() + n > MAX_OUT {
                        big = true; // continua lendo (e jogando fora) para o processo não travar no pipe
                    } else {
                        buf.extend_from_slice(&chunk[..n]);
                    }
                }
            }
        }
        (buf, big)
    });
    let t0 = Instant::now();
    let status = loop {
        match child.try_wait() {
            Ok(Some(s)) => break s,
            Ok(None) if t0.elapsed() >= timeout => {
                let _ = child.kill();
                let _ = child.wait();
                let _ = reader.join();
                return Err(RunErr::Timeout);
            }
            Ok(None) => std::thread::sleep(Duration::from_millis(4)),
            Err(e) => return Err(RunErr::Failed(e.to_string())),
        }
    };
    let (buf, big) = reader.join().unwrap_or_default();
    if big {
        return Err(RunErr::TooBig);
    }
    if !status.success() {
        return Err(RunErr::Failed(format!("{prog} terminou com {}", status.code().map(|c| c.to_string()).unwrap_or_else(|| "sinal".into()))));
    }
    Ok(String::from_utf8_lossy(&buf).into_owned())
}

// ───────────────────────── provedores ─────────────────────────
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Prov {
    Wifi,
    Bluetooth,
    Audio,
    Brightness,
    Power,
    Media,
    Notifs,
    Night,
    Caffeine,
}

pub const ALL: [Prov; 9] = [Prov::Wifi, Prov::Bluetooth, Prov::Audio, Prov::Brightness, Prov::Power, Prov::Media, Prov::Notifs, Prov::Night, Prov::Caffeine];

impl Prov {
    pub fn label(self) -> &'static str {
        match self {
            Prov::Wifi => "Wi-Fi",
            Prov::Bluetooth => "Bluetooth",
            Prov::Audio => "áudio",
            Prov::Brightness => "brilho",
            Prov::Power => "energia",
            Prov::Media => "mídia",
            Prov::Notifs => "notificações",
            Prov::Night => "luz noturna",
            Prov::Caffeine => "café",
        }
    }
}

/// Situação de um provedor, para a tela dizer a verdade: carregando, ok, indisponível (ferramenta ausente) ou erro.
#[derive(Clone, Debug, PartialEq)]
pub enum Health {
    Loading,
    Ready,
    Unavailable(String),
    Error(String),
}

#[derive(Clone, Debug, PartialEq)]
pub enum Data {
    Wifi { on: bool, ssid: String },
    Bt { on: bool, dev: String },
    Audio { vol: f64, mute: bool, apps: Vec<AppVol> },
    Bright(Option<f64>),
    Power { prof: String, profs: Vec<String> },
    Media(Option<Media>),
    Notifs { dnd: bool, list: Vec<Notif> },
    Night { on: bool, manual: Option<bool> },
    Caf(bool),
}

#[derive(Clone, Debug, PartialEq)]
pub enum ProvErr {
    Missing(String),
    Failed(String),
}

impl From<RunErr> for ProvErr {
    fn from(e: RunErr) -> Self {
        match e {
            RunErr::Missing(p) => ProvErr::Missing(p),
            o => ProvErr::Failed(o.to_string()),
        }
    }
}

pub struct Update {
    pub prov: Prov,
    pub generation: u64,
    pub res: Result<Data, ProvErr>,
}

fn run(b: &dyn Backend, prog: &str, args: &[&str]) -> Result<String, ProvErr> {
    let a: Vec<String> = args.iter().map(|s| s.to_string()).collect();
    Ok(b.run(prog, &a, QUERY_TIMEOUT)?)
}

/// Consulta UM provedor. Em `NORI_DEMO=1` devolve dados de exemplo (nada do sistema aparece).
pub fn query(b: &dyn Backend, p: Prov) -> Result<Data, ProvErr> {
    if std::env::var_os("NORI_DEMO").is_some() {
        return Ok(demo(p));
    }
    Ok(match p {
        Prov::Wifi => {
            let on = run(b, "nmcli", &["radio", "wifi"])?.trim() == "enabled";
            let ssid = if on { run(b, "nmcli", &["-t", "-f", "active,ssid", "dev", "wifi"]).unwrap_or_default().lines().find_map(|l| l.strip_prefix("yes:")).unwrap_or("").to_string() } else { String::new() };
            Data::Wifi { on, ssid }
        }
        Prov::Bluetooth => {
            let on = run(b, "bluetoothctl", &["show"])?.contains("Powered: yes");
            let dev = if on { run(b, "bluetoothctl", &["devices", "Connected"]).unwrap_or_default().lines().next().map(|l| l.splitn(3, ' ').nth(2).unwrap_or("").to_string()).unwrap_or_default() } else { String::new() };
            Data::Bt { on, dev }
        }
        Prov::Audio => {
            let (vol, mute) = cc::parse_wpctl(&run(b, "wpctl", &["get-volume", "@DEFAULT_AUDIO_SINK@"])?).ok_or_else(|| ProvErr::Failed("saída do wpctl não reconhecida".into()))?;
            let apps = cc::parse_sink_inputs(&run(b, "pactl", &["-f", "json", "list", "sink-inputs"]).unwrap_or_default());
            Data::Audio { vol, mute, apps }
        }
        Prov::Brightness => Data::Bright(cc::parse_brightness(&run(b, "brightnessctl", &["-m"])?)),
        Prov::Power => {
            let prof = run(b, "powerprofilesctl", &["get"])?.trim().to_string();
            let l = run(b, "powerprofilesctl", &["list"]).unwrap_or_default();
            Data::Power { prof, profs: ["power-saver", "balanced", "performance"].iter().filter(|p| l.contains(&format!("{p}:"))).map(|p| p.to_string()).collect() }
        }
        Prov::Media => {
            let m = run(b, "playerctl", &["metadata", "--format", "{{status}}\u{1f}{{artist}}\u{1f}{{title}}\u{1f}{{mpris:artUrl}}"]).unwrap_or_default();
            let mut it = m.trim_end().split('\u{1f}');
            let (st, ar, ti, art) = (it.next().unwrap_or(""), it.next().unwrap_or(""), it.next().unwrap_or(""), it.next().unwrap_or(""));
            Data::Media(((st == "Playing" || st == "Paused") && !ti.is_empty()).then(|| Media { status: st.into(), artist: ar.into(), title: ti.into(), cover: cc::cover_cached(art), cover_url: art.starts_with("http").then(|| art.to_string()) }))
        }
        Prov::Notifs => Data::Notifs { dnd: run(b, "dunstctl", &["is-paused"])?.trim() == "true", list: cc::parse_history(&run(b, "dunstctl", &["history"]).unwrap_or_default()) },
        Prov::Night => {
            let cfg = crate::config::Settings::load().unwrap_or_default();
            Data::Night { on: crate::night::is_on(&cfg), manual: crate::night::manual() }
        }
        Prov::Caffeine => Data::Caf(crate::notif::caffeine_on()),
    })
}

fn demo(p: Prov) -> Data {
    let d = cc::demo_state();
    match p {
        Prov::Wifi => Data::Wifi { on: d.wifi, ssid: d.ssid },
        Prov::Bluetooth => Data::Bt { on: d.bt, dev: d.bt_dev },
        Prov::Audio => Data::Audio { vol: d.vol, mute: d.mute, apps: d.apps },
        Prov::Brightness => Data::Bright(d.bright),
        Prov::Power => Data::Power { prof: d.prof, profs: d.profs },
        Prov::Media => Data::Media(d.media),
        Prov::Notifs => Data::Notifs { dnd: d.dnd, list: d.notifs },
        Prov::Night => Data::Night { on: d.night, manual: d.night_manual },
        Prov::Caffeine => Data::Caf(d.caf),
    }
}

// ───────────────────────── gerações e coletor ─────────────────────────
/// Mensagens que voltam das threads de trabalho para o laço da janela.
pub enum Msg {
    Update(Update),
    Done(Done),
    Cover { url: String, path: Option<std::path::PathBuf> },
}

/// Resultado de uma ação (comando que mexe no sistema).
#[derive(Debug)]
pub struct Done {
    pub target: Option<Target>,
    pub control: Option<Control>,
    pub label: String,
    pub err: Option<String>,
    pub refresh: Option<Prov>,
}

#[derive(Default)]
pub struct Gens(Mutex<HashMap<Prov, u64>>, AtomicU64);

impl Gens {
    /// Nova geração (única e crescente) para uma solicitação ao provedor.
    pub fn next(&self, p: Prov) -> u64 {
        let g = self.1.fetch_add(1, Ordering::SeqCst) + 1;
        self.0.lock().unwrap().insert(p, g);
        g
    }
}

/// Dispara consultas em threads, uma por provedor, e devolve as respostas por `tx` com a geração.
pub struct Hub {
    backend: Arc<dyn Backend>,
    tx: Sender<Msg>,
    gens: Arc<Gens>,
    inflight: Arc<Mutex<HashSet<Prov>>>,
    pub stop: Arc<AtomicBool>,
}

impl Hub {
    pub fn new(backend: Arc<dyn Backend>, tx: Sender<Msg>) -> Self {
        Self { backend, tx, gens: Arc::new(Gens::default()), inflight: Arc::new(Mutex::new(HashSet::new())), stop: Arc::new(AtomicBool::new(false)) }
    }

    /// Consulta o provedor agora (depois de uma ação, por exemplo). Sempre dispara.
    pub fn refresh(&self, p: Prov) -> u64 {
        let g = self.gens.next(p);
        self.spawn(p, g);
        g
    }

    /// Ciclo periódico: pula quem ainda está respondendo (um serviço travado não acumula threads).
    pub fn tick(&self) {
        for p in ALL {
            if self.inflight.lock().unwrap().contains(&p) {
                continue;
            }
            self.refresh(p);
        }
    }

    /// Como `refresh`, mas espera `delay` (um comando recém-executado leva um instante para aparecer no estado). A geração só é
    /// tirada DEPOIS da espera: a resposta nunca é "mais velha" que uma consulta feita nesse intervalo.
    pub fn refresh_after(&self, p: Prov, delay: Duration) {
        let (b, tx, gens, stop) = (self.backend.clone(), self.tx.clone(), self.gens.clone(), self.stop.clone());
        spawn_named(move || {
            std::thread::sleep(delay);
            if stop.load(Ordering::Relaxed) {
                return;
            }
            let generation = gens.next(p);
            let res = query(&*b, p);
            if !stop.load(Ordering::Relaxed) {
                let _ = tx.send(Msg::Update(Update { prov: p, generation, res }));
            }
        });
    }

    fn spawn(&self, p: Prov, generation: u64) {
        let (b, tx, inflight, stop) = (self.backend.clone(), self.tx.clone(), self.inflight.clone(), self.stop.clone());
        inflight.lock().unwrap().insert(p);
        spawn_named(move || {
            let res = query(&*b, p);
            inflight.lock().unwrap().remove(&p);
            if !stop.load(Ordering::Relaxed) {
                let _ = tx.send(Msg::Update(Update { prov: p, generation, res }));
            }
        });
    }
}

// ───────────────────────── modelo ─────────────────────────
/// Um controle que o usuário pode estar usando: segura o valor local até a ação terminar.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Control {
    Master,
    Bright,
    Mute,
    Stream(u32),
    Wifi,
    Bt,
    Dnd,
    Caf,
    Night,
    Profile,
}

#[derive(Clone, Debug, PartialEq)]
enum Val {
    F(f64),
    B(bool),
    OptB(Option<bool>),
    S(String),
}

/// O que `apply` mudou, para a janela redesenhar/redimensionar e o executor cancelar ações de fluxos que sumiram.
#[derive(Default, Debug)]
pub struct Applied {
    pub changed: bool,
    pub vanished: Vec<Control>,
    pub stale: bool,
}

pub struct Model {
    pub st: St,
    pub health: HashMap<Prov, Health>,
    applied: HashMap<Prov, u64>,
    /// controles em uso: o valor local vale e as respostas dos provedores não o sobrescrevem
    held: HashSet<Control>,
    /// último valor CONFIRMADO de cada controle em uso (para reverter se o comando falhar)
    revert: HashMap<Control, Val>,
    /// fluxos (sink-inputs) conhecidos: id → nome. Identidade estável: o mesmo id com outro nome é OUTRO fluxo.
    streams: HashMap<u32, String>,
}

impl Model {
    pub fn new() -> Self {
        Self { st: St::default(), health: ALL.iter().map(|p| (*p, Health::Loading)).collect(), applied: HashMap::new(), held: HashSet::new(), revert: HashMap::new(), streams: HashMap::new() }
    }

    pub fn health_of(&self, p: Prov) -> &Health {
        self.health.get(&p).unwrap_or(&Health::Loading)
    }

    pub fn is_held(&self, c: Control) -> bool {
        self.held.contains(&c)
    }

    fn get(&self, c: Control) -> Val {
        match c {
            Control::Master => Val::F(self.st.vol),
            Control::Bright => Val::F(self.st.bright.unwrap_or(0.0)),
            Control::Mute => Val::B(self.st.mute),
            Control::Stream(id) => Val::F(self.st.apps.iter().find(|a| a.id == id).map(|a| a.vol).unwrap_or(0.0)),
            Control::Wifi => Val::B(self.st.wifi),
            Control::Bt => Val::B(self.st.bt),
            Control::Dnd => Val::B(self.st.dnd),
            Control::Caf => Val::B(self.st.caf),
            Control::Night => Val::OptB(Some(self.st.night)),
            Control::Profile => Val::S(self.st.prof.clone()),
        }
    }

    fn put(&mut self, c: Control, v: Val) {
        match (c, v) {
            (Control::Master, Val::F(x)) => self.st.vol = x,
            (Control::Bright, Val::F(x)) => self.st.bright = Some(x),
            (Control::Mute, Val::B(x)) => self.st.mute = x,
            (Control::Stream(id), Val::F(x)) => {
                if let Some(a) = self.st.apps.iter_mut().find(|a| a.id == id) {
                    a.vol = x;
                }
            }
            (Control::Wifi, Val::B(x)) => self.st.wifi = x,
            (Control::Bt, Val::B(x)) => self.st.bt = x,
            (Control::Dnd, Val::B(x)) => self.st.dnd = x,
            (Control::Caf, Val::B(x)) => self.st.caf = x,
            (Control::Night, Val::OptB(Some(x))) | (Control::Night, Val::B(x)) => self.st.night = x,
            (Control::Profile, Val::S(x)) => self.st.prof = x,
            _ => {}
        }
    }

    /// O usuário começou a mexer: guarda o valor confirmado e segura o controle (uma vez só, mesmo em arraste longo).
    pub fn begin(&mut self, c: Control) {
        if self.held.insert(c) {
            let v = self.get(c);
            self.revert.insert(c, v);
        }
    }

    /// Valor local (arraste ou indicação otimista de uma ação discreta).
    pub fn set_local_f(&mut self, c: Control, v: f64) {
        self.begin(c);
        self.put(c, Val::F(v.clamp(0.0, 1.0)));
    }
    pub fn set_local_b(&mut self, c: Control, v: bool) {
        self.begin(c);
        self.put(c, Val::B(v));
    }
    pub fn set_local_s(&mut self, c: Control, v: String) {
        self.begin(c);
        self.put(c, Val::S(v));
    }

    /// A ação terminou. Sucesso: solta o controle (o próximo refresh traz o valor real). Erro: volta ao último valor confirmado.
    pub fn done(&mut self, c: Control, err: bool) {
        if let Some(v) = self.revert.remove(&c) {
            if err {
                self.put(c, v);
            }
        }
        self.held.remove(&c);
    }

    /// Solta o controle sem reverter nem confirmar (ex.: o arraste ainda tem ações pendentes de outro alvo).
    pub fn release(&mut self, c: Control) {
        self.held.remove(&c);
        self.revert.remove(&c);
    }

    /// Aplica uma resposta de provedor: descarta se for mais velha que a já aplicada, respeita controles em uso, registra a saúde.
    pub fn apply(&mut self, u: Update) -> Applied {
        let mut out = Applied::default();
        if u.generation < *self.applied.get(&u.prov).unwrap_or(&0) {
            out.stale = true;
            return out; // resposta atrasada: o estado mais novo já foi aplicado
        }
        self.applied.insert(u.prov, u.generation);
        match u.res {
            Err(ProvErr::Missing(t)) => {
                self.health.insert(u.prov, Health::Unavailable(format!("«{t}» não está instalado")));
                out.changed = true;
            }
            Err(ProvErr::Failed(m)) => {
                // mantém o último valor bom na tela e só marca o erro
                self.health.insert(u.prov, Health::Error(m));
                out.changed = true;
            }
            Ok(d) => {
                self.health.insert(u.prov, Health::Ready);
                out.vanished = self.merge(d);
                out.changed = true;
            }
        }
        out
    }

    fn merge(&mut self, d: Data) -> Vec<Control> {
        let mut gone = vec![];
        match d {
            Data::Wifi { on, ssid } => {
                if !self.held.contains(&Control::Wifi) {
                    self.st.wifi = on;
                }
                self.st.ssid = ssid;
            }
            Data::Bt { on, dev } => {
                if !self.held.contains(&Control::Bt) {
                    self.st.bt = on;
                }
                self.st.bt_dev = dev;
            }
            Data::Audio { vol, mute, apps } => {
                if !self.held.contains(&Control::Master) {
                    self.st.vol = vol;
                }
                if !self.held.contains(&Control::Mute) {
                    self.st.mute = mute;
                }
                // fluxos: o que sumiu (ou virou outro aplicativo com o mesmo id) perde a ação pendente
                let new: HashMap<u32, &str> = apps.iter().map(|a| (a.id, a.name.as_str())).collect();
                for (id, name) in self.streams.clone() {
                    if new.get(&id).map(|n| *n != name).unwrap_or(true) {
                        let c = Control::Stream(id);
                        if self.held.remove(&c) {
                            self.revert.remove(&c);
                            gone.push(c);
                        }
                    }
                }
                self.streams = apps.iter().map(|a| (a.id, a.name.clone())).collect();
                let held_vals: HashMap<u32, f64> = self.st.apps.iter().filter(|a| self.held.contains(&Control::Stream(a.id))).map(|a| (a.id, a.vol)).collect();
                self.st.apps = apps;
                for a in &mut self.st.apps {
                    if let Some(v) = held_vals.get(&a.id) {
                        a.vol = *v; // o controle em uso mantém o valor local
                    }
                }
            }
            Data::Bright(b) => {
                if !self.held.contains(&Control::Bright) {
                    self.st.bright = b;
                }
            }
            Data::Power { prof, profs } => {
                if !self.held.contains(&Control::Profile) {
                    self.st.prof = prof;
                }
                self.st.profs = profs;
            }
            Data::Media(m) => self.st.media = m,
            Data::Notifs { dnd, list } => {
                if !self.held.contains(&Control::Dnd) {
                    self.st.dnd = dnd;
                }
                self.st.notifs = list;
            }
            Data::Night { on, manual } => {
                if !self.held.contains(&Control::Night) {
                    self.st.night = on;
                }
                self.st.night_manual = manual;
            }
            Data::Caf(c) => {
                if !self.held.contains(&Control::Caf) {
                    self.st.caf = c;
                }
            }
        }
        gone
    }
}

impl Default for Model {
    fn default() -> Self {
        Self::new()
    }
}

// ───────────────────────── executor de ações ─────────────────────────
/// Alvo de um controle deslizante: pedidos para o mesmo alvo são coalescidos (vale o último valor).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Target {
    Master,
    Bright,
    Stream(u32),
}

impl Target {
    pub fn control(self) -> Control {
        match self {
            Target::Master => Control::Master,
            Target::Bright => Control::Bright,
            Target::Stream(i) => Control::Stream(i),
        }
    }
    fn command(self, v: f64) -> (String, Vec<String>) {
        let v = v.clamp(0.0, 1.0);
        match self {
            Target::Master => ("wpctl".into(), vec!["set-volume".into(), "@DEFAULT_AUDIO_SINK@".into(), format!("{v:.2}")]),
            Target::Bright => ("brightnessctl".into(), vec!["-q".into(), "set".into(), format!("{}%", (v * 100.0).round().max(1.0))]),
            Target::Stream(id) => ("pactl".into(), vec!["set-sink-input-volume".into(), id.to_string(), format!("{}%", (v * 100.0).round())]),
        }
    }
}

/// Ação discreta (não se descarta nem se funde): alternar mudo, Wi-Fi, notificações, mídia…
#[derive(Clone, Debug)]
pub struct Action {
    pub label: String,
    pub prog: String,
    pub args: Vec<String>,
    pub refresh: Option<Prov>,
    pub control: Option<Control>,
}

#[derive(Debug, PartialEq)]
pub struct QueueFull;

#[derive(Default)]
struct ExecState {
    sets: HashMap<Target, f64>,
    order: VecDeque<Target>,
    running: HashSet<Target>,
    discrete: VecDeque<Action>,
    discrete_running: bool,
    active: usize,
    closed: bool,
}

struct Inner {
    st: Mutex<ExecState>,
    cv: Condvar,
    backend: Arc<dyn Backend>,
    tx: Sender<Msg>,
}

pub struct Executor {
    inner: Arc<Inner>,
}

impl Executor {
    pub fn new(backend: Arc<dyn Backend>, tx: Sender<Msg>) -> Self {
        let inner = Arc::new(Inner { st: Mutex::new(ExecState::default()), cv: Condvar::new(), backend, tx });
        for _ in 0..MAX_PAR {
            let i = inner.clone();
            spawn_named(move || worker(i));
        }
        Self { inner }
    }

    /// Valor de um controle deslizante: se já há um pedido ainda não executado para o alvo, ele é SUBSTITUÍDO (coalescência).
    pub fn set(&self, t: Target, v: f64) {
        let mut s = self.inner.st.lock().unwrap();
        if s.closed {
            return;
        }
        if s.sets.insert(t, v).is_none() && !s.order.contains(&t) {
            s.order.push_back(t);
        }
        self.inner.cv.notify_one();
    }

    /// Ação discreta, em ordem. Fila cheia → recusa (a janela mostra o erro; nada some em silêncio).
    pub fn submit(&self, a: Action) -> Result<(), QueueFull> {
        let mut s = self.inner.st.lock().unwrap();
        if s.discrete.len() >= QUEUE_MAX {
            return Err(QueueFull);
        }
        s.discrete.push_back(a);
        self.inner.cv.notify_one();
        Ok(())
    }

    /// O alvo deixou de existir (fluxo desconectado): o que estava na fila para ele é descartado.
    pub fn cancel(&self, t: Target) {
        let mut s = self.inner.st.lock().unwrap();
        s.sets.remove(&t);
        s.order.retain(|x| *x != t);
    }

    /// Há valor do alvo esperando ou executando?
    pub fn has_pending(&self, t: Target) -> bool {
        let s = self.inner.st.lock().unwrap();
        s.sets.contains_key(&t) || s.running.contains(&t)
    }

    pub fn pending(&self) -> usize {
        let s = self.inner.st.lock().unwrap();
        s.sets.len() + s.discrete.len() + s.active
    }

    /// Espera esvaziar a fila (e terminar o que está rodando), até `d`. `true` = ficou ocioso.
    pub fn drain(&self, d: Duration) -> bool {
        let t0 = Instant::now();
        while t0.elapsed() < d {
            if self.pending() == 0 {
                return true;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        self.pending() == 0
    }

    /// Para de aceitar trabalho novo; o que já está na fila (inclusive o valor final de um arraste) ainda é executado.
    pub fn shutdown(&self) {
        let mut s = self.inner.st.lock().unwrap();
        s.closed = true;
        self.inner.cv.notify_all();
    }
}

impl Drop for Executor {
    fn drop(&mut self) {
        self.shutdown();
    }
}

enum Work {
    Set(Target, f64),
    Act(Action),
}

fn worker(i: Arc<Inner>) {
    loop {
        let work = {
            let mut s = i.st.lock().unwrap();
            loop {
                if !s.discrete_running {
                    if let Some(a) = s.discrete.pop_front() {
                        s.discrete_running = true;
                        s.active += 1;
                        break Work::Act(a);
                    }
                }
                // próximo alvo que NÃO esteja em execução (um alvo por vez, na ordem em que foi pedido)
                if let Some(pos) = s.order.iter().position(|t| !s.running.contains(t)) {
                    let t = s.order.remove(pos).unwrap();
                    if let Some(v) = s.sets.remove(&t) {
                        s.running.insert(t);
                        s.active += 1;
                        break Work::Set(t, v);
                    }
                    continue;
                }
                if s.closed && s.sets.is_empty() && s.discrete.is_empty() {
                    return;
                }
                s = i.cv.wait(s).unwrap();
            }
        };
        match work {
            Work::Set(t, v) => {
                let (prog, args) = t.command(v);
                let r = i.backend.run(&prog, &args, ACTION_TIMEOUT);
                let _ = i.tx.send(Msg::Done(Done { target: Some(t), control: Some(t.control()), label: format!("{prog} {}", args.join(" ")), err: r.err().map(|e| e.to_string()), refresh: Some(Prov::Audio).filter(|_| t != Target::Bright).or(Some(Prov::Brightness).filter(|_| t == Target::Bright)) }));
                let mut s = i.st.lock().unwrap();
                s.running.remove(&t);
                s.active -= 1;
                i.cv.notify_all();
            }
            Work::Act(a) => {
                let r = i.backend.run(&a.prog, &a.args, ACTION_TIMEOUT);
                let _ = i.tx.send(Msg::Done(Done { target: None, control: a.control, label: a.label.clone(), err: r.err().map(|e| e.to_string()), refresh: a.refresh }));
                let mut s = i.st.lock().unwrap();
                s.discrete_running = false;
                s.active -= 1;
                i.cv.notify_all();
            }
        }
    }
}

// ───────────────────────── capa de álbum assíncrona ─────────────────────────
/// Baixa a capa SEM travar a janela: arquivo temporário, validação como imagem, limite de tamanho, cache e troca por rename.
pub fn fetch_cover(b: Arc<dyn Backend>, url: String, tx: Sender<Msg>) {
    spawn_named(move || {
        let path = cover_download(&*b, &url);
        let _ = tx.send(Msg::Cover { url, path });
    });
}

pub const COVER_MAX: u64 = 5 * 1024 * 1024;

pub fn cover_download(b: &dyn Backend, url: &str) -> Option<std::path::PathBuf> {
    let dest = cc::cover_cache_path(url)?;
    if dest.exists() {
        return Some(dest);
    }
    let dir = dest.parent()?;
    std::fs::create_dir_all(dir).ok()?;
    let tmp = dir.join(format!(".cover-{}-{}.tmp", std::process::id(), crate::backup::now()));
    let args: Vec<String> = ["-sL", "-m", "4", "--max-filesize", &COVER_MAX.to_string(), "-o", &tmp.display().to_string(), url].iter().map(|s| s.to_string()).collect();
    let ok = b.run("curl", &args, Duration::from_secs(6)).is_ok();
    let valid = ok && std::fs::metadata(&tmp).map(|m| m.len() > 0 && m.len() <= COVER_MAX).unwrap_or(false) && image::open(&tmp).is_ok();
    if valid && std::fs::rename(&tmp, &dest).is_ok() {
        return Some(dest);
    }
    let _ = std::fs::remove_file(&tmp);
    None
}

// ───────────────────────── testes (backends simulados, sem X11) ─────────────────────────
#[cfg(test)]
pub mod sim {
    use super::*;

    /// Backend de mentira: respostas prontas por programa, atraso opcional, falha por programa e registro de chamadas (com a ordem).
    #[derive(Default)]
    pub struct Fake {
        pub out: Mutex<HashMap<String, Result<String, RunErr>>>,
        pub delay: Mutex<HashMap<String, Duration>>,
        pub calls: Mutex<Vec<(Instant, String)>>,
    }
    impl Fake {
        pub fn reply(&self, prog: &str, r: Result<&str, RunErr>) {
            self.out.lock().unwrap().insert(prog.to_string(), r.map(|s| s.to_string()));
        }
        pub fn slow(&self, prog: &str, d: Duration) {
            self.delay.lock().unwrap().insert(prog.to_string(), d);
        }
        pub fn log(&self) -> Vec<String> {
            self.calls.lock().unwrap().iter().map(|c| c.1.clone()).collect()
        }
    }
    impl Backend for Fake {
        fn run(&self, prog: &str, args: &[String], _t: Duration) -> Result<String, RunErr> {
            let d = self.delay.lock().unwrap().get(prog).copied(); // o guard não pode ficar preso durante a espera
            if let Some(d) = d {
                std::thread::sleep(d);
            }
            self.calls.lock().unwrap().push((Instant::now(), format!("{prog} {}", args.join(" "))));
            self.out.lock().unwrap().get(prog).cloned().unwrap_or(Ok(String::new()))
        }
    }

    /// Os testes que criam threads da central rodam um de cada vez (para contar as que sobram).
    pub fn serial() -> std::sync::MutexGuard<'static, ()> {
        static L: Mutex<()> = Mutex::new(());
        L.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub fn recv_until<T>(rx: &std::sync::mpsc::Receiver<T>, d: Duration, mut f: impl FnMut(&T) -> bool) -> Option<T> {
        let t0 = Instant::now();
        while t0.elapsed() < d {
            if let Ok(m) = rx.recv_timeout(Duration::from_millis(20)) {
                if f(&m) {
                    return Some(m);
                }
            }
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::sim::*;
    use super::*;
    use std::sync::mpsc::channel;

    fn upd(p: Prov, generation: u64, d: Data) -> Update {
        Update { prov: p, generation, res: Ok(d) }
    }
    fn app(id: u32, name: &str, vol: f64) -> AppVol {
        AppVol { id, name: name.into(), vol, ..Default::default() }
    }

    #[test]
    fn comando_que_estoura_o_prazo_e_morto_e_recolhido() {
        let _s = serial();
        let t0 = Instant::now();
        let r = run_bounded("sleep", &["30".into()], Duration::from_millis(150));
        assert_eq!(r, Err(RunErr::Timeout));
        assert!(t0.elapsed() < Duration::from_secs(3), "não esperou os 30 s");
        assert_eq!(run_bounded("nao-existe-xyz", &[], Duration::from_secs(1)), Err(RunErr::Missing("nao-existe-xyz".into())));
        assert!(matches!(run_bounded("false", &[], Duration::from_secs(1)), Err(RunErr::Failed(_))), "status ≠ 0 é erro");
        assert_eq!(run_bounded("echo", &["oi".into()], Duration::from_secs(1)).unwrap().trim(), "oi");
        // saída enorme é cortada (e o processo não trava no pipe)
        let r = run_bounded("sh", &["-c".into(), "yes | head -c 2000000".into()], Duration::from_secs(5));
        assert_eq!(r, Err(RunErr::TooBig));
    }

    #[test]
    fn resposta_obsoleta_e_descartada_na_ordem_invertida() {
        let mut m = Model::new();
        let a = m.apply(upd(Prov::Audio, 7, Data::Audio { vol: 0.9, mute: false, apps: vec![] }));
        assert!(!a.stale);
        let a = m.apply(upd(Prov::Audio, 6, Data::Audio { vol: 0.1, mute: true, apps: vec![] }));
        assert!(a.stale, "a geração 6 chegou depois da 7");
        assert!((m.st.vol - 0.9).abs() < 1e-9 && !m.st.mute, "o estado mais novo vence");
    }

    #[test]
    fn controle_em_uso_nao_congela_o_resto_e_mantem_o_valor_local() {
        let mut m = Model::new();
        m.set_local_f(Control::Master, 0.42); // arrastando o volume
        let ap = m.apply(upd(Prov::Audio, 1, Data::Audio { vol: 0.80, mute: false, apps: vec![] }));
        assert!(ap.changed);
        assert!((m.st.vol - 0.42).abs() < 1e-9, "o valor local do controle em uso vale");
        // o resto da central continua recebendo atualizações
        m.apply(upd(Prov::Wifi, 2, Data::Wifi { on: true, ssid: "casa".into() }));
        m.apply(upd(Prov::Brightness, 3, Data::Bright(Some(0.6))));
        assert!(m.st.wifi && m.st.ssid == "casa" && m.st.bright == Some(0.6));
        // ação confirmada: solta; a próxima resposta traz o valor real
        m.done(Control::Master, false);
        m.apply(upd(Prov::Audio, 4, Data::Audio { vol: 0.43, mute: false, apps: vec![] }));
        assert!((m.st.vol - 0.43).abs() < 1e-9);
    }

    #[test]
    fn comando_que_falha_reverte_a_indicacao_otimista() {
        let mut m = Model::new();
        m.apply(upd(Prov::Wifi, 1, Data::Wifi { on: true, ssid: "x".into() }));
        m.set_local_b(Control::Wifi, false); // clicou: aparece desligado
        assert!(!m.st.wifi);
        m.done(Control::Wifi, true); // o nmcli falhou
        assert!(m.st.wifi, "voltou ao último valor confirmado");
        assert!(!m.is_held(Control::Wifi));
    }

    #[test]
    fn dois_fluxos_com_o_mesmo_nome_sao_separados_e_somem_sem_atingir_outro() {
        let mut m = Model::new();
        m.apply(upd(Prov::Audio, 1, Data::Audio { vol: 0.5, mute: false, apps: vec![app(10, "Firefox", 0.3), app(11, "Firefox", 0.7), app(12, "mpv", 0.5)] }));
        assert_eq!(m.st.apps.len(), 3, "não funde por nome");
        m.set_local_f(Control::Stream(11), 0.2);
        // reordena e o fluxo 10 sai: o 11 continua sendo o 11 (identidade, não posição)
        let ap = m.apply(upd(Prov::Audio, 2, Data::Audio { vol: 0.5, mute: false, apps: vec![app(12, "mpv", 0.5), app(11, "Firefox", 0.7)] }));
        assert!(ap.vanished.is_empty());
        let f = m.st.apps.iter().find(|a| a.id == 11).unwrap();
        assert!((f.vol - 0.2).abs() < 1e-9, "o arraste do fluxo 11 manteve o valor local");
        // o fluxo 11 desconecta: a ação pendente dele é cancelada, sem tocar no 12
        let ap = m.apply(upd(Prov::Audio, 3, Data::Audio { vol: 0.5, mute: false, apps: vec![app(12, "mpv", 0.5)] }));
        assert_eq!(ap.vanished, vec![Control::Stream(11)]);
        assert!(!m.is_held(Control::Stream(11)));
        // o id 11 reaparece como OUTRO aplicativo: não herda o valor nem a ação do antigo
        m.set_local_f(Control::Stream(12), 0.9);
        let ap = m.apply(upd(Prov::Audio, 4, Data::Audio { vol: 0.5, mute: false, apps: vec![app(12, "outro-app", 0.5)] }));
        assert_eq!(ap.vanished, vec![Control::Stream(12)], "mesmo id, outro nome = outro fluxo");
    }

    #[test]
    fn ferramenta_ausente_vira_indisponivel_e_erro_mantem_o_ultimo_valor() {
        let mut m = Model::new();
        assert_eq!(m.health_of(Prov::Brightness), &Health::Loading);
        m.apply(Update { prov: Prov::Brightness, generation: 1, res: Err(ProvErr::Missing("brightnessctl".into())) });
        assert!(matches!(m.health_of(Prov::Brightness), Health::Unavailable(t) if t.contains("brightnessctl")));
        m.apply(upd(Prov::Wifi, 1, Data::Wifi { on: true, ssid: "ok".into() }));
        m.apply(Update { prov: Prov::Wifi, generation: 2, res: Err(ProvErr::Failed("demorou".into())) });
        assert!(matches!(m.health_of(Prov::Wifi), Health::Error(_)));
        assert!(m.st.wifi && m.st.ssid == "ok", "o último valor bom continua na tela");
    }

    #[test]
    fn provedores_respondem_separados_e_o_lento_nao_trava_os_outros() {
        let _s = serial();
        let f = Arc::new(Fake::default());
        f.reply("nmcli", Ok("enabled\n"));
        f.reply("wpctl", Ok("Volume: 0.50\n"));
        f.reply("brightnessctl", Ok("intel,backlight,500,50%,1000\n"));
        f.slow("bluetoothctl", Duration::from_millis(1500)); // este serviço demora
        let (tx, rx) = channel();
        let hub = Hub::new(f.clone(), tx);
        let t0 = Instant::now();
        hub.tick();
        let mut got = vec![];
        while t0.elapsed() < Duration::from_millis(900) {
            if let Ok(Msg::Update(u)) = rx.recv_timeout(Duration::from_millis(20)) {
                got.push(u.prov);
            }
        }
        assert!(got.contains(&Prov::Wifi) && got.contains(&Prov::Audio) && got.contains(&Prov::Brightness), "{got:?}");
        assert!(!got.contains(&Prov::Bluetooth), "o lento ainda não respondeu e ninguém esperou por ele");
        // o ciclo seguinte não empilha outra consulta do provedor que ainda está respondendo
        hub.tick();
        std::thread::sleep(Duration::from_millis(1200));
        assert_eq!(f.log().iter().filter(|c| c.starts_with("bluetoothctl show")).count(), 1, "sem threads acumuladas por serviço travado");
    }

    #[test]
    fn executor_coalesce_100_mudancas_de_volume_e_entrega_o_valor_final() {
        let _s = serial();
        let f = Arc::new(Fake::default());
        f.slow("wpctl", Duration::from_millis(20));
        let (tx, rx) = channel();
        let ex = Executor::new(f.clone(), tx);
        for i in 0..100 {
            ex.set(Target::Master, i as f64 / 100.0);
        }
        ex.set(Target::Master, 0.77); // o valor final ao soltar o mouse
        assert!(ex.drain(Duration::from_secs(5)), "terminou");
        let log: Vec<String> = f.log().into_iter().filter(|c| c.starts_with("wpctl")).collect();
        assert!(log.len() < 20, "coalescido: {} execuções para 101 pedidos", log.len());
        assert!(log.last().unwrap().ends_with("0.77"), "o último comando é o valor final: {:?}", log.last());
        // respostas (Done) chegam; inverter a ordem das respostas de consulta não muda o resultado final (testado no Model)
        assert!(recv_until(&rx, Duration::from_secs(1), |m| matches!(m, Msg::Done(_))).is_some());
    }

    #[test]
    fn acoes_discretas_nao_sao_descartadas_nem_reordenadas() {
        let _s = serial();
        let f = Arc::new(Fake::default());
        f.slow("wpctl", Duration::from_millis(15));
        let (tx, rx) = channel();
        let ex = Executor::new(f.clone(), tx);
        for i in 0..10 {
            ex.submit(Action { label: format!("a{i}"), prog: "wpctl".into(), args: vec!["set-mute".into(), i.to_string()], refresh: None, control: None }).unwrap();
        }
        assert!(ex.drain(Duration::from_secs(5)));
        let ordem: Vec<String> = f.log().iter().map(|c| c.rsplit(' ').next().unwrap().to_string()).collect();
        assert_eq!(ordem, (0..10).map(|i| i.to_string()).collect::<Vec<_>>(), "todas, na ordem pedida");
        let dones = std::iter::from_fn(|| rx.try_recv().ok()).filter(|m| matches!(m, Msg::Done(_))).count();
        assert_eq!(dones, 10);
    }

    #[test]
    fn fila_tem_limite_real() {
        let _s = serial();
        let f = Arc::new(Fake::default());
        f.slow("wpctl", Duration::from_millis(300));
        let (tx, _rx) = channel();
        let ex = Executor::new(f, tx);
        let mk = |i: usize| Action { label: i.to_string(), prog: "wpctl".into(), args: vec![], refresh: None, control: None };
        let mut recusadas = 0;
        for i in 0..QUEUE_MAX + 20 {
            if ex.submit(mk(i)).is_err() {
                recusadas += 1;
            }
        }
        assert!(recusadas >= 19, "a fila não cresce sem limite ({recusadas} recusadas)");
    }

    #[test]
    fn cancelar_um_alvo_nao_atinge_outro_e_comando_falho_chega_como_erro() {
        let _s = serial();
        let f = Arc::new(Fake::default());
        f.slow("pactl", Duration::from_millis(80));
        f.reply("pactl", Err(RunErr::Failed("fluxo não existe".into())));
        let (tx, rx) = channel();
        let ex = Executor::new(f.clone(), tx);
        ex.set(Target::Stream(11), 0.5);
        ex.set(Target::Stream(12), 0.4);
        ex.cancel(Target::Stream(11)); // o 11 desconectou antes de executar
        assert!(ex.drain(Duration::from_secs(3)));
        let calls = f.log();
        assert!(calls.iter().all(|c| !c.contains(" 11 ")), "{calls:?}");
        assert!(calls.iter().any(|c| c.contains(" 12 ")));
        let d = recv_until(&rx, Duration::from_secs(1), |m| matches!(m, Msg::Done(d) if d.target == Some(Target::Stream(12)))).unwrap();
        let Msg::Done(d) = d else { unreachable!() };
        assert!(d.err.as_deref().is_some_and(|e| e.contains("não existe")), "o erro chega à janela para reverter a indicação");
    }

    #[test]
    fn encerrar_entrega_o_valor_final_pendente() {
        let _s = serial();
        let f = Arc::new(Fake::default());
        f.slow("brightnessctl", Duration::from_millis(60));
        let (tx, _rx) = channel();
        let ex = Executor::new(f.clone(), tx);
        ex.set(Target::Bright, 0.3);
        ex.set(Target::Bright, 0.8); // soltou o mouse e fechou o painel logo depois
        ex.shutdown();
        assert!(ex.drain(Duration::from_secs(3)));
        assert!(f.log().last().unwrap().contains("80%"), "{:?}", f.log());
        ex.set(Target::Bright, 0.1); // depois de encerrar não aceita trabalho novo
        std::thread::sleep(Duration::from_millis(100));
        assert!(!f.log().iter().any(|c| c.contains("10%")));
    }

    #[test]
    fn abrir_e_fechar_20_vezes_nao_deixa_threads_nem_filhos() {
        let _s = serial();
        let threads = live_threads;
        let base = threads();
        for _ in 0..20 {
            let f = Arc::new(Fake::default());
            f.slow("nmcli", Duration::from_millis(40));
            let (tx, rx) = channel();
            let hub = Hub::new(f.clone(), tx.clone());
            let ex = Executor::new(f, tx);
            hub.tick();
            ex.set(Target::Master, 0.5);
            hub.stop.store(true, Ordering::Relaxed);
            ex.shutdown();
            assert!(ex.drain(Duration::from_secs(2)));
            drop(ex);
            drop(rx);
        }
        // as threads de consulta terminam sozinhas (prazo curto); dá um instante para as últimas saírem
        let t0 = Instant::now();
        while threads() > base && t0.elapsed() < Duration::from_secs(4) {
            std::thread::sleep(Duration::from_millis(30));
        }
        assert_eq!(threads(), base, "threads da central que sobraram depois de 20 aberturas/fechamentos");
    }
}
