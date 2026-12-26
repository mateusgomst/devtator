//! A conversa de uma sessão aberta, lida aos poucos: a cada vez, só o que foi acrescentado.
//!
//! Daqui saem os arquivos que ela mudou, quem começou o turno e o que aconteceu com as mensagens entre
//! sessões. O formato é interno do Claude, então a linha que não for entendida é pulada.

use std::collections::{HashMap, HashSet};
use std::fs::{self, File};
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};

use memchr::{memchr, memmem};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::Ms;
use crate::talks;

/// Quanto ler do fim de uma conversa que já existia: o que importa aqui aconteceu há pouco.
const TAIL: u64 = 4 << 20;
/// Linha maior que isto é pulada, para uma imagem colada não encher a memória.
const MAX_LINE: usize = 8 << 20;

/// O que aconteceu com uma mensagem enviada a outra sessão.
#[derive(Clone, Copy, PartialEq, Debug, Serialize, Deserialize)]
pub enum Fate {
    #[serde(rename = "enviada")]
    Sent,
    #[serde(rename = "entregue")]
    Delivered,
    /// Espera a pessoa aprovar na sessão que recebeu.
    #[serde(rename = "retida")]
    Held,
    #[serde(rename = "recusada")]
    Refused,
    #[serde(rename = "expirou")]
    Expired,
    #[serde(rename = "falhou")]
    Failed,
}

impl Fate {
    /// Espera a pessoa?
    pub fn waits(self) -> bool {
        self == Self::Held
    }

    pub fn text(self) -> &'static str {
        match self {
            Self::Sent => "enviada",
            Self::Delivered => "entregue",
            Self::Held => "espera seu ok lá",
            Self::Refused => "recusada",
            Self::Expired => "expirou",
            Self::Failed => "falhou",
        }
    }
}

/// Um comando do Bash que terminou sem contar o que mudou.
#[derive(Clone, PartialEq, Debug)]
pub struct Command {
    pub dir: PathBuf,
    pub from: Ms,
    pub to: Ms,
}

/// O que a conversa conta.
#[derive(Default)]
pub struct Facts {
    /// Quando cada arquivo foi mudado por último, por ela ou por um subagente dela.
    pub edits: HashMap<PathBuf, Ms>,
    pub commands: Vec<Command>,
    /// Quando o turno começou, e o endereço da sessão que o começou, se foi uma.
    pub began: Ms,
    pub from: Option<String>,
    /// A última vez em que a pessoa escreveu ou respondeu a uma pergunta, e a última em que escreveu.
    pub person: Ms,
    pub typed: Ms,
    /// As mensagens de outras sessões que chegaram a ela.
    pub received: HashSet<String>,
    /// A última mensagem que ela reteve: de quem, e quando.
    pub held: Option<(String, Ms)>,
    /// O que aconteceu com as mensagens que ela mandou.
    pub fates: HashMap<String, Fate>,
    pub title: String,
    /// O título é o que a pessoa escolheu.
    chosen: bool,
    /// Quando começou cada comando do Bash que ainda não terminou.
    running: HashMap<String, Ms>,
}

/// O que uma linha precisa ter para valer a pena interpretar: a maioria não interessa aqui.
const KEYS: [&str; 6] =
    ["\"turnOrigin\"", "\"toolUseResult\"", "\"tool_use\"", "\"queued_command\"", "\"informational\"", "Title\""];

/// Um arquivo que só cresce.
struct Tail {
    path: PathBuf,
    at: u64,
    /// Quanto ler do fim, se ele já for grande na primeira vez.
    back: u64,
    /// A linha que chegou pela metade.
    partial: Vec<u8>,
    /// Estamos no meio de uma linha que não interessa.
    skip: bool,
}

pub struct History {
    main: Tail,
    /// Os subagentes escrevem cada um no seu arquivo.
    agents: Vec<Tail>,
    pub facts: Facts,
}

impl Tail {
    fn new(path: PathBuf, back: u64) -> Self {
        Self { path, at: 0, back, partial: Vec::new(), skip: false }
    }

