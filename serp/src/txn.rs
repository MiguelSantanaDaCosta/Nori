// SPDX-License-Identifier: MIT
// Copyright (c) 2026 Nori contributors
//! Salvamento recuperável: publica um CONJUNTO de arquivos (as configs geradas + o settings.toml) com rename individual, sem alegar
//! atomicidade entre pastas.
//!
//! Etapas (cada falha diz a etapa e o caminho, e nada é anunciado como feito antes da hora):
//!   1. **backup** — o conteúdo anterior de cada arquivo que vai mudar é copiado (e relido para conferir) numa pasta de recuperação;
//!   2. **preparo** — o conteúdo novo é gravado em temporários NA MESMA PASTA do destino (permissão preservada) e relido;
//!   3. **publicação** — rename de cada temporário; cada rename concluído entra num registro;
//!   4. se algo falhar, o registro é desfeito em ordem inversa. Um arquivo que mudou depois da nossa publicação (edição externa) NÃO é
//!      sobrescrito: fica na lista de pendentes e a cópia recuperável é mantida.
//! Links simbólicos válidos são preservados (a troca acontece no arquivo de destino); link quebrado é recusado.
//! O acesso ao disco passa pela trait [`Io`] para os testes injetarem falhas em cada passo.
use std::cell::Cell;
use std::fmt;
use std::io;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stage {
    Validate,
    Plan,
    Lock,
    External,
    Backup,
    Prepare,
    Publish,
    Wallpaper,
}

impl Stage {
    pub fn label(self) -> &'static str {
        match self {
            Stage::Validate => "validação",
            Stage::Plan => "plano de geração",
            Stage::Lock => "trava de salvamento",
            Stage::External => "conferência do settings.toml",
            Stage::Backup => "backup",
            Stage::Prepare => "preparo dos arquivos",
            Stage::Publish => "publicação",
            Stage::Wallpaper => "wallpaper",
        }
    }
}

#[derive(Clone, Debug)]
pub struct SaveError {
    pub stage: Stage,
    pub path: Option<PathBuf>,
    pub msg: String,
    /// arquivos que a reversão NÃO conseguiu (ou não devia) restaurar
    pub restore_pending: Vec<PathBuf>,
    /// pasta com as cópias dos arquivos anteriores (mantida quando ficou pendência)
    pub recover_dir: Option<PathBuf>,
}

impl SaveError {
    pub fn new(stage: Stage, path: Option<&Path>, msg: impl Into<String>) -> Self {
        Self { stage, path: path.map(Path::to_path_buf), msg: msg.into(), restore_pending: vec![], recover_dir: None }
    }
}

impl fmt::Display for SaveError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "falha na etapa «{}»", self.stage.label())?;
        if let Some(p) = &self.path {
            write!(f, " em {}", p.display())?;
        }
        write!(f, ": {}", self.msg)?;
        if !self.restore_pending.is_empty() {
            write!(f, " · NÃO consegui restaurar: {}", self.restore_pending.iter().map(|p| p.display().to_string()).collect::<Vec<_>>().join(", "))?;
            if let Some(d) = &self.recover_dir {
                write!(f, " (cópias anteriores em {})", d.display())?;
            }
        }
        Ok(())
    }
}

impl std::error::Error for SaveError {}

/// Acesso ao disco. A implementação real é [`RealIo`]; os testes trocam por uma que falha em operações escolhidas.
pub trait Io {
    fn read(&self, p: &Path) -> io::Result<Option<Vec<u8>>>;
    fn mode(&self, p: &Path) -> Option<u32>;
    fn write_tmp(&self, dest: &Path, bytes: &[u8], mode: u32) -> io::Result<PathBuf>;
    fn rename(&self, from: &Path, to: &Path) -> io::Result<()>;
    fn remove(&self, p: &Path) -> io::Result<()>;
    fn save_copy(&self, dir: &Path, name: &str, bytes: &[u8]) -> io::Result<PathBuf>;
}

pub struct RealIo;

thread_local! { static TMP_N: Cell<u32> = const { Cell::new(0) }; }

impl Io for RealIo {
    fn read(&self, p: &Path) -> io::Result<Option<Vec<u8>>> {
        match std::fs::read(p) {
            Ok(b) => Ok(Some(b)),
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
            Err(e) => Err(e),
        }
    }
    fn mode(&self, p: &Path) -> Option<u32> {
        use std::os::unix::fs::PermissionsExt;
        std::fs::metadata(p).ok().map(|m| m.permissions().mode() & 0o7777)
    }
    fn write_tmp(&self, dest: &Path, bytes: &[u8], mode: u32) -> io::Result<PathBuf> {
        use std::io::Write;
        use std::os::unix::fs::OpenOptionsExt;
        let dir = dest.parent().unwrap_or(Path::new("."));
        std::fs::create_dir_all(dir)?;
        let n = TMP_N.with(|c| {
            c.set(c.get() + 1);
            c.get()
        });
        let tmp = dir.join(format!(".nori-save-{}-{n}", std::process::id()));
        let mut f = std::fs::OpenOptions::new().write(true).create_new(true).mode(mode).open(&tmp)?;
        let r = f.write_all(bytes).and_then(|_| f.sync_all());
        if let Err(e) = r {
            let _ = std::fs::remove_file(&tmp);
            return Err(e);
        }
        // o umask pode ter tirado bits: reaplica o modo pedido
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(&tmp, std::fs::Permissions::from_mode(mode));
        Ok(tmp)
    }
    fn rename(&self, from: &Path, to: &Path) -> io::Result<()> {
        std::fs::rename(from, to)
    }
    fn remove(&self, p: &Path) -> io::Result<()> {
        match std::fs::remove_file(p) {
            Err(e) if e.kind() != io::ErrorKind::NotFound => Err(e),
            _ => Ok(()),
        }
    }
    fn save_copy(&self, dir: &Path, name: &str, bytes: &[u8]) -> io::Result<PathBuf> {
        std::fs::create_dir_all(dir)?;
        let p = dir.join(name);
        std::fs::write(&p, bytes)?;
        Ok(p)
    }
}

