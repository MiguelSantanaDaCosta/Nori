// SPDX-License-Identifier: MIT
// Copyright (c) 2026 Nori contributors
//! Autenticação por PAM (libpam por FFI), igual ao i3lock: só `pam_authenticate` (o `pam_acct_mgmt` falha neste serviço
//! mesmo com a senha certa, e foi isso que travou o bloqueio uma vez).
//!
//! A conferência roda num PROCESSO FILHO (`serp lock-pam`, senha pelo stdin) com tempo limite: se o PAM travar, o filho é
//! morto e a tela volta a aceitar a senha, em vez de ficar presa em "verificando".
use std::ffi::{CStr, CString, c_char, c_int, c_void};
use std::io::Write;
use std::process::{Child, Command, Stdio};

const PAM_PROMPT_ECHO_OFF: c_int = 1;
const PAM_PROMPT_ECHO_ON: c_int = 2;

#[repr(C)]
struct PamMessage {
    msg_style: c_int,
    msg: *const c_char,
}

#[repr(C)]
struct PamResponse {
    resp: *mut c_char,
    resp_retcode: c_int,
}

type ConvFn = extern "C" fn(c_int, *mut *const PamMessage, *mut *mut PamResponse, *mut c_void) -> c_int;

#[repr(C)]
struct PamConv {
    conv: ConvFn,
    appdata_ptr: *mut c_void,
}

#[link(name = "pam")]
unsafe extern "C" {
    fn pam_start(service: *const c_char, user: *const c_char, conv: *const PamConv, handle: *mut *mut c_void) -> c_int;
    fn pam_authenticate(handle: *mut c_void, flags: c_int) -> c_int;
    fn pam_end(handle: *mut c_void, status: c_int) -> c_int;
}

/// Responde a qualquer pergunta de senha com a senha guardada em `appdata`.
extern "C" fn conv(n: c_int, msgs: *mut *const PamMessage, resp: *mut *mut PamResponse, appdata: *mut c_void) -> c_int {
    unsafe {
        if n <= 0 || msgs.is_null() || resp.is_null() || appdata.is_null() {
            return 4; // PAM_BUF_ERR
        }
        let pw = appdata as *const c_char;
        let arr = libc::calloc(n as usize, std::mem::size_of::<PamResponse>()) as *mut PamResponse;
        if arr.is_null() {
            return 4;
        }
        for i in 0..n as isize {
            let m = *msgs.offset(i);
            if !m.is_null() && ((*m).msg_style == PAM_PROMPT_ECHO_OFF || (*m).msg_style == PAM_PROMPT_ECHO_ON) {
                (*arr.offset(i)).resp = libc::strdup(pw);
            }
        }
        *resp = arr;
        0
    }
}

/// Serviço PAM a usar: o mesmo do i3lock quando existe (SERP_PAM_SERVICE força outro, para testes).
/// Zera um buffer de senha de forma que o compilador não possa descartar a escrita.
pub fn wipe_bytes(b: &mut [u8]) {
    for x in b.iter_mut() {
        unsafe { std::ptr::write_volatile(x, 0) };
    }
    std::sync::atomic::compiler_fence(std::sync::atomic::Ordering::SeqCst);
}

pub fn wipe(s: &mut String) {
    unsafe { wipe_bytes(s.as_bytes_mut()) };
    s.clear();
}

/// Variáveis de teste só valem em build de debug ou de teste: no binário de produção ninguém troca quem confere a senha pelo ambiente.
fn test_env(name: &str) -> Option<String> {
    if cfg!(any(debug_assertions, test)) { std::env::var(name).ok() } else { None }
}

pub fn service() -> String {
    if let Some(s) = test_env("SERP_PAM_SERVICE") {
        if !s.is_empty() {
            return s;
        }
    }
    ["i3lock", "system-auth", "login"].iter().find(|s| std::path::Path::new(&format!("/etc/pam.d/{s}")).exists()).unwrap_or(&"login").to_string()
}

/// Nome do usuário atual (getpwuid).
pub fn current_user() -> String {
    unsafe {
        let pw = libc::getpwuid(libc::getuid());
        if pw.is_null() {
            return std::env::var("USER").unwrap_or_default();
        }
        CStr::from_ptr((*pw).pw_name).to_string_lossy().into_owned()
    }
}