    /// Entrega as linhas novas, uma por uma.
    fn read(&mut self, line: &mut dyn FnMut(&[u8])) {
        let len = fs::metadata(&self.path).map_or(0, |m| m.len());
        if len < self.at {
            *self = Self::new(std::mem::take(&mut self.path), self.back); // encolheu: é outro arquivo
        }
        if len == self.at {
            return;
        }
        let Ok(mut file) = File::open(&self.path) else { return };
        if self.at == 0 && len > self.back {
            (self.at, self.skip) = (len - self.back, true);
        }
        if file.seek(SeekFrom::Start(self.at)).is_err() {
            return;
        }
        let mut buf = vec![0; 1 << 16];
        while let Ok(n) = file.read(&mut buf) {
            if n == 0 {
                break;
            }
            self.at += n as u64;
            let mut rest = &buf[..n];
            while let Some(end) = memchr(b'\n', rest) {
                if !std::mem::take(&mut self.skip) {
                    self.partial.extend(&rest[..end]);
                    line(&self.partial);
                }
                self.partial.clear();
                self.partial.shrink_to(1 << 16);
                rest = &rest[end + 1..];
            }
            if !self.skip {
                self.partial.extend(rest);
            }
            if self.partial.len() > MAX_LINE {
                (self.partial, self.skip) = (Vec::new(), true);
            }
        }
    }
}

impl Facts {
    /// Guarda o que a linha conta. `own`: ela é da própria sessão, e não de um subagente.
    fn note(&mut self, line: &[u8], own: bool) {
        if !KEYS.iter().any(|key| memmem::find(line, key.as_bytes()).is_some()) {
            return;
        }
        let Ok(data) = serde_json::from_slice::<Value>(line) else { return };
        let when = data["timestamp"].as_str().and_then(moment).unwrap_or(0);
        match data["type"].as_str().unwrap_or_default() {
            "user" => {
                self.result(&data, when);
                if own {
                    self.prompt(&data, when);
                }
            }
            "assistant" => {
                for call in data["message"]["content"].as_array().into_iter().flatten() {
                    if let (Some("Bash" | "PowerShell"), Some(id)) = (call["name"].as_str(), call["id"].as_str()) {
                        self.running.insert(id.into(), when);
                    }
                }
            }
            // o que chegou no meio de um turno
            "attachment" if own && data["attachment"]["type"] == "queued_command" => {
                let origin = &data["attachment"]["origin"];
                match origin["kind"].as_str() {
                    Some("human") => (self.from, self.person, self.typed) = (None, when, when),
                    Some("peer") => self.receive(origin),
                    _ => self.fates.extend(data["attachment"]["prompt"].as_str().and_then(fate)),
                }
            }
            "system" if own && data["subtype"] == "informational" => {
                let held = data["content"].as_str().and_then(|text| text.strip_prefix("Held peer message — from "));
                if let Some(from) = held.and_then(|text| text.split_whitespace().next()) {
                    self.held = Some((from.into(), when));
                }
            }
            "custom-title" => {
                if let Some(title) = data["customTitle"].as_str() {
                    (self.title, self.chosen) = (talks::clean(title), true);
                }
            }
            "ai-title" if !self.chosen => {
                self.title = data["aiTitle"].as_str().map(talks::clean).unwrap_or_default();
            }
            _ => {}
        }
    }

    /// Um pedido que começa um turno.
    fn prompt(&mut self, data: &Value, when: Ms) {
        // o resumo da compactação herda a origem do turno em que foi feito
        let Some(origin) = data["turnOrigin"].as_str().filter(|_| data["isCompactSummary"] != true) else { return };
        (self.began, self.from) = (when, None);
        match origin {
            "human" => (self.person, self.typed) = (when, when),
            "peer" => {
                self.receive(&data["origin"]);
                self.from = data["origin"]["from"].as_str().map(str::to_string);
            }
            _ => {}
        }
        if origin == "system" {
            self.fates.extend(data["message"]["content"].as_str().and_then(fate));
        }
    }

    fn receive(&mut self, origin: &Value) {
        self.received.extend(origin["msg_id"].as_str().map(str::to_string));
    }

    /// O que uma ferramenta devolveu.
    fn result(&mut self, data: &Value, when: Ms) {
        let result = &data["toolUseResult"];
        if result["answers"].as_object().is_some_and(|answers| !answers.is_empty()) {
            self.person = when;
        }
        if result.get("structuredPatch").is_some() {
            self.edits.extend(result["filePath"].as_str().map(|file| (file.into(), when)));
        }
        if result.get("stdout").is_none() {
            return;
        }
        let blocks = data["message"]["content"].as_array();
        let call = blocks.and_then(|blocks| blocks.iter().find_map(|block| block["tool_use_id"].as_str()));
        let from = call.and_then(|id| self.running.remove(id));
        if let Some(diff) = result.get("bashEditDiff") {
            for file in ["changedFiles", "createdFiles"].iter().filter_map(|key| diff[*key].as_array()).flatten() {
                self.edits.extend(file.as_str().map(|file| (file.into(), when)));
            }
        } else if let (Some(from), Some(dir), None) = (from, data["cwd"].as_str(), result.get("backgroundTaskId")) {
            self.commands.push(Command { dir: dir.into(), from, to: when });
        }
    }
}

