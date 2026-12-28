//! `--abrir <pasta> --com <comando>` pula a busca. Ver `docs/specs/18-abrir-direto.md`.
#![cfg(unix)]

use std::fs::{self, File};
use std::io::Read;
use std::os::fd::{FromRawFd, OwnedFd};
use std::os::unix::process::CommandExt;
use std::path::PathBuf;
use std::process::Command;

fn temp(name: &str) -> PathBuf {
    let tmp = std::env::temp_dir().join(format!("devtator-direto-{name}-{}", std::process::id()));
    fs::create_dir_all(tmp.join("minha loja")).unwrap();
    fs::canonicalize(tmp).unwrap()
}

/// Sem nenhuma config e sem nenhuma tecla: o comando roda na pasta, e o código de saída é o dele.
#[test]
fn abre_na_pasta_com_o_comando() {
    let tmp = temp("abre");
    let dir = tmp.join("minha loja");
    let (mut master, mut slave) = (0, 0);
    let size = libc::winsize { ws_row: 40, ws_col: 140, ws_xpixel: 0, ws_ypixel: 0 };
    // SAFETY: os ponteiros são de variáveis locais e os fds devolvidos são só nossos.
    let (mut tty, slave) = unsafe {
        assert_eq!(libc::openpty(&mut master, &mut slave, std::ptr::null_mut(), std::ptr::null(), &size), 0);
        libc::fcntl(master, libc::F_SETFD, libc::FD_CLOEXEC);
        (File::from_raw_fd(master), OwnedFd::from_raw_fd(slave))
    };
    let mut command = Command::new(env!("CARGO_BIN_EXE_devtator"));
    command.arg("--abrir").arg(&dir).args(["--com", "pwd > saida; echo \"$DEVTATOR\" >> saida; exit 7"]);
    command.env("XDG_CONFIG_HOME", &tmp).env("TERM", "xterm-256color").current_dir(&tmp);
    command.stdin(slave.try_clone().unwrap()).stdout(slave.try_clone().unwrap()).stderr(slave);
    // SAFETY: só chamadas permitidas entre o fork e o exec.
    unsafe {
        command.pre_exec(|| {
            libc::setsid();
            libc::ioctl(0, libc::TIOCSCTTY, 0);
            Ok(())
        });
    }
    let mut child = command.spawn().unwrap();
    drop(command); // solta a nossa ponta do terminal
    let reader = std::thread::spawn(move || while matches!(tty.read(&mut [0; 4096]), Ok(n) if n > 0) {});
    assert_eq!(child.wait().unwrap().code(), Some(7));
    reader.join().unwrap();
    let saida = fs::read_to_string(dir.join("saida")).unwrap();
    assert_eq!(saida, format!("{}\n{}\n", dir.display(), env!("CARGO_PKG_VERSION")));
    assert!(!tmp.join("devtator/config.toml").exists(), "gravou uma config sem ninguém pedir");
    fs::remove_dir_all(&tmp).unwrap();
}

#[test]
fn recusa_pedido_incompleto() {
    let tmp = temp("recusa");
    let (dir, missing) = (tmp.display().to_string(), tmp.join("nao-existe").display().to_string());
    for (args, message) in [
        (vec!["--abrir", missing.as_str(), "--com", "cat"], "não existe"),
        (vec!["--abrir", dir.as_str()], "--com <comando>"),
        (vec!["--com", "cat"], "--abrir <pasta>"),
        (vec!["--abrir", dir.as_str(), "--com"], "--com <comando>"),
        (vec!["--abrir", dir.as_str(), "--com", " "], "--com <comando>"),
    ] {
        let out = Command::new(env!("CARGO_BIN_EXE_devtator")).args(&args).output().unwrap();
        let error = String::from_utf8_lossy(&out.stderr).into_owned();
        assert_eq!(out.status.code(), Some(1), "{args:?}: {error}");
        assert!(error.contains(message), "{args:?}: {error}");
    }
    fs::remove_dir_all(&tmp).unwrap();
}
