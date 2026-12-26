//! O que fica guardado entre uma abertura e outra: o objetivo e as etapas de cada sessão, as mensagens
//! enviadas e quais conversas são de um gerente.

use std::collections::HashSet;
use std::fs::{self, File};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

use serde::{Deserialize, Serialize};

use super::history::Fate;
use super::{Ms, short};
use crate::{config, sys, talks};

/// Quantas etapas um plano tem.
pub const STEPS: std::ops::RangeInclusive<usize> = 3..=5;
/// Tamanho dos textos de um plano, em letras: eles aparecem numa coluna estreita.
const MAX_GOAL: usize = 200;
const MAX_TEXT: usize = 120;
/// Plano que ninguém muda há 60 dias é apagado.
const OLD: Ms = 60 * 86400 * 1000;
/// Quanto ler do fim do registro.
const MAX_LOG: usize = 1 << 20;

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub struct Step {
    #[serde(rename = "nome")]
    pub name: String,
    #[serde(rename = "feita")]
    pub done: bool,
}

/// O objetivo de uma sessão e em que ponto ela está, como o gerente entendeu.
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub struct Plan {
    #[serde(rename = "objetivo")]
    pub goal: String,
    #[serde(rename = "etapas")]
    pub steps: Vec<Step>,
    #[serde(rename = "proxima")]
    pub next: String,
    /// O que falta a pessoa responder.
    #[serde(rename = "espera", default)]
    pub waits: String,
    #[serde(rename = "quando", default)]
    pub when: Ms,
    /// Ela estava parada numa caixa do Claude, uma pergunta ou uma permissão, que some quando a pessoa responde.
    #[serde(rename = "parada", default)]
    pub stuck: bool,
}

impl Plan {
    /// Deixa cada texto numa linha. O erro diz ao modelo o que corrigir.
    pub fn tidy(mut self) -> Result<Self, String> {
        self.goal = short(&self.goal, MAX_GOAL);
        self.next = short(&self.next, MAX_TEXT);
        self.waits = short(&self.waits, MAX_TEXT);
        self.steps.iter_mut().for_each(|step| step.name = short(&step.name, MAX_TEXT));
        if !STEPS.contains(&self.steps.len()) || self.steps.iter().any(|step| step.name.is_empty()) {
            return Err(format!("o plano precisa de {} a {} etapas, todas com nome", STEPS.start(), STEPS.end()));
        }
        if self.goal.is_empty() || self.next.is_empty() {
            return Err("o plano precisa do objetivo e da próxima ação".into());
        }
        Ok(self)
    }

    pub fn done(&self) -> usize {
        self.steps.iter().filter(|step| step.done).count()
    }
}

/// Uma mensagem do gerente a uma sessão.
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub struct Sent {
    #[serde(rename = "quando")]
    pub when: Ms,
    /// A mesma hora, para quem abrir o arquivo.
    #[serde(rename = "hora")]
    pub date: String,
    /// A pasta do gerente que mandou.
    #[serde(rename = "gerente")]
    pub scope: PathBuf,
    #[serde(rename = "sessao")]
    pub to: String,
    #[serde(rename = "nome")]
    pub name: String,
    #[serde(rename = "pasta")]
    pub dir: PathBuf,
    #[serde(rename = "mensagem")]
    pub text: String,
    #[serde(rename = "motivo")]
    pub why: String,
    /// O número que o Claude deu a ela.
    #[serde(rename = "numero")]
    pub msg: String,
    #[serde(rename = "estado")]
    pub fate: Fate,
}

/// O registro só cresce: o que aconteceu depois com uma mensagem é outra linha.
#[derive(Serialize, Deserialize)]
struct News {
    #[serde(rename = "numero")]
    msg: String,
    #[serde(rename = "estado")]
    fate: Fate,
}

/// O número vira nome de arquivo: só passa se for mesmo o de uma conversa.
fn plan_path(data: &Path, id: &str) -> io::Result<PathBuf> {
    match talks::is_id(id) {
        true => Ok(data.join("planos").join(format!("{id}.json"))),
        false => Err(io::Error::other("isto não é o número de uma conversa")),
    }
}

fn log_path(data: &Path) -> PathBuf {
    data.join("registro.jsonl")
}