impl History {
    pub fn new(path: PathBuf) -> Self {
        Self { main: Tail::new(path, TAIL), agents: Vec::new(), facts: Facts::default() }
    }

    pub fn path(&self) -> &Path {
        &self.main.path
    }

    /// Lê o que foi acrescentado desde a última vez.
    pub fn read(&mut self) {
        let facts = &mut self.facts;
        self.main.read(&mut |line| facts.note(line, true));
        let agents = self.main.path.with_extension("").join("subagents");
        let runs = talks::list(&agents.join("workflows"));
        for path in std::iter::once(agents).chain(runs).flat_map(|dir| talks::list(&dir)) {
            if path.extension().is_some_and(|e| e == "jsonl") && !self.agents.iter().any(|agent| agent.path == path) {
                self.agents.push(Tail::new(path, TAIL));
            }
        }
        for agent in &mut self.agents {
            agent.read(&mut |line| facts.note(line, false));
        }
    }
}

/// As linhas inteiras que há nos últimos `back` bytes de um arquivo.
pub fn lines(path: &Path, back: u64, line: &mut dyn FnMut(&[u8])) {
    Tail::new(path.into(), back).read(line);
}

/// Onde está a conversa `id`. O nome da pasta vem da pasta do projeto; se não bater, procura.
pub fn find(root: &Path, dir: &Path, id: &str) -> Option<PathBuf> {
    let (projects, name) = (root.join("projects"), format!("{id}.jsonl"));
    let usual = projects.join(talks::folder(dir));
    std::iter::once(usual).chain(talks::list(&projects)).map(|dir| dir.join(&name)).find(|path| path.is_file())
}

/// `2026-12-26T03:33:33.310Z`, como o Claude escreve.
pub fn moment(text: &str) -> Option<Ms> {
    let n = |from, to| text.get(from..to)?.parse::<u64>().ok();
    // o ano começa em março: o dia que sobra no bissexto fica no fim
    let (year, month) = match (n(0, 4)?, n(5, 7)?) {
        (year, month @ 1..=2) => (year.checked_sub(1)?, month + 9),
        (year, month) => (year, month.checked_sub(3)?),
    };
    let days = year * 365 + year / 4 - year / 100 + year / 400 + (month * 153 + 2) / 5 + n(8, 10)?;
    let secs = days.checked_sub(719_469)? * 86400 + n(11, 13)? * 3600 + n(14, 16)? * 60 + n(17, 19)?;
    Some(secs * 1000 + n(20, 23).unwrap_or(0))
}