pub struct FileOp {
    pub path: PathBuf,
    pub content: Vec<u8>,
}

#[derive(Clone, Debug)]
pub struct Done {
    pub target: PathBuf,
    pub prev: Option<Vec<u8>>,
    pub mode: u32,
    pub new: Vec<u8>,
}

#[derive(Debug, Default)]
pub struct Published {
    pub changed: Vec<PathBuf>,
    pub done: Vec<Done>,
    pub recover_dir: Option<PathBuf>,
}

struct Todo {
    target: PathBuf,
    prev: Option<Vec<u8>>,
    mode: u32,
    content: Vec<u8>,
    tmp: Option<PathBuf>,
}

/// O caminho de destino real: link válido → o arquivo para onde aponta; link quebrado → erro.
pub fn resolve(p: &Path) -> io::Result<PathBuf> {
    match std::fs::symlink_metadata(p) {
        Ok(m) if m.file_type().is_symlink() => std::fs::canonicalize(p).map_err(|e| io::Error::new(e.kind(), format!("link simbólico quebrado ({e})"))),
        _ => Ok(p.to_path_buf()),
    }
}

fn flat(p: &Path) -> String {
    p.to_string_lossy().trim_start_matches('/').replace('/', "_")
}

/// Publica os arquivos que mudaram. `recover_root` recebe a pasta de cópias (apagada se tudo der certo).
pub fn publish(io: &dyn Io, ops: &[FileOp], recover_root: &Path) -> Result<Published, SaveError> {
    // 1. o que realmente muda (conteúdo igual não é regravado: nada de backup nem recarga à toa)
    let mut todo: Vec<Todo> = vec![];
    for op in ops {
        let target = resolve(&op.path).map_err(|e| SaveError::new(Stage::Prepare, Some(&op.path), e.to_string()))?;
        let prev = io.read(&target).map_err(|e| SaveError::new(Stage::Prepare, Some(&target), format!("lendo o estado anterior: {e}")))?;
        if prev.as_deref() == Some(op.content.as_slice()) {
            continue;
        }
        let mode = io.mode(&target).unwrap_or(0o644);
        todo.push(Todo { target, prev, mode, content: op.content.clone(), tmp: None });
    }
    let mut out = Published::default();
    if todo.is_empty() {
        return Ok(out);
    }
    // 2. backup conferido do que será substituído
    let rdir = recover_root.join(format!("txn-{}-{}", crate::backup::now(), std::process::id()));
    let mut made_dir = false;
    for (i, t) in todo.iter().enumerate() {
        let Some(prev) = &t.prev else { continue };
        let name = format!("{i:03}-{}", flat(&t.target));
        let saved = io.save_copy(&rdir, &name, prev).map_err(|e| SaveError::new(Stage::Backup, Some(&t.target), format!("copiando o estado anterior: {e}")))?;
        made_dir = true;
        match io.read(&saved) {
            Ok(Some(b)) if b == *prev => {}
            _ => return Err(SaveError::new(Stage::Backup, Some(&saved), "a cópia de segurança não confere com o original; nada foi alterado")),
        }
    }
    let cleanup_dir = |keep: bool| {
        if made_dir && !keep {
            let _ = std::fs::remove_dir_all(&rdir);
        }
    };
    if made_dir {
        out.recover_dir = Some(rdir.clone());
    }
    // 3. temporários na mesma pasta de cada destino
    for i in 0..todo.len() {
        let (target, content, mode) = (todo[i].target.clone(), todo[i].content.clone(), todo[i].mode);
        let step = io.write_tmp(&target, &content, mode).and_then(|tmp| match io.read(&tmp) {
            Ok(Some(b)) if b == content => Ok(tmp),
            Ok(_) => {
                let _ = io.remove(&tmp);
                Err(io::Error::other("o arquivo temporário não confere com o conteúdo pretendido"))
            }
            Err(e) => {
                let _ = io.remove(&tmp);
                Err(e)
            }
        });
        match step {
            Ok(tmp) => todo[i].tmp = Some(tmp),
            Err(e) => {
                for t in &todo {
                    if let Some(tmp) = &t.tmp {
                        let _ = io.remove(tmp);
                    }
                }
                cleanup_dir(false);
                return Err(SaveError::new(Stage::Prepare, Some(&target), format!("{e}; nada foi publicado")));
            }
        }
    }
    // 4. publicação: um rename por arquivo, registrando cada um
    for i in 0..todo.len() {
        let tmp = todo[i].tmp.clone().expect("temporário preparado");
        match io.rename(&tmp, &todo[i].target) {
            Ok(()) => {
                out.done.push(Done { target: todo[i].target.clone(), prev: todo[i].prev.clone(), mode: todo[i].mode, new: todo[i].content.clone() });
                out.changed.push(todo[i].target.clone());
            }
            Err(e) => {
                for t in &todo[i..] {
                    if let Some(tmp) = &t.tmp {
                        let _ = io.remove(tmp);
                    }
                }
                let pending = rollback(io, &out.done);
                let mut err = SaveError::new(Stage::Publish, Some(&todo[i].target), format!("{e}; as publicações anteriores foram desfeitas"));
                if !pending.is_empty() {
                    err.msg = format!("{e}; a reversão das publicações anteriores ficou incompleta");
                    err.restore_pending = pending;
                    err.recover_dir = made_dir.then(|| rdir.clone());
                } else {
                    cleanup_dir(false);
                }
                return Err(err);
            }
        }
    }
    cleanup_dir(false);
    out.recover_dir = None;
    Ok(out)
}

