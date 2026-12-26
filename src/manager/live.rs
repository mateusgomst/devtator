//! As sessões do Claude Code abertas agora, de todas as pastas de configuração dele.
//!
//! O Claude mantém um arquivo por processo, em `sessions/<processo>.json`. O formato é interno dele: o
//! que não for entendido fica vazio, e a sessão continua na lista sem aquela informação.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::Ms;
use crate::{sys, talks};

/// O que a sessão está fazendo, como o Claude conta.
#[derive(Clone, Copy, PartialEq, Debug, Serialize, Deserialize)]
pub enum Status {
    /// No meio de um turno.
    Busy,
    /// O turno acabou.
    Idle,
    /// O turno acabou, com um comando ainda rodando em segundo plano.
    Shell,
    /// Espera a pessoa: uma resposta, uma permissão ou outra coisa.
    Question,
    Permission,
    /// Uma mensagem de outra sessão, que ela só lê depois do ok da pessoa.
    Held,
    Waiting,
    /// A janela abriu, e o Claude ainda não a registrou.
    Opening,
    /// Está nisso há tempo demais: ele fez uma pergunta antes de começar, como se a pasta é de confiança.
    Stuck,
    /// Um estado que não existia quando isto foi escrito.
    Unknown,
}

impl Status {
    /// Parou até a pessoa fazer alguma coisa?
    pub fn waits(self) -> bool {
        matches!(self, Self::Question | Self::Permission | Self::Held | Self::Waiting | Self::Stuck)
    }

    /// O turno acabou?
    pub fn done(self) -> bool {
        matches!(self, Self::Idle | Self::Shell)
    }

    pub fn text(self) -> &'static str {
        match self {
            Self::Busy => "trabalhando",
            Self::Idle => "terminou",
            Self::Shell => "comando rodando",
            Self::Question => "pergunta",
            Self::Permission => "permissão",
            Self::Held => "espera seu ok lá",
            Self::Waiting => "espera você",
            Self::Opening => "abrindo",
            Self::Stuck => "espera você para começar",
            Self::Unknown => "sem informação",
        }
    }
}

#[derive(Clone, PartialEq, Debug)]
pub struct Live {
    /// O número da conversa.
    pub id: String,
    pub pid: u32,
    /// A pasta de configuração do Claude em que ela está.
    pub root: PathBuf,
    pub dir: PathBuf,
    pub name: String,
    /// O nome foi inventado a partir da pasta: o título da conversa diz mais.
    pub derived: bool,
    /// Aberta por um script (`claude -p`), e não por uma pessoa.
    pub auto: bool,
    pub status: Status,
    /// Desde quando está neste estado.
    pub since: Ms,
    /// Quando a pessoa fez o último pedido. Zero se ela ainda não fez nenhum desde que a sessão abriu.
    pub asked: Ms,
    /// Para onde mandar mensagem.
    pub address: Option<String>,
    pub version: String,
}

impl Live {
    /// Uma sessão que acabou de ser aberta. O resto só se sabe quando o Claude a registrar.
    pub fn new(id: String, pid: u32, dir: &Path, now: Ms) -> Self {
        Self {
            id,
            pid,
            root: PathBuf::new(),
            dir: dir.into(),
            name: dir.file_name().map(|name| talks::clean(&name.to_string_lossy())).unwrap_or_default(),
            derived: false,
            auto: false,
            status: Status::Opening,
            since: now,
            asked: 0,
            address: None,
            version: String::new(),
        }
    }
}

/// As sessões abertas em todas estas pastas de configuração.
pub fn open(roots: &[PathBuf]) -> Vec<Live> {
    let mut all: Vec<Live> = Vec::new();
    for root in roots {
        for live in talks::sessions(root).filter_map(|(pid, data)| read(root, pid, &data)) {
            // a mesma pasta pode estar duas vezes na lista, por um link
            if !all.iter().any(|other| other.id == live.id) {
                all.push(live);
            }
        }
    }
    all
}