/// O número da mensagem e o que aconteceu com ela, no aviso que o Claude dá a quem mandou.
fn fate(text: &str) -> Option<(String, Fate)> {
    let text = text.strip_prefix("[Cross-session delivery notice]")?;
    let id = text.split("msg_id: ").nth(1)?.get(..36).filter(|id| talks::is_id(id))?;
    let has = |words: &[&str]| words.iter().any(|word| text.contains(word));
    let fate = match () {
        // o aviso de retida também fala do que pode vir depois: ela é a primeira
        _ if has(&["was held"]) => Fate::Held,
        _ if has(&["released"]) => Fate::Delivered,
        _ if has(&["refused", "denied", "declined"]) => Fate::Refused,
        _ if has(&["expired", "dropped"]) => Fate::Expired,
        _ => return None,
    };
    Some((id.into(), fate))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    const SOCK: &str = "uds:/run/user/1000/cc-socks/7.sock";

    fn scratch(name: &str) -> PathBuf {
        let tmp = std::env::temp_dir().join(format!("devtator-historia-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&tmp);
        fs::create_dir_all(&tmp).unwrap();
        tmp
    }

    fn append(path: &Path, text: &str) {
        File::options().create(true).append(true).open(path).unwrap().write_all(text.as_bytes()).unwrap();
    }

    /// Uma linha no segundo `sec` das 03:30 de 26/12/2026.
    fn line(sec: u32, rest: &str) -> String {
        format!("{{\"timestamp\":\"2026-12-26T03:30:{sec:02}.000Z\",\"cwd\":\"/x/loja\",{rest}}}\n")
    }

    fn at(sec: Ms) -> Ms {
        1_798_255_800_000 + sec * 1000
    }

    fn prompt(sec: u32, origin: &str, text: &str) -> String {
        line(sec, &format!(r#""type":"user","turnOrigin":"{origin}","message":{{"role":"user","content":"{text}"}}"#))
    }

    #[test]
    fn a_hora_como_o_claude_escreve() {
        assert_eq!(moment("1970-01-01T00:00:00.000Z"), Some(0));
        assert_eq!(moment("2026-12-26T03:33:33.310Z"), Some(1_798_256_013_310));
        assert_eq!(moment("2024-02-29T23:59:59Z"), Some(1_709_251_199_000));
        for bad in ["", "ontem", "2026-12-26", "2026-12-26Tção:33:33Z"] {
            assert_eq!(moment(bad), None, "{bad}");
        }
    }

    #[test]
    fn quem_comecou_o_turno() {
        let tmp = scratch("turno");
        let mut h = History::new(tmp.join("a.jsonl"));
        h.read(); // ainda não existe
        assert_eq!((&h.facts.from, h.facts.began, h.facts.person), (&None, 0, 0));

        append(&tmp.join("a.jsonl"), &prompt(1, "human", "arruma o frete"));
        h.read();
        assert_eq!((&h.facts.from, h.facts.began, h.facts.person), (&None, at(1), at(1)));

        let peer = format!(
            r#""type":"user","isMeta":true,"turnOrigin":"peer","origin":{{"kind":"peer","from":"{SOCK}","msg_id":"m1"}},"message":{{}}"#
        );
        append(&tmp.join("a.jsonl"), &line(5, &peer));
        h.read();
        assert_eq!((h.facts.from.as_deref(), h.facts.began, h.facts.person), (Some(SOCK), at(5), at(1)));
        assert!(h.facts.received.contains("m1"));

        // no meio do turno a mensagem vem em outro formato, e não muda quem começou
        let queued = |origin: &str| {
            format!(r#""type":"attachment","attachment":{{"type":"queued_command","commandMode":"prompt","origin":{origin}}}"#)
        };
        append(&tmp.join("a.jsonl"), &line(6, &queued(&format!(r#"{{"kind":"peer","from":"{SOCK}","msg_id":"m2"}}"#))));
        h.read();
        assert_eq!((h.facts.from.as_deref(), h.facts.received.contains("m2")), (Some(SOCK), true));
        // mas se a pessoa entra no meio, o turno passa a ser dela
        append(&tmp.join("a.jsonl"), &line(7, &queued(r#"{"kind":"human"}"#)));
        h.read();
        assert_eq!((&h.facts.from, h.facts.began, h.facts.person), (&None, at(5), at(7)));

        // um comando em segundo plano que terminou
        append(&tmp.join("a.jsonl"), &prompt(9, "task_notification", "<task-notification>"));
        h.read();
        assert_eq!((&h.facts.from, h.facts.began, h.facts.person), (&None, at(9), at(7)));
        fs::remove_dir_all(&tmp).unwrap();
    }

    /// O resumo que o Claude faz ao compactar vem como se fosse um pedido da pessoa.
    #[test]
    fn resumo_da_compactacao_nao_e_a_pessoa() {
        let tmp = scratch("resumo");
        let mut h = History::new(tmp.join("a.jsonl"));
        let summary = r#""type":"user","isCompactSummary":true,"turnOrigin":"human","message":{"role":"user","content":"resumo"}"#;
        append(&tmp.join("a.jsonl"), &(prompt(1, "human", "oi") + &prompt(2, "peer", "x") + &line(3, summary)));
        h.read();
        assert_eq!((h.facts.began, h.facts.person), (at(2), at(1)));
        // responder a uma pergunta do Claude, sim
        append(&tmp.join("a.jsonl"), &line(4, r#""type":"user","toolUseResult":{"questions":[],"answers":{"qual?":"a"}}"#));
        h.read();
        assert_eq!(h.facts.person, at(4));
        fs::remove_dir_all(&tmp).unwrap();
    }

    #[test]
    fn arquivos_que_ela_mudou() {
        let tmp = scratch("arquivos");
        let file = tmp.join("a.jsonl");
        let result = |sec, id: &str, result: &str| {
            let content = format!(r#"[{{"type":"tool_result","tool_use_id":"{id}"}}]"#);
            line(sec, &format!(r#""type":"user","message":{{"role":"user","content":{content}}},"toolUseResult":{result}"#))
        };
        let bash = |sec, id: &str| {
            let tool = format!(r#"{{"type":"tool_use","id":"{id}","name":"Bash","input":{{"command":"make"}}}}"#);
            line(sec, &format!(r#""type":"assistant","message":{{"role":"assistant","content":[{tool}]}}"#))
        };
        append(&file, &result(1, "t1", r#"{"filePath":"/x/loja/a.php","structuredPatch":[],"originalFile":null}"#));
        append(&file, &result(2, "t2", r#"{"type":"create","filePath":"/x/loja/novo.php","content":"x","structuredPatch":[]}"#));
        // só leu, ou escreveu o plano dele
        append(&file, &result(3, "t3", r#"{"type":"text","file":{"filePath":"/x/loja/lido.php"}}"#));
        append(&file, &result(3, "t3", r#"{"plan":"p","isAgent":false,"filePath":"/home/plano.md"}"#));
        append(&file, &result(3, "t3", r#""deu erro: structuredPatch filePath""#));
        // um Bash que contou o que mudou, um que não contou e um que ficou em segundo plano
        append(&file, &(bash(4, "b1") + &bash(5, "b2") + &bash(6, "b3")));
        append(&file, &result(10, "b1", r#"{"stdout":"","bashEditDiff":{"changedFiles":["/x/loja/b.php"],"createdFiles":["/x/loja/c.php"]}}"#));
        append(&file, &result(12, "b2", r#"{"stdout":"","stderr":"","interrupted":false}"#));
        append(&file, &result(13, "b3", r#"{"stdout":"","backgroundTaskId":"z"}"#));
        // e o que um subagente mudou
        fs::create_dir_all(tmp.join("a/subagents")).unwrap();
        append(&tmp.join("a/subagents/agent-1.jsonl"), &result(20, "s1", r#"{"filePath":"/x/loja/a.php","structuredPatch":[]}"#));
        append(&tmp.join("a/subagents/agent-1.meta.json"), "{}");
        fs::create_dir_all(tmp.join("a/subagents/workflows/wf_1")).unwrap();
        append(&tmp.join("a/subagents/workflows/wf_1/agent-2.jsonl"), &result(21, "s2", r#"{"filePath":"/x/loja/d.php","structuredPatch":[]}"#));

        let mut h = History::new(file);
        h.read();
        let mut got: Vec<_> = h.facts.edits.iter().map(|(file, when)| (file.to_str().unwrap(), *when)).collect();
        got.sort();
        let want = [("a.php", 20), ("b.php", 10), ("c.php", 10), ("d.php", 21), ("novo.php", 2)];
        assert_eq!(got, want.map(|(name, sec)| (format!("/x/loja/{name}"), at(sec))).each_ref().map(|(n, t)| (n.as_str(), *t)));
        assert_eq!(h.facts.commands, [Command { dir: "/x/loja".into(), from: at(5), to: at(12) }]);
        fs::remove_dir_all(&tmp).unwrap();
    }

    #[test]
    fn mensagem_retida_e_o_que_aconteceu_com_ela() {
        let tmp = scratch("retida");
        let mut h = History::new(tmp.join("a.jsonl"));
        let held = format!(r#""type":"system","subtype":"informational","content":"Held peer message — from {SOCK} [verified pid 7] (peer claims name: gerente): preview: «oi»""#);
        append(&tmp.join("a.jsonl"), &line(3, &held));
        h.read();
        assert_eq!(h.facts.held, Some((SOCK.to_string(), at(3))));

        let id = "8b9fee43-1c59-4a87-b85e-7d3b123044cd";
        let news = [
            ("sem o número, was held", None),
            ("was held by that session (recipient: uds:/x; msg_id: ID). Another notice follows on release, denial or expiry.", Some(Fate::Held)),
            ("was approved and released to that session (recipient: uds:/x; msg_id: ID).", Some(Fate::Delivered)),
            ("was denied by that session (msg_id: ID).", Some(Fate::Refused)),
            ("expired undelivered (msg_id: ID).", Some(Fate::Expired)),
            ("was refused (msg_id: ID).", Some(Fate::Refused)),
        ];
        for (text, fate) in news {
            let text = format!("[Cross-session delivery notice] Your message {}", text.replace("ID", id));
            append(&tmp.join("a.jsonl"), &prompt(4, "system", &text));
            append(&tmp.join("a.jsonl"), &prompt(5, "human", &format!("was held msg_id: {id}"))); // a pessoa falando disso
            h.read();
            assert_eq!(h.facts.fates.get(id).copied(), fate, "{text}");
        }
        fs::remove_dir_all(&tmp).unwrap();
    }

    /// O arquivo pode ser lido no meio de uma escrita, ter lixo ou ser trocado.
    #[test]
    fn linha_cortada_e_formato_estranho() {
        let tmp = scratch("cortada");
        let file = tmp.join("a.jsonl");
        let text = prompt(1, "human", "ação");
        for cut in 0..text.len() {
            let _ = fs::remove_file(&file);
            let mut h = History::new(file.clone());
            let mut out = File::create(&file).unwrap();
            out.write_all(&text.as_bytes()[..cut]).unwrap();
            h.read();
            assert_eq!(h.facts.person, 0, "{cut}");
            out.write_all(&text.as_bytes()[cut..]).unwrap();
            h.read();
            assert_eq!(h.facts.person, at(1), "{cut}");
        }
        let mut h = History::new(file.clone());
        let odd = "lixo \u{0} {{{\n[]\nnull\n{\"type\":\"user\",\"turnOrigin\":7}\n{\"type\":7,\"turnOrigin\":\"human\",\"timestamp\":[]}\n\n";
        fs::write(&file, odd.to_string() + &prompt(2, "human", "oi")).unwrap();
        h.read();
        assert_eq!(h.facts.person, at(2));
        // o arquivo encolheu: é outro
        fs::write(&file, prompt(9, "human", "oi")).unwrap();
        h.read();
        assert_eq!(h.facts.person, at(9));
        fs::remove_dir_all(&tmp).unwrap();
    }

    /// De uma conversa enorme só o fim é lido, e uma linha enorme não fica na memória.
    #[test]
    fn conversa_enorme() {
        let tmp = scratch("enorme");
        let file = tmp.join("a.jsonl");
        let edit = |name: &str, sec| {
            line(sec, &format!(r#""type":"user","toolUseResult":{{"filePath":"/x/{name}","structuredPatch":[]}}"#))
        };
        append(&file, &edit("antigo", 1));
        append(&file, &(prompt(1, "human", &"x".repeat(TAIL as usize)) + &edit("novo", 2)));
        let mut h = History::new(file.clone());
        h.read();
        assert_eq!(h.facts.edits.into_keys().collect::<Vec<_>>(), [PathBuf::from("/x/novo")]);

        let mut h = History::new(file.clone());
        h.read();
        append(&file, &prompt(3, "human", &"y".repeat(MAX_LINE + (1 << 17))));
        append(&file, &edit("depois", 4));
        h.read();
        assert!(h.facts.edits.contains_key(Path::new("/x/depois")));
        assert_eq!(h.facts.person, 0);
        assert!(h.main.partial.capacity() < MAX_LINE, "{}", h.main.partial.capacity());
        fs::remove_dir_all(&tmp).unwrap();
    }

    #[test]
    fn acha_a_conversa() {
        let tmp = scratch("acha");
        let id = "aaaaaaaa-0000-4000-8000-000000000001";
        let (here, there) = (tmp.join("projects/-x-loja"), tmp.join("projects/-outra"));
        fs::create_dir_all(&here).unwrap();
        fs::create_dir_all(&there).unwrap();
        assert_eq!(find(&tmp, Path::new("/x/loja"), id), None);
        fs::write(there.join(format!("{id}.jsonl")), "").unwrap();
        assert_eq!(find(&tmp, Path::new("/x/loja"), id), Some(there.join(format!("{id}.jsonl"))));
        fs::write(here.join(format!("{id}.jsonl")), "").unwrap();
        assert_eq!(find(&tmp, Path::new("/x/loja"), id), Some(here.join(format!("{id}.jsonl"))));
        fs::remove_dir_all(&tmp).unwrap();
    }

    #[test]
    fn titulo_da_conversa() {
        let tmp = scratch("titulo");
        let mut h = History::new(tmp.join("a.jsonl"));
        append(&tmp.join("a.jsonl"), "{\"type\":\"ai-title\",\"aiTitle\":\"Cálculo do frete\"}\n");
        h.read();
        assert_eq!(h.facts.title, "Cálculo do frete");
        append(&tmp.join("a.jsonl"), "{\"type\":\"custom-title\",\"customTitle\":\"frete\"}\n{\"type\":\"ai-title\",\"aiTitle\":\"Outro\"}\n");
        h.read();
        assert_eq!(h.facts.title, "frete"); // o que a pessoa escolheu vence
        fs::remove_dir_all(&tmp).unwrap();
    }
}