/// Uma linha de uma vez só: dois processos podem escrever juntos.
fn append(path: &Path, line: &str) -> io::Result<()> {
    sys::private_dir(path.parent().unwrap_or(Path::new("/")))?;
    File::options().create(true).append(true).open(path)?.write_all(format!("{line}\n").as_bytes())
}

pub fn plan(data: &Path, id: &str) -> Option<Plan> {
    let path = plan_path(data, id).ok()?;
    serde_json::from_slice(&fs::read(path).ok()?).ok()
}

pub fn save_plan(data: &Path, id: &str, plan: &Plan) -> io::Result<()> {
    config::write(&plan_path(data, id)?, &serde_json::to_string(plan)?)
}

/// `26/12/2026 14:32`, no horário local.
pub fn date(when: Ms) -> String {
    let at = sys::local_time((when / 1000) as i64);
    format!("{:02}/{:02}/{} {:02}:{:02}", at.day, at.month, at.year, at.hour, at.minute)
}

pub fn log(data: &Path, sent: &Sent) -> io::Result<()> {
    append(&log_path(data), &serde_json::to_string(sent)?)
}

pub fn update(data: &Path, msg: &str, fate: Fate) -> io::Result<()> {
    append(&log_path(data), &serde_json::to_string(&News { msg: msg.into(), fate })?)
}

/// Se não mudou, não há mensagem nova.
pub fn log_size(data: &Path) -> u64 {
    fs::metadata(log_path(data)).map_or(0, |m| m.len())
}

/// As últimas mensagens, da mais antiga para a mais nova, com o que aconteceu com cada uma.
pub fn sent(data: &Path) -> Vec<Sent> {
    let text = fs::read(log_path(data)).unwrap_or_default();
    let mut all: Vec<Sent> = Vec::new();
    for line in text[text.len().saturating_sub(MAX_LOG)..].split(|b| *b == b'\n') {
        if let Ok(sent) = serde_json::from_slice(line) {
            all.push(sent);
        } else if let Ok(news) = serde_json::from_slice::<News>(line) {
            all.iter_mut().filter(|sent| sent.msg == news.msg).for_each(|sent| sent.fate = news.fate);
        }
    }
    all
}

/// Anota que a conversa `id` é de um gerente: ela não é uma sessão para acompanhar nem para continuar.
pub fn remember(data: &Path, id: &str) -> io::Result<()> {
    if own_talks(data).contains(id) { Ok(()) } else { append(&data.join("conversas"), id) }
}

/// As conversas que são de um gerente.
pub fn own_talks(data: &Path) -> HashSet<String> {
    fs::read_to_string(data.join("conversas")).unwrap_or_default().lines().map(str::to_string).collect()
}