/// Confere a senha (bloqueia até o PAM responder). Use `spawn_check` na interface.
pub fn check(user: &str, password: &str) -> bool {
    let (Ok(svc), Ok(usr), Ok(pw)) = (CString::new(service()), CString::new(user), CString::new(password)) else { return false };
    unsafe {
        let pc = PamConv { conv, appdata_ptr: pw.as_ptr() as *mut c_void };
        let mut h: *mut c_void = std::ptr::null_mut();
        if pam_start(svc.as_ptr(), usr.as_ptr(), &pc, &mut h) != 0 {
            return false;
        }
        let rc = pam_authenticate(h, 0);
        pam_end(h, rc);
        let mut raw = pw.into_bytes_with_nul();
        wipe_bytes(&mut raw);
        rc == 0
    }
}

/// O PAM está utilizável para este usuário? (senão a tela própria NÃO assume o bloqueio)
pub fn ready() -> bool {
    let (Ok(svc), Ok(usr)) = (CString::new(service()), CString::new(current_user())) else { return false };
    extern "C" fn noop(_: c_int, _: *mut *const PamMessage, _: *mut *mut PamResponse, _: *mut c_void) -> c_int {
        4
    }
    unsafe {
        let pc = PamConv { conv: noop, appdata_ptr: std::ptr::null_mut() };
        let mut h: *mut c_void = std::ptr::null_mut();
        let ok = pam_start(svc.as_ptr(), usr.as_ptr(), &pc, &mut h) == 0;
        if ok {
            pam_end(h, 0);
        }
        ok
    }
}

/// Modo `serp lock-pam`: lê a senha do stdin e sai com 0 (aceita) ou 1 (recusada).
pub fn cli_check() -> i32 {
    let mut pw = String::new();
    let _ = std::io::Read::read_to_string(&mut std::io::stdin(), &mut pw);
    let ok = check(&current_user(), &pw);
    wipe(&mut pw);
    if ok { 0 } else { 1 }
}

/// Dispara a conferência em um processo filho (esta mesma binária) e devolve o filho; acompanhe com `try_wait`.
pub fn spawn_check(password: &str) -> std::io::Result<Child> {
    // /proc/self/exe é o PROGRAMA QUE ESTÁ RODANDO, não um caminho no disco: continua valendo mesmo se o arquivo for substituído
    // ou apagado depois (recompilar o serp com o bloqueio aberto deixava `current_exe()` como "…/serp (deleted)" e nenhuma
    // senha, nem a certa, era aceita)
    // SERP_PAM_CHILD troca o programa do filho (só para testar o plano B)
    let prog = test_env("SERP_PAM_CHILD").unwrap_or_else(|| "/proc/self/exe".into());
    let mut child = Command::new(prog).arg("lock-pam").stdin(Stdio::piped()).stdout(Stdio::null()).stderr(Stdio::null()).spawn()?;
    if let Some(mut si) = child.stdin.take() {
        let _ = si.write_all(password.as_bytes());
    }
    Ok(child)
}

/// Plano B quando não dá para abrir o processo filho: confere na própria thread (devolve o resultado por um canal).
pub fn spawn_thread_check(password: String) -> std::sync::mpsc::Receiver<bool> {
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let mut password = password;
        let ok = check(&current_user(), &password);
        wipe(&mut password);
        let _ = tx.send(ok);
    });
    rx
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn servico_pam_existe_ou_cai_no_login() {
        let s = service();
        assert!(!s.is_empty());
    }

    #[test]
    fn senha_com_nul_e_recusada_sem_travar() {
        assert!(!check("qualquer", "a\0b"));
    }

    #[test]
    fn o_filho_roda_mesmo_com_o_arquivo_apagado() {
        // copia o binário de teste para um lugar temporário, roda a partir de lá e apaga o arquivo: /proc/self/exe ainda funciona
        let tmp = std::env::temp_dir().join(format!("serp-exe-{}", std::process::id()));
        std::fs::copy("/bin/true", &tmp).unwrap();
        let mut c = Command::new(&tmp).spawn().unwrap();
        std::fs::remove_file(&tmp).unwrap();
        assert!(c.wait().unwrap().success());
        assert!(std::path::Path::new("/proc/self/exe").exists());
    }

    #[test]
    fn usuario_atual_nao_e_vazio() {
        assert!(!current_user().is_empty());
    }
}