/// Desfaz publicações (ordem inversa). Só restaura o que ainda é exatamente o que NÓS publicamos: se alguém editou o arquivo depois,
/// ele fica como está e entra na lista de pendentes. Devolve os pendentes.
pub fn rollback(io: &dyn Io, done: &[Done]) -> Vec<PathBuf> {
    let mut pending = vec![];
    for d in done.iter().rev() {
        match io.read(&d.target) {
            Ok(Some(cur)) if cur == d.new => {}
            Ok(None) => continue, // já não existe: nada a desfazer
            _ => {
                pending.push(d.target.clone());
                continue;
            }
        }
        let r = match &d.prev {
            Some(bytes) => io.write_tmp(&d.target, bytes, d.mode).and_then(|tmp| {
                io.rename(&tmp, &d.target).inspect_err(|_| {
                    let _ = io.remove(&tmp);
                })
            }),
            None => io.remove(&d.target),
        };
        if r.is_err() {
            pending.push(d.target.clone());
        }
    }
    pending
}

/// Trava de salvamento: uma aplicação por vez (flock). Espera até `wait`.
pub struct Lock {
    _f: std::fs::File,
}

pub fn lock(dir: &Path, wait: Duration) -> Result<Lock, SaveError> {
    use std::os::fd::AsRawFd;
    let p = dir.join("save.lock");
    std::fs::create_dir_all(dir).map_err(|e| SaveError::new(Stage::Lock, Some(dir), e.to_string()))?;
    let f = std::fs::OpenOptions::new().create(true).truncate(false).write(true).open(&p).map_err(|e| SaveError::new(Stage::Lock, Some(&p), e.to_string()))?;
    let t0 = Instant::now();
    loop {
        if unsafe { libc::flock(f.as_raw_fd(), libc::LOCK_EX | libc::LOCK_NB) } == 0 {
            return Ok(Lock { _f: f });
        }
        if t0.elapsed() >= wait {
            return Err(SaveError::new(Stage::Lock, Some(&p), "outro salvamento está em andamento (tente de novo em instantes)"));
        }
        std::thread::sleep(Duration::from_millis(25));
    }
}

// ───────────────────────── salvar tudo: rascunho → settings.toml + gerados ─────────────────────────
use crate::apply::{self, Plan, Report};
use crate::config::Settings;
use crate::paths;

pub struct CommitReq<'a> {
    /// o rascunho que o usuário quer salvar
    pub draft: &'a Settings,
    /// o último estado CONFIRMADO (para só acusar erros de validação novos)
    pub saved: &'a Settings,
    /// o texto do settings.toml quando foi lido (None = o arquivo não existia); serve para detectar edição externa
    pub base_text: Option<&'a str>,
    /// wallpaper pendente (só vira o atual depois que os arquivos forem publicados)
    pub wallpaper: Option<&'a str>,
    pub reload: bool,
    pub soft: bool,
    /// ignora a conferência de edição externa (o usuário escolheu sobrescrever)
    pub force: bool,
}

pub struct Pending {
    pub plan: Plan,
    pub changed: Vec<PathBuf>,
}

pub enum Outcome {
    /// nada mudou em disco: nenhuma regravação, backup ou recarga
    Nothing,
    /// publicado e recarregado
    Applied { report: Report, text: String },
    /// publicado (settings.toml incluído), mas a recarga/integração falhou: tente de novo com `retry_reload`
    ReloadPending { report: Report, failures: Vec<String>, text: String, pending: Pending },
    /// o settings.toml mudou no disco depois da leitura: nada foi gravado
    External { disk: String },
    Failed(SaveError),
}

