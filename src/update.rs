//! A versão nova: procura no GitHub ao abrir e, se a pessoa pedir, roda o instalador.
//! Ver docs/specs/21-atualizar.md

use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::{Arc, Mutex, PoisonError};
use std::{fs, io, thread};

use crate::{config, sys};

const LATEST: &str = "/mateusgomst/devtator/releases/latest";

type Version = [u32; 3];

/// A última versão publicada, quando já se sabe.
#[derive(Clone, Default)]
pub struct Update(Arc<Mutex<Option<Version>>>);

impl Update {
    /// Começa com o que a última abertura descobriu e procura de novo, sem esperar pela resposta.
    pub fn look() -> Self {
        let update = Self::default();
        if installed().is_none() {
            return update;
        }
        let file = config::data_dir().join("devtator/versao");
        let known = fs::read_to_string(&file).ok().and_then(|text| parse(&text));
        update.set(known);
        let found = update.clone();
        thread::spawn(move || {
            let Some(latest) = ask() else { return };
            found.set(Some(latest));
            if known != Some(latest) {
                let _ = config::write(&file, &text(latest)); // sem o arquivo, a próxima abertura só espera a resposta
            }
        });
        update
    }

    fn set(&self, latest: Option<Version>) {
        *self.0.lock().unwrap_or_else(PoisonError::into_inner) = latest;
    }

    /// A versão nova, se há uma mais nova que esta. Ex.: `v0.12.0`.
    pub fn newer(&self) -> Option<String> {
        let latest = *self.0.lock().unwrap_or_else(PoisonError::into_inner);
        latest.filter(|v| Some(*v) > parse(env!("CARGO_PKG_VERSION"))).map(|v| format!("v{}", text(v)))
    }
}

/// Roda o instalador neste terminal e devolve o código de saída dele.
pub fn install() -> io::Result<u8> {
    let exe = installed().ok_or_else(|| io::Error::other("este devtator não veio do instalador"))?;
    Ok(sys::code(sys::installer().env("DEVTATOR_BIN", exe).status()?))
}

/// O caminho deste devtator, se ele está onde o instalador põe.
fn installed() -> Option<PathBuf> {
    let exe = sys::exe().ok()?;
    let here = sys::resolve(exe.parent()?).ok()?;
    let dir = sys::install_dirs().into_iter().find(|dir| sys::resolve(dir).is_ok_and(|dir| dir == here))?;
    Some(dir.join("devtator"))
}

fn ask() -> Option<Version> {
    let github = std::env::var("DEVTATOR_GITHUB").unwrap_or_else(|_| "https://github.com".into());
    let out = Command::new("curl")
        .args(["-sI", "--max-time", "5"])
        .arg(github + LATEST)
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output();
    tag(&String::from_utf8_lossy(&out.ok()?.stdout))
}

/// A versão para onde o GitHub manda quem pede a última.
fn tag(headers: &str) -> Option<Version> {
    let url = headers.lines().find_map(|line| {
        let (name, value) = line.split_once(':')?;
        name.eq_ignore_ascii_case("location").then_some(value)
    })?;
    parse(url.rsplit_once("/tag/v")?.1)
}

fn parse(text: &str) -> Option<Version> {
    let parts: Option<Vec<u32>> = text.trim().split('.').map(|n| n.parse().ok()).collect();
    parts?.try_into().ok()
}

fn text([a, b, c]: Version) -> String {
    format!("{a}.{b}.{c}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn le_a_versao_do_redirecionamento() {
        let to = |url: &str| tag(&format!("HTTP/2 302\r\nserver: x\r\nLocation: {url}\r\n\r\n"));
        assert_eq!(to("https://github.com/a/b/releases/tag/v0.12.3"), Some([0, 12, 3]));
        for odd in ["https://github.com/a/b/releases", "/tag/v1.2", "/tag/v1.2.3.4", "/tag/v1.2.3-rc1", "/tag/v1.\x1b[31m2.3", "/tag/v99999999999.0.0"] {
            assert_eq!(to(odd), None, "{odd:?}");
        }
        assert_eq!(tag("HTTP/1.1 200 OK\r\n\r\n"), None);
        assert_eq!(tag(""), None);
    }

    #[test]
    fn so_avisa_da_mais_nova() {
        let [a, b, c] = parse(env!("CARGO_PKG_VERSION")).unwrap();
        let newer = |v| {
            let update = Update::default();
            update.set(v);
            update.newer()
        };
        assert_eq!(newer(None), None);
        assert_eq!(newer(Some([a, b, c])), None);
        assert_eq!(newer(Some([a, b - 1, c + 50])), None);
        assert_eq!(newer(Some([a, b, c + 1])), Some(format!("v{a}.{b}.{}", c + 1)));
        assert!(parse("0.10.0") > parse("0.9.9"));
    }

    /// Os testes rodam de `target/`, como quem compila do código.
    #[test]
    fn o_compilado_do_codigo_nao_procura() {
        assert_eq!(installed(), None);
    }
}