/// Apaga os planos de conversas esquecidas.
pub fn sweep(data: &Path, now: Ms) {
    for path in talks::list(&data.join("planos")) {
        let when = path.metadata().and_then(|m| m.modified()).ok().and_then(|t| t.duration_since(UNIX_EPOCH).ok());
        if when.is_some_and(|when| when.as_millis() as Ms + OLD < now) {
            let _ = fs::remove_file(path);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const A: &str = "aaaaaaaa-0000-4000-8000-000000000001";
    const B: &str = "bbbbbbbb-0000-4000-8000-000000000002";

    fn scratch(name: &str) -> PathBuf {
        let tmp = std::env::temp_dir().join(format!("devtator-guardado-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&tmp);
        tmp
    }

    fn plan_of(steps: usize) -> Plan {
        let step = |i| Step { name: format!("etapa {i}"), done: i < 2 };
        Plan {
            goal: "Calcular o frete por faixa de CEP".into(),
            steps: (0..steps).map(step).collect(),
            next: "teste do cupom".into(),
            waits: String::new(),
            when: 7,
            stuck: false,
        }
    }

    #[test]
    fn plano_tem_de_tres_a_cinco_etapas() {
        for ok in 3..=5 {
            assert_eq!(plan_of(ok).tidy(), Ok(plan_of(ok)));
        }
        for bad in [0, 2, 6] {
            assert!(plan_of(bad).tidy().unwrap_err().contains("de 3 a 5 etapas"), "{bad}");
        }
        assert_eq!(plan_of(5).done(), 2);
        // texto de outra sessão pode trazer linhas, códigos do terminal e coisa demais
        let odd = Plan { goal: " Frete\n\u{1b}[31mpor CEP ".into(), next: "x".repeat(999), waits: "2 ou 3?\n".into(), ..plan_of(3) };
        let got = odd.tidy().unwrap();
        assert_eq!((&*got.goal, &*got.waits), ("Frete [31mpor CEP", "2 ou 3?"));
        assert_eq!(got.next.chars().count(), MAX_TEXT);
        assert!(got.next.ends_with('…'));
        for empty in [Plan { goal: " ".into(), ..plan_of(3) }, Plan { next: "".into(), ..plan_of(3) }] {
            assert!(empty.tidy().is_err());
        }
    }

    #[test]
    fn guarda_o_plano_de_cada_sessao() {
        let data = scratch("plano");
        assert_eq!(plan(&data, A), None);
        save_plan(&data, A, &plan_of(3)).unwrap();
        save_plan(&data, B, &plan_of(4)).unwrap();
        assert_eq!((plan(&data, A), plan(&data, B)), (Some(plan_of(3)), Some(plan_of(4))));
        // só o número de uma conversa vira nome de arquivo
        assert!(save_plan(&data, "../fora", &plan_of(3)).is_err());
        assert_eq!(plan(&data, "../fora"), None);
        fs::write(data.join(format!("planos/{A}.json")), "{\"objetivo\":7}").unwrap();
        assert_eq!(plan(&data, A), None);
        // depois de 60 dias sem mudar, some
        let now = super::super::now();
        sweep(&data, now);
        assert!(plan(&data, B).is_some());
        sweep(&data, now + OLD + 60_000);
        assert!(plan(&data, B).is_none());
        fs::remove_dir_all(&data).unwrap();
    }

    #[test]
    fn registro_conta_o_que_aconteceu_depois() {
        let data = scratch("registro");
        assert!(sent(&data).is_empty());
        let one = |msg: &str, text: &str| Sent {
            when: 1000,
            date: date(1000),
            scope: "/x".into(),
            to: A.into(),
            name: "frete".into(),
            dir: "/x/loja".into(),
            text: text.into(),
            why: "você pediu".into(),
            msg: msg.into(),
            fate: Fate::Sent,
        };
        log(&data, &one("m1", "pare\ndepois dos testes")).unwrap();
        log(&data, &one("m2", "a API mudou")).unwrap();
        update(&data, "m1", Fate::Held).unwrap();
        update(&data, "m1", Fate::Delivered).unwrap();
        update(&data, "de outra", Fate::Delivered).unwrap();
        // uma linha estragada à mão não leva as outras
        File::options().append(true).open(data.join("registro.jsonl")).unwrap().write_all(b"lixo\n{}\n").unwrap();
        log(&data, &one("m3", "oi")).unwrap();
        let got: Vec<_> = sent(&data).into_iter().map(|s| (s.msg, s.fate, s.text)).collect();
        let want = [("m1", Fate::Delivered, "pare\ndepois dos testes"), ("m2", Fate::Sent, "a API mudou"), ("m3", Fate::Sent, "oi")];
        assert_eq!(got, want.map(|(m, f, t)| (m.to_string(), f, t.to_string())));
        // uma mensagem por linha, com nomes que dá para ler
        let text = fs::read_to_string(data.join("registro.jsonl")).unwrap();
        assert_eq!(text.lines().count(), 8);
        for key in ["\"hora\":\"", "\"mensagem\":\"", "\"motivo\":\"", "\"estado\":\"enviada\""] {
            assert!(text.lines().next().unwrap().contains(key), "{key}");
        }
        fs::remove_dir_all(&data).unwrap();
    }

    #[test]
    fn a_hora_para_ler() {
        let text = date(1_798_256_013_310); // 26/12/2026 03:33 em UTC
        let (day, hour) = text.split_once(' ').unwrap();
        assert!(["25/12/2026", "26/12/2026"].contains(&day), "{text}");
        assert!([":33", ":03", ":18", ":48"].contains(&&hour[2..]), "{text}"); // há fusos de meia hora
    }

    #[test]
    fn conversas_que_sao_de_um_gerente() {
        let data = scratch("conversas");
        assert!(own_talks(&data).is_empty());
        remember(&data, A).unwrap();
        remember(&data, B).unwrap();
        remember(&data, A).unwrap();
        assert_eq!(own_talks(&data), HashSet::from([A.to_string(), B.to_string()]));
        assert_eq!(fs::read_to_string(data.join("conversas")).unwrap().lines().count(), 2);
        fs::remove_dir_all(&data).unwrap();
    }
}