pub fn commit(io: &dyn Io, req: &CommitReq) -> Outcome {
    // 1. validação (só erros NOVOS: um valor antigo fora da faixa não impede salvar outra coisa)
    let before: std::collections::HashSet<String> = req.saved.validate().into_iter().collect();
    let new_errs: Vec<String> = req.draft.validate().into_iter().filter(|e| !before.contains(e)).collect();
    if !new_errs.is_empty() {
        return Outcome::Failed(SaveError::new(Stage::Validate, None, new_errs.join("; ")));
    }
    if let Some(w) = req.wallpaper {
        if let Err(e) = std::fs::canonicalize(paths::expand(w)) {
            return Outcome::Failed(SaveError::new(Stage::Validate, Some(&paths::expand(w)), format!("wallpaper pendente não encontrado ({e})")));
        }
    }
    // 2. plano, sem efeitos
    let plan = match apply::plan(req.draft, req.wallpaper) {
        Ok(p) => p,
        Err(e) => return Outcome::Failed(SaveError::new(Stage::Plan, None, format!("{e:#}"))),
    };
    let text = match req.draft.to_toml_text() {
        Ok(t) => t,
        Err(e) => return Outcome::Failed(SaveError::new(Stage::Plan, Some(&paths::settings_file()), format!("{e:#}"))),
    };
    // 3. trava e revalidação da base
    let _lock = match lock(&paths::state_dir(), Duration::from_secs(5)) {
        Ok(l) => l,
        Err(e) => return Outcome::Failed(e),
    };
    let sf = paths::settings_file();
    let disk = match io.read(&sf) {
        Ok(d) => d.map(|b| String::from_utf8_lossy(&b).into_owned()),
        Err(e) => return Outcome::Failed(SaveError::new(Stage::External, Some(&sf), e.to_string())),
    };
    if !req.force && disk.as_deref() != req.base_text {
        return Outcome::External { disk: disk.unwrap_or_default() };
    }
    // 4. backup do settings.toml (histórico do usuário), conferido
    if disk.as_deref().is_some_and(|d| d != text) {
        if let Err(e) = crate::backup::snapshot_checked(&text) {
            return Outcome::Failed(SaveError::new(Stage::Backup, Some(&crate::backup::dir()), format!("{e:#}")));
        }
    }
    // 5. publicar: gerados primeiro, settings.toml por último
    let mut ops = plan.ops();
    ops.push(FileOp { path: sf.clone(), content: text.clone().into_bytes() });
    let published = match publish(io, &ops, &apply::recover_root()) {
        Ok(p) => p,
        Err(e) => return Outcome::Failed(e),
    };
    if published.changed.is_empty() && req.wallpaper.is_none() {
        return Outcome::Nothing;
    }
    // 6. wallpaper: só agora (a operação já foi publicada); se falhar, volta tudo
    if let Some(w) = req.wallpaper {
        if let Err(e) = apply::set_wallpaper(w) {
            let pending = rollback(io, &published.done);
            let mut err = SaveError::new(Stage::Wallpaper, Some(&paths::expand(w)), format!("{e:#}; os arquivos publicados foram desfeitos"));
            if !pending.is_empty() {
                err.msg = format!("{e:#}; a reversão ficou incompleta");
                err.restore_pending = pending;
                err.recover_dir = published.recover_dir.clone();
            }
            return Outcome::Failed(err);
        }
    }
    // 7. integrações e recarga (repetíveis)
    let (report, failures) = apply::finish(&plan, published.changed.clone(), req.reload, req.soft);
    if failures.is_empty() {
        Outcome::Applied { report, text }
    } else {
        Outcome::ReloadPending { report, failures, text, pending: Pending { plan, changed: published.changed } }
    }
}

/// Repete SÓ a recarga/integrações de um salvamento que já publicou os arquivos (nada é regravado).
pub fn retry_reload(p: &Pending, soft: bool) -> (Report, Vec<String>) {
    apply::finish(&p.plan, p.changed.clone(), true, soft)
}

#[cfg(test)]
pub mod faults {
    use super::*;
    use std::collections::HashMap;

    #[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
    pub enum Op {
        Read,
        WriteTmp,
        Rename,
        Remove,
        SaveCopy,
    }

    /// `RealIo` que falha na N-ésima chamada (1 = a primeira) de operações escolhidas, e conta quantas vezes cada uma foi tentada.
    pub struct FaultyIo {
        pub fail: HashMap<Op, usize>,
        pub calls: std::cell::RefCell<HashMap<Op, usize>>,
        pub hit: Cell<bool>,
        /// depois de falhar, a operação volta a funcionar? (para simular falha só na ida e não na reversão)
        pub once: bool,
    }

    impl FaultyIo {
        pub fn new(fail: &[(Op, usize)]) -> Self {
            Self { fail: fail.iter().copied().collect(), calls: Default::default(), hit: Cell::new(false), once: true }
        }
        fn tick(&self, op: Op) -> io::Result<()> {
            let mut c = self.calls.borrow_mut();
            let n = c.entry(op).or_insert(0);
            *n += 1;
            if let Some(&at) = self.fail.get(&op) {
                if *n == at || (!self.once && *n >= at) {
                    self.hit.set(true);
                    return Err(io::Error::other(format!("falha injetada em {op:?} #{n}")));
                }
            }
            Ok(())
        }
        pub fn count(&self, op: Op) -> usize {
            *self.calls.borrow().get(&op).unwrap_or(&0)
        }
    }