fn read(root: &Path, pid: u32, data: &[u8]) -> Option<Live> {
    let data: Value = serde_json::from_slice(data).ok()?;
    let text = |key: &str| data.get(key).and_then(Value::as_str).unwrap_or_default();
    let when = |key: &str| data.get(key).and_then(Value::as_u64).unwrap_or(0);
    let (id, dir) = (text("sessionId"), text("cwd"));
    if !talks::is_id(id) || dir.is_empty() {
        return None;
    }
    let status = match (text("status"), text("waitingFor")) {
        ("busy", _) => Status::Busy,
        ("idle", _) => Status::Idle,
        ("shell", _) => Status::Shell,
        ("waiting", "input needed") => Status::Question,
        ("waiting", "permission prompt") => Status::Permission,
        ("waiting", _) => Status::Waiting,
        _ => Status::Unknown,
    };
    let socket = Some(text("messagingSocketPath")).filter(|path| !path.is_empty());
    Some(Live {
        id: id.into(),
        pid,
        root: root.into(),
        dir: sys::usual(dir.into()),
        name: talks::clean(text("name")),
        derived: text("nameSource") == "derived",
        auto: text("entrypoint").starts_with("sdk"),
        status,
        since: when("statusUpdatedAt"),
        asked: when("promptedAt"),
        address: socket.map(|path| format!("uds:{path}")),
        version: text("version").into(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const A: &str = "aaaaaaaa-0000-4000-8000-000000000001";

    fn text(more: &str) -> String {
        format!(r#"{{"sessionId":"{A}","cwd":"/x/loja"{more}}}"#)
    }

    #[test]
    fn le_o_estado_de_uma_sessao() {
        let full = text(
            r#","kind":"interactive","entrypoint":"cli","name":"frete","nameSource":"auto","status":"waiting",
            "waitingFor":"input needed","statusUpdatedAt":1798256000123,"promptedAt":1798256000100,"messagingSocketPath":"/run/7.sock","version":"2.1.358""#,
        );
        let live = read(Path::new("/c"), 7, full.as_bytes()).unwrap();
        let want = Live {
            id: A.into(),
            pid: 7,
            root: "/c".into(),
            dir: "/x/loja".into(),
            name: "frete".into(),
            derived: false,
            auto: false,
            status: Status::Question,
            since: 1_798_256_000_123,
            asked: 1_798_256_000_100,
            address: Some("uds:/run/7.sock".into()),
            version: "2.1.358".into(),
        };
        assert_eq!(live, want);

        let status = |more: &str| read(Path::new("/c"), 7, text(more).as_bytes()).unwrap().status;
        assert_eq!(status(r#","status":"busy""#), Status::Busy);
        assert_eq!(status(r#","status":"idle""#), Status::Idle);
        assert_eq!(status(r#","status":"shell""#), Status::Shell);
        assert_eq!(status(r#","status":"waiting","waitingFor":"permission prompt""#), Status::Permission);
        assert_eq!(status(r#","status":"waiting","waitingFor":"novidade""#), Status::Waiting);
        assert_eq!(status(r#","status":"waiting""#), Status::Waiting);
    }

    #[test]
    fn automatica_e_a_que_um_script_abriu() {
        let auto = |more: &str| read(Path::new("/c"), 7, text(more).as_bytes()).unwrap().auto;
        // o `kind` das duas é o mesmo
        assert!(auto(r#","kind":"interactive","entrypoint":"sdk-cli""#));
        assert!(auto(r#","kind":"interactive","entrypoint":"sdk-py""#));
        assert!(!auto(r#","kind":"interactive","entrypoint":"cli""#));
        assert!(!auto(""));
    }

    /// Se o formato mudar, some só o que mudou.
    #[test]
    fn formato_estranho_nao_derruba() {
        let odd = text(r#","status":{"novo":1},"name":7,"statusUpdatedAt":"ontem","messagingSocketPath":null"#);
        let live = read(Path::new("/c"), 7, odd.as_bytes()).unwrap();
        assert_eq!((live.status, &*live.name, live.since, live.address), (Status::Unknown, "", 0, None));
        // sem a conversa ou sem a pasta não há o que mostrar
        for bad in ["", "{", "[]", "null", r#"{"cwd":"/x"}"#, &text("").replace("cwd", "pasta"), &text("").replace(A, "../../x")] {
            assert_eq!(read(Path::new("/c"), 7, bad.as_bytes()), None, "{bad}");
        }
    }

    #[test]
    fn junta_as_pastas_de_configuracao() {
        let tmp = std::env::temp_dir().join(format!("devtator-abertas-{}", std::process::id()));
        let pid = std::process::id();
        let began = crate::sys::started(&pid.to_string()).unwrap();
        let write = |root: &str, id: &str, began: &str| {
            let dir = tmp.join(root).join("sessions");
            std::fs::create_dir_all(&dir).unwrap();
            let data = text(&format!(r#","procStart":"{began}""#)).replace(A, id);
            std::fs::write(dir.join(format!("{pid}.json")), data).unwrap();
        };
        let other = A.replace("01", "02");
        write("um", A, &began);
        write("dois", &other, &began);
        write("tres", A, &began); // a mesma, por um link
        write("quatro", &A.replace("01", "03"), "1"); // o processo já é outro
        let roots = ["um", "dois", "tres", "quatro", "nada"].map(|root| tmp.join(root));
        let got: Vec<_> = open(&roots).into_iter().map(|live| (live.id, live.root)).collect();
        assert_eq!(got, [(A.to_string(), tmp.join("um")), (other, tmp.join("dois"))]);
        std::fs::remove_dir_all(&tmp).unwrap();
    }
}