    impl Io for FaultyIo {
        fn read(&self, p: &Path) -> io::Result<Option<Vec<u8>>> {
            self.tick(Op::Read)?;
            RealIo.read(p)
        }
        fn mode(&self, p: &Path) -> Option<u32> {
            RealIo.mode(p)
        }
        fn write_tmp(&self, d: &Path, b: &[u8], m: u32) -> io::Result<PathBuf> {
            self.tick(Op::WriteTmp)?;
            RealIo.write_tmp(d, b, m)
        }
        fn rename(&self, a: &Path, b: &Path) -> io::Result<()> {
            self.tick(Op::Rename)?;
            RealIo.rename(a, b)
        }
        fn remove(&self, p: &Path) -> io::Result<()> {
            self.tick(Op::Remove)?;
            RealIo.remove(p)
        }
        fn save_copy(&self, d: &Path, n: &str, b: &[u8]) -> io::Result<PathBuf> {
            self.tick(Op::SaveCopy)?;
            RealIo.save_copy(d, n, b)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::faults::*;
    use super::*;

    fn tmpdir(tag: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("nori-txn-{tag}-{}-{}", std::process::id(), crate::backup::now()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }
    fn ops(d: &Path) -> Vec<FileOp> {
        vec![FileOp { path: d.join("a/um.conf"), content: b"novo-um".to_vec() }, FileOp { path: d.join("b/dois.conf"), content: b"novo-dois".to_vec() }, FileOp { path: d.join("settings.toml"), content: b"novo-toml".to_vec() }]
    }
    fn seed(d: &Path) {
        std::fs::create_dir_all(d.join("a")).unwrap();
        std::fs::create_dir_all(d.join("b")).unwrap();
        std::fs::write(d.join("a/um.conf"), "velho-um").unwrap();
        std::fs::write(d.join("b/dois.conf"), "velho-dois").unwrap();
        std::fs::write(d.join("settings.toml"), "velho-toml").unwrap();
    }
    fn state(d: &Path) -> Vec<String> {
        ["a/um.conf", "b/dois.conf", "settings.toml"].iter().map(|f| std::fs::read_to_string(d.join(f)).unwrap_or_else(|_| "<ausente>".into())).collect()
    }
    fn leftovers(d: &Path) -> usize {
        fn walk(p: &Path, n: &mut usize) {
            for e in std::fs::read_dir(p).into_iter().flatten().flatten() {
                if e.file_name().to_string_lossy().starts_with(".nori-save-") {
                    *n += 1;
                }
                if e.path().is_dir() {
                    walk(&e.path(), n);
                }
            }
        }
        let mut n = 0;
        walk(d, &mut n);
        n
    }
    const VELHOS: [&str; 3] = ["velho-um", "velho-dois", "velho-toml"];

    #[test]
    fn sucesso_publica_tudo_sem_sobras() {
        let d = tmpdir("ok");
        seed(&d);
        let r = publish(&RealIo, &ops(&d), &d.join("rec")).unwrap();
        assert_eq!(r.changed.len(), 3);
        assert_eq!(state(&d), ["novo-um", "novo-dois", "novo-toml"]);
        assert_eq!(leftovers(&d), 0);
        assert!(!d.join("rec").exists() || std::fs::read_dir(d.join("rec")).unwrap().next().is_none(), "pasta de recuperação some quando tudo dá certo");
    }

    #[test]
    fn repetir_sem_mudancas_nao_regrava_nem_faz_backup() {
        let d = tmpdir("repete");
        seed(&d);
        publish(&RealIo, &ops(&d), &d.join("rec")).unwrap();
        let io = FaultyIo::new(&[]);
        let r = publish(&io, &ops(&d), &d.join("rec")).unwrap();
        assert!(r.changed.is_empty());
        assert_eq!(io.count(Op::WriteTmp) + io.count(Op::Rename) + io.count(Op::SaveCopy), 0, "nenhuma escrita na repetição");
    }

    #[test]
    fn falha_no_backup_nao_toca_em_nada() {
        let d = tmpdir("bk");
        seed(&d);
        let io = FaultyIo::new(&[(Op::SaveCopy, 2)]);
        let e = publish(&io, &ops(&d), &d.join("rec")).unwrap_err();
        assert!(io.hit.get());
        assert_eq!(e.stage, Stage::Backup);
        assert_eq!(state(&d), VELHOS);
        assert_eq!(leftovers(&d), 0);
    }

    #[test]
    fn falha_no_preparo_nao_publica_nada_e_limpa_temporarios() {
        let d = tmpdir("prep");
        seed(&d);
        let io = FaultyIo::new(&[(Op::WriteTmp, 3)]);
        let e = publish(&io, &ops(&d), &d.join("rec")).unwrap_err();
        assert_eq!(e.stage, Stage::Prepare);
        assert_eq!(state(&d), VELHOS);
        assert_eq!(leftovers(&d), 0);
    }

    #[test]
    fn falha_na_segunda_substituicao_restaura_a_primeira() {
        let d = tmpdir("seg");
        seed(&d);
        std::fs::set_permissions(d.join("a/um.conf"), std::os::unix::fs::PermissionsExt::from_mode(0o640)).unwrap();
        let io = FaultyIo::new(&[(Op::Rename, 2)]);
        let e = publish(&io, &ops(&d), &d.join("rec")).unwrap_err();
        assert!(io.hit.get(), "a injeção foi atingida");
        assert_eq!(e.stage, Stage::Publish);
        assert!(e.restore_pending.is_empty());
        assert_eq!(state(&d), VELHOS, "bytes idênticos aos de antes");
        assert_eq!(RealIo.mode(&d.join("a/um.conf")), Some(0o640), "permissão preservada pela reversão");
        assert_eq!(leftovers(&d), 0);
    }

    #[test]
    fn falha_na_reversao_lista_pendentes_e_guarda_as_copias() {
        let d = tmpdir("rev");
        seed(&d);
        let mut io = FaultyIo::new(&[(Op::Rename, 2)]);
        io.once = false; // a reversão (rename #3 em diante) também falha
        io.fail.insert(Op::Rename, 2);
        let e = publish(&io, &ops(&d), &d.join("rec")).unwrap_err();
        assert_eq!(e.stage, Stage::Publish);
        assert_eq!(e.restore_pending.len(), 1, "{e}");
        assert!(e.restore_pending[0].ends_with("a/um.conf"));
        let rec = e.recover_dir.clone().expect("a cópia recuperável é mantida");
        let copy = std::fs::read_dir(&rec).unwrap().flatten().find(|f| f.file_name().to_string_lossy().contains("um.conf")).unwrap();
        assert_eq!(std::fs::read_to_string(copy.path()).unwrap(), "velho-um");
        assert!(e.to_string().contains("NÃO consegui restaurar"));
    }

    #[test]
    fn reversao_nao_sobrescreve_edicao_externa() {
        let d = tmpdir("ext");
        seed(&d);
        let done = {
            let r = publish(&RealIo, &ops(&d)[..1], &d.join("rec")).unwrap();
            r.done
        };
        std::fs::write(d.join("a/um.conf"), "edição externa").unwrap();
        let pend = rollback(&RealIo, &done);
        assert_eq!(pend.len(), 1);
        assert_eq!(std::fs::read_to_string(d.join("a/um.conf")).unwrap(), "edição externa");
    }

    #[test]
    fn link_valido_e_preservado_e_quebrado_e_recusado() {
        let d = tmpdir("lnk");
        std::fs::create_dir_all(d.join("real")).unwrap();
        std::fs::write(d.join("real/alvo.conf"), "velho").unwrap();
        std::os::unix::fs::symlink(d.join("real/alvo.conf"), d.join("link.conf")).unwrap();
        publish(&RealIo, &[FileOp { path: d.join("link.conf"), content: b"novo".to_vec() }], &d.join("rec")).unwrap();
        assert!(std::fs::symlink_metadata(d.join("link.conf")).unwrap().file_type().is_symlink(), "continua sendo link");
        assert_eq!(std::fs::read_to_string(d.join("real/alvo.conf")).unwrap(), "novo");
        std::os::unix::fs::symlink(d.join("nao-existe"), d.join("quebrado.conf")).unwrap();
        let e = publish(&RealIo, &[FileOp { path: d.join("quebrado.conf"), content: b"x".to_vec() }], &d.join("rec")).unwrap_err();
        assert!(e.msg.contains("quebrado"), "{e}");
    }

    #[test]
    fn trava_impede_duas_aplicacoes_ao_mesmo_tempo() {
        let d = tmpdir("lock");
        let a = lock(&d, Duration::from_millis(200)).unwrap();
        let e = lock(&d, Duration::from_millis(100)).err().expect("segunda trava deve falhar");
        assert_eq!(e.stage, Stage::Lock);
        drop(a);
        assert!(lock(&d, Duration::from_millis(100)).is_ok());
    }
}

#[cfg(test)]
mod commit_tests {
    use super::faults::*;
    use super::*;
    use std::collections::BTreeMap;

    /// Ambiente descartável: SERP_DIR e HOME próprios, sem recarga nem instalação de temas.
    fn env(tag: &str) -> (std::sync::MutexGuard<'static, ()>, PathBuf) {
        let g = crate::paths::TEST_ENV.lock().unwrap_or_else(|e| e.into_inner());
        let d = std::env::temp_dir().join(format!("nori-commit-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(d.join("root")).unwrap();
        std::fs::create_dir_all(d.join("home")).unwrap();
        unsafe {
            std::env::set_var("SERP_DIR", d.join("root"));
            std::env::set_var("HOME", d.join("home"));
            std::env::set_var("SERP_NO_RELOAD", "1");
            std::env::set_var("SERP_NO_THEMES", "1");
        }
        (g, d)
    }
    fn tops() -> Settings {
        let mut s = Settings::default();
        s.set("bar.position", "top").unwrap();
        s
    }
    /// conteúdo + permissão de tudo o que está na raiz (menos backups/, que é histórico)
    fn snapshot(root: &Path) -> BTreeMap<String, (Vec<u8>, u32)> {
        fn walk(base: &Path, p: &Path, m: &mut BTreeMap<String, (Vec<u8>, u32)>) {
            for e in std::fs::read_dir(p).into_iter().flatten().flatten() {
                let path = e.path();
                let rel = path.strip_prefix(base).unwrap().to_string_lossy().to_string();
                if rel == "backups" {
                    continue;
                }
                if path.is_dir() {
                    walk(base, &path, m);
                } else {
                    use std::os::unix::fs::PermissionsExt;
                    m.insert(rel, (std::fs::read(&path).unwrap(), std::fs::metadata(&path).unwrap().permissions().mode() & 0o7777));
                }
            }
        }
        let mut m = BTreeMap::new();
        walk(root, root, &mut m);
        m
    }
    fn req<'a>(draft: &'a Settings, saved: &'a Settings, base: Option<&'a str>) -> CommitReq<'a> {
        CommitReq { draft, saved, base_text: base, wallpaper: None, reload: false, soft: false, force: false }
    }
    fn first_save(d: &Path) -> (Settings, String) {
        let base = Settings::default();
        let draft = base.clone();
        match commit(&RealIo, &CommitReq { draft: &draft, saved: &base, base_text: None, wallpaper: None, reload: false, soft: false, force: false }) {
            Outcome::Applied { text, .. } => {
                assert!(d.join("root/generated/palette.json").exists());
                (draft, text)
            }
            Outcome::Nothing => (draft, std::fs::read_to_string(d.join("root/settings.toml")).unwrap()),
            _ => panic!("primeiro salvamento falhou"),
        }
    }

    #[test]
    fn salvar_publica_tudo_e_repetir_nao_regrava_nem_faz_backup() {
        let (_g, d) = env("rep");
        let (saved, text0) = first_save(&d);
        let draft = tops();
        let Outcome::Applied { text, .. } = commit(&RealIo, &req(&draft, &saved, Some(&text0))) else { panic!("esperava Applied") };
        assert!(std::fs::read_to_string(d.join("root/settings.toml")).unwrap().contains("position = \"top\""));
        let io = FaultyIo::new(&[]);
        let bk = std::fs::read_dir(d.join("root/backups")).map(|r| r.count()).unwrap_or(0);
        let again = commit(&io, &req(&draft, &draft, Some(&text)));
        assert!(matches!(again, Outcome::Nothing), "segunda vez, sem mudanças");
        assert_eq!(io.count(Op::WriteTmp) + io.count(Op::Rename) + io.count(Op::SaveCopy), 0, "nenhuma regravação");
        assert_eq!(std::fs::read_dir(d.join("root/backups")).map(|r| r.count()).unwrap_or(0), bk, "nenhum backup novo");
    }

    #[test]
    fn edicao_externa_nao_e_sobrescrita_a_menos_que_se_force() {
        let (_g, d) = env("ext");
        let (saved, text0) = first_save(&d);
        std::fs::write(d.join("root/settings.toml"), "# editado por fora\n").unwrap();
        let before = snapshot(&d.join("root"));
        let draft = tops();
        match commit(&RealIo, &req(&draft, &saved, Some(&text0))) {
            Outcome::External { disk } => assert_eq!(disk, "# editado por fora\n"),
            _ => panic!("devia detectar a edição externa"),
        }
        assert_eq!(snapshot(&d.join("root")), before, "nada foi gravado");
        let mut r = req(&draft, &saved, Some(&text0));
        r.force = true;
        assert!(matches!(commit(&RealIo, &r), Outcome::Applied { .. }));
        let bks = std::fs::read_dir(d.join("root/backups")).unwrap().flatten().filter_map(|e| std::fs::read_to_string(e.path()).ok()).collect::<Vec<_>>();
        assert!(bks.iter().any(|b| b == "# editado por fora\n"), "a versão externa foi preservada em backup");
    }

    #[test]
    fn falha_na_segunda_substituicao_deixa_tudo_como_estava() {
        let (_g, d) = env("seg");
        let (saved, text0) = first_save(&d);
        let before = snapshot(&d.join("root"));
        let draft = tops();
        let io = FaultyIo::new(&[(Op::Rename, 2)]);
        let Outcome::Failed(e) = commit(&io, &req(&draft, &saved, Some(&text0))) else { panic!("devia falhar") };
        assert!(io.hit.get(), "a injeção foi atingida");
        assert_eq!(e.stage, Stage::Publish);
        assert!(e.path.is_some() && e.restore_pending.is_empty());
        assert_eq!(snapshot(&d.join("root")), before, "bytes e permissões idênticos, inclusive o settings.toml");
        // o rascunho é do chamador e continua o mesmo; tentar de novo (sem falha) funciona
        assert_eq!(draft.get("bar.position").as_deref(), Some("top"));
        assert!(matches!(commit(&RealIo, &req(&draft, &saved, Some(&text0))), Outcome::Applied { .. }));
    }

    #[test]
    fn obstaculo_em_generated_falha_sem_gravar_o_toml() {
        // o caso confirmado na referência: um ARQUIVO no lugar da pasta generated/ — o TOML não pode mudar
        let (_g, d) = env("obst");
        let (saved, text0) = first_save(&d);
        std::fs::remove_dir_all(d.join("root/generated")).unwrap();
        std::fs::write(d.join("root/generated"), "obstáculo").unwrap();
        let before = snapshot(&d.join("root"));
        let toml0 = std::fs::read(d.join("root/settings.toml")).unwrap();
        let draft = tops();
        let Outcome::Failed(e) = commit(&RealIo, &req(&draft, &saved, Some(&text0))) else { panic!("devia falhar") };
        assert!(matches!(e.stage, Stage::Prepare | Stage::Publish | Stage::Plan), "{e}");
        assert_eq!(std::fs::read(d.join("root/settings.toml")).unwrap(), toml0, "o settings.toml em disco NÃO tem a alteração");
        assert_eq!(snapshot(&d.join("root")), before);
        // remove o obstáculo e salva o MESMO rascunho
        std::fs::remove_file(d.join("root/generated")).unwrap();
        assert!(matches!(commit(&RealIo, &req(&draft, &saved, Some(&text0))), Outcome::Applied { .. }));
    }

    #[test]
    fn falha_no_backup_do_settings_nao_publica_nada() {
        let (_g, d) = env("bk");
        let (saved, text0) = first_save(&d);
        std::fs::remove_dir_all(d.join("root/backups")).ok();
        std::fs::write(d.join("root/backups"), "arquivo no lugar da pasta").unwrap();
        let toml0 = std::fs::read(d.join("root/settings.toml")).unwrap();
        let draft = tops();
        let Outcome::Failed(e) = commit(&RealIo, &req(&draft, &saved, Some(&text0))) else { panic!("devia falhar") };
        assert_eq!(e.stage, Stage::Backup, "{e}");
        assert_eq!(std::fs::read(d.join("root/settings.toml")).unwrap(), toml0);
    }

    #[test]
    fn falha_no_wallpaper_desfaz_os_arquivos_e_mantem_o_pedido() {
        let (_g, d) = env("wall");
        let (saved, text0) = first_save(&d);
        let img = d.join("w.png");
        std::fs::write(&img, "não é imagem, mas existe").unwrap();
        std::fs::create_dir_all(crate::paths::wallpaper_state()).unwrap(); // o estado do wallpaper é uma PASTA: gravar nele falha
        let before = snapshot(&d.join("root"));
        let w = img.display().to_string();
        // com o matugen ligado, uma imagem inválida falha já no PLANO (nada é gravado)
        let draft_m = tops();
        let mut rm = req(&draft_m, &saved, Some(&text0));
        rm.wallpaper = Some(&w);
        if let Outcome::Failed(e) = commit(&RealIo, &rm) {
            assert_eq!(e.stage, Stage::Plan, "{e}");
            assert_eq!(snapshot(&d.join("root")), before);
        }
        // tema fixo: o plano passa e o que falha é gravar o estado do wallpaper (depois de publicar): tudo é desfeito
        let mut draft = tops();
        draft.theme.matugen = false;
        let mut saved = saved;
        saved.theme.matugen = false;
        let mut r = req(&draft, &saved, Some(&text0));
        r.wallpaper = Some(&w);
        let Outcome::Failed(e) = commit(&RealIo, &r) else { panic!("devia falhar") };
        assert_eq!(e.stage, Stage::Wallpaper, "{e}");
        assert!(e.restore_pending.is_empty());
        assert_eq!(snapshot(&d.join("root")), before, "arquivos publicados foram desfeitos");
        // wallpaper inexistente é recusado já na validação, sem tocar em nada
        let mut r2 = req(&draft, &saved, Some(&text0));
        r2.wallpaper = Some("/nao/existe.png");
        let Outcome::Failed(e2) = commit(&RealIo, &r2) else { panic!() };
        assert_eq!(e2.stage, Stage::Validate);
        assert_eq!(snapshot(&d.join("root")), before);
    }

    #[test]
    fn falha_de_recarga_salva_mas_permite_repetir_so_a_recarga() {
        let (_g, d) = env("rec");
        let (saved, text0) = first_save(&d);
        let draft = tops();
        crate::apply::FAIL_RELOAD.store(true, std::sync::atomic::Ordering::SeqCst);
        let out = commit(&RealIo, &req(&draft, &saved, Some(&text0)));
        crate::apply::FAIL_RELOAD.store(false, std::sync::atomic::Ordering::SeqCst);
        let Outcome::ReloadPending { failures, pending, .. } = out else { panic!("devia ficar com recarga pendente") };
        assert!(!failures.is_empty());
        assert!(std::fs::read_to_string(d.join("root/settings.toml")).unwrap().contains("position = \"top\""), "salvo mesmo assim");
        let snap = snapshot(&d.join("root"));
        let (_rep, f2) = retry_reload(&pending, false);
        assert!(f2.is_empty(), "a segunda tentativa funciona");
        assert_eq!(snapshot(&d.join("root")), snap, "repetir a recarga não regrava nada");
    }

    #[test]
    fn valor_invalido_novo_e_recusado_mas_o_antigo_nao_bloqueia() {
        let (_g, d) = env("val");
        let (saved, text0) = first_save(&d);
        let mut bad = tops();
        bad.bar.width = 9999;
        let Outcome::Failed(e) = commit(&RealIo, &req(&bad, &saved, Some(&text0))) else { panic!("devia recusar") };
        assert_eq!(e.stage, Stage::Validate);
        // o mesmo valor ruim já existia no estado salvo: não impede de salvar outra coisa
        let mut old_bad = Settings::default();
        old_bad.bar.width = 9999;
        let mut draft = old_bad.clone();
        draft.set("bar.position", "top").unwrap();
        assert!(!matches!(commit(&RealIo, &req(&draft, &old_bad, Some(&text0))), Outcome::Failed(ref e) if e.stage == Stage::Validate));
    }
}
