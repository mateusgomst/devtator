//! Olha as sessões abertas uma vez por segundo, monta a lista e acorda o gerente quando há novidade.

use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use super::changes::{Changes, Clash, WINDOW};
use super::history::{self, Command, Facts, Fate, History};
use super::live::{self, Live, Status};
use super::news::News;
use super::owner::{self, Claim};
use super::store::{self, Plan, Sent};
use super::{Ms, lasted, passed, place, short};
use crate::{config, sys, talks};

/// Os arquivos por onde o motor e os subcomandos conversam, na pasta do gerente.
pub const ROWS: &str = "sessoes.json";
/// O que contar ao gerente. Quem lê, apaga.
pub const NOTICE: &str = "aviso";
/// Quem espera o próximo aviso. Só o último vale.
pub const WAITING: &str = "espera";
/// O número da conversa dele, que muda com um `/clear`.
pub const TALK: &str = "conversa";
/// O pedido de abrir uma sessão, e a resposta.
pub const ASK: &str = "abrir.json";
pub const ANSWER: &str = "aberto.json";

/// Quanto o aviso fica à espera de alguém ler.
const UNREAD: Ms = 10_000;
/// De quanto em quanto tempo procurar a conversa que ainda não tem arquivo, e perguntar ao git.
const SLOW: Ms = 5_000;
/// Diferença entre reter uma mensagem e parar por causa dela.
const NEAR: Ms = 5_000;
/// Quanto o Claude leva, no máximo, para registrar uma sessão que abriu sem perguntar nada.
const STARTING: Ms = 10_000;
/// Tamanho do nome de uma sessão, em letras.
const MAX_NAME: usize = 60;
/// A primeira versão que trava uma ferramenta se a conferência dela falhar.
const OLDEST: [u32; 3] = [2, 1, 295];

/// Uma sessão da lista.
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub struct Row {
    /// O número da conversa.
    pub id: String,
    pub pid: u32,
    pub name: String,
    pub dir: PathBuf,
    pub status: Status,
    /// Desde quando está neste estado.
    pub since: Ms,
    /// Quando a pessoa fez o último pedido. Zero se ainda não fez nenhum desde que ela abriu.
    pub asked: Ms,
    /// Quando a pessoa escreveu ou respondeu a uma pergunta nela pela última vez.
    pub person: Ms,
    /// Aberta por um script: só para leitura.
    pub auto: bool,
    /// A pasta do gerente que cuida dela, quando não é este.
    pub other: Option<PathBuf>,
    /// O que ela faz agora veio de uma mensagem deste gerente?
    pub ours: bool,
    /// As sessões que mudaram há pouco um arquivo que ela também mudou.
    pub clashes: Vec<(String, PathBuf)>,
    pub plan: Option<Plan>,
    /// Para onde mandar mensagem.
    pub address: Option<String>,
    /// O arquivo da conversa.
    pub talk: Option<PathBuf>,
}

impl Row {
    /// Este gerente pode falar com ela?
    pub fn mine(&self) -> bool {
        !self.auto && self.other.is_none()
    }

    /// O plano, se é do pedido de agora: as etapas de um pedido não servem para o próximo.
    pub fn steps(&self) -> Option<&Plan> {
        self.plan.as_ref().filter(|plan| plan.when >= self.asked)
    }

    /// O gerente leu a conversa depois que ela chegou neste estado: o plano é de agora.
    pub fn read(&self) -> bool {
        self.since > 0 && self.plan.as_ref().is_some_and(|plan| plan.when >= self.since)
    }

    /// O que falta a pessoa responder, se ela parou e o gerente já leu a conversa. O que ela perguntou por
    /// escrito vale até a pessoa falar, mesmo que ande por outro motivo. O de uma caixa do Claude acaba com ela.
    pub fn asks(&self) -> Option<&str> {
        let stopped = self.status.done() || self.status.waits();
        let open = |plan: &&Plan| self.read() || !plan.stuck && (1..=plan.when).contains(&self.person);
        let plan = self.plan.as_ref().filter(|_| stopped).filter(open)?;
        Some(&*plan.waits).filter(|text| !text.is_empty())
    }

    /// Espera a pessoa?
    pub fn waits(&self) -> bool {
        self.status.waits() || self.asks().is_some()
    }

    /// O estado em palavras: `pergunta há 4 min`.
    pub fn state(&self, now: Ms) -> String {
        let text = match self.status {
            status if status.done() && self.asks().is_some() => Status::Question.text(),
            Status::Idle if self.asked == 0 => "aberta",
            status => status.text(),
        };
        match lasted(now.saturating_sub(self.since)) {
            time if time.is_empty() || self.since == 0 => text.into(),
            time => format!("{text} há {time}"),
        }
    }

    /// Como falar dela com o gerente: nome, pasta, o começo do número e por que ele não pode escrever a ela.
    pub fn label(&self, scope: &Path) -> String {
        let only = match &self.other {
            _ if self.auto => " (automática)".into(),
            Some(other) => format!(" (com o gerente de {})", place(scope, other)),
            None => String::new(),
        };
        format!("«{}» {} [{}]{only}", self.name, place(scope, &self.dir), short_id(&self.id))
    }
}

/// O que há em volta de um gerente.
pub struct Around {
    /// A sessão dele mesmo, se já abriu.
    pub me: Option<Live>,
    /// As sessões da pasta dele, e a pasta do gerente que cuida de cada uma, quando é outro.
    pub sessions: Vec<(Live, Option<PathBuf>)>,
}

/// Lê tudo de novo a cada vez: quem pergunta pode ser a trava de uma mensagem.
pub fn around(data: &Path, roots: &[PathBuf], scope: &Path, talk: &str) -> Around {
    let (owners, own) = (owner::live(data), store::own_talks(data));
    let mut around = Around { me: None, sessions: Vec::new() };
    for live in live::open(roots) {
        if live.id == talk {
            around.me = Some(live);
        } else if live.dir.starts_with(scope) && !own.contains(&live.id) {
            let owner = owner::nearest(&owners, &live.dir).map(|owner| owner.scope.clone());
            around.sessions.push((live, owner.filter(|other| other != scope)));
        }
    }
    around
}

/// O pedido do gerente para abrir uma sessão.
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub struct Ask {
    /// A resposta leva o mesmo número.
    pub number: u32,
    pub dir: PathBuf,
    pub text: String,
}

/// A resposta da janela. Sem erro, a sessão abriu.
#[derive(Serialize, Deserialize)]
pub struct Answer {
    pub number: u32,
    pub error: Option<String>,
}

/// O que a janela mostra.
#[derive(Clone, PartialEq, Debug, Default)]
pub struct View {
    pub rows: Vec<Row>,
    /// As mensagens dele às sessões desta pasta.
    pub sent: Vec<Sent>,
    /// O próprio gerente parou à espera da pessoa.
    pub asks: bool,
    /// Por que ele não pode funcionar, se não pode.
    pub trouble: Option<String>,
}

/// A conversa de uma sessão, procurada até aparecer: antes do primeiro pedido ela não tem arquivo.
#[derive(Default)]
struct Talk {
    history: Option<History>,
    tried: Ms,
}

impl Talk {
    fn read(&mut self, live: &Live, now: Ms) -> Option<&mut Facts> {
        if self.history.is_none() && passed(now, self.tried, SLOW) {
            self.tried = now;
            self.history = history::find(&live.root, &live.dir, &live.id).map(History::new);
        }
        let history = self.history.as_mut()?;
        history.read();
        Some(&mut history.facts)
    }

    fn received(&self, msg: &str) -> bool {
        self.history.as_ref().is_some_and(|history| history.facts.received.contains(msg))
    }
}

pub struct Watch {
    data: PathBuf,
    roots: Vec<PathBuf>,
    claim: Claim,
    own: Talk,
    open: HashMap<String, Talk>,
    /// As que a janela abriu e o Claude ainda não registrou.
    opening: Vec<Live>,
    changes: Changes,
    /// Os comandos que o git ainda não explicou, e a última vez em que ele foi chamado.
    commands: Vec<(String, Command)>,
    explained: Ms,
    news: News,
    /// Quando o último aviso foi escrito, enquanto ninguém o lê.
    notice: Option<Ms>,
    /// O registro das mensagens e o tamanho dele quando foi lido.
    sent: Vec<Sent>,
    logged: u64,
    saved: Option<Vec<Row>>,
}

impl Watch {
    pub fn new(data: &Path, roots: &[PathBuf], claim: Claim) -> Self {
        let watch = Self {
            data: data.into(),
            roots: roots.into(),
            claim,
            own: Talk::default(),
            open: HashMap::new(),
            opening: Vec::new(),
            changes: Changes::default(),
            commands: Vec::new(),
            explained: 0,
            news: News::default(),
            notice: None,
            sent: Vec::new(),
            logged: 0,
            saved: None,
        };
        let _ = store::remember(data, &watch.claim.owner.talk);
        watch
    }

    /// Uma sessão que a janela acabou de abrir entra na lista já, para a pessoa saber se ela não começar.
    pub fn expect(&mut self, live: Live) {
        self.opening.push(live);
    }

    /// Uma olhada: a lista de agora, com o gerente avisado se for a hora.
    pub fn look(&mut self, now: Ms) -> View {
        let talk = fs::read_to_string(self.claim.home.join(TALK)).unwrap_or_default();
        if talks::is_id(&talk) && talk != self.claim.owner.talk {
            self.claim.rename(&talk);
            self.own = Talk::default();
            let _ = store::remember(&self.data, &talk); // sem gravar, ela aparece como uma sessão a mais
        }
        let owner = &self.claim.owner;
        let Around { me, mut sessions } = around(&self.data, &self.roots, &owner.scope, &owner.talk);
        let began = |new: &Live| sessions.iter().any(|(live, _)| live.id == new.id || live.pid == new.pid);
        self.opening.retain(|new| !began(new) && sys::started(&new.pid.to_string()).is_some());
        for new in &mut self.opening {
            new.status = if now >= new.since + STARTING { Status::Stuck } else { Status::Opening };
        }
        sessions.extend(self.opening.iter().map(|new| (new.clone(), None)));
        let rows = self.rows(now, me.as_ref(), &sessions);
        self.follow(now, me.as_ref());
        self.news.step(now, &self.claim.owner.scope, &rows);
        self.wake(now, me.as_ref(), &rows);
        if self.saved.as_ref() != Some(&rows) {
            let text = serde_json::to_string(&rows).unwrap_or_default();
            // se não der para gravar, as ferramentas mostram a lista antiga, e a próxima olhada tenta de novo
            self.saved = config::write(&self.claim.home.join(ROWS), &text).ok().map(|()| rows.clone());
        }
        let scope = &self.claim.owner.scope;
        let sent = self.sent.iter().filter(|sent| sent.dir.starts_with(scope)).cloned().collect();
        let asks = me.as_ref().is_some_and(|me| me.status.waits());
        let trouble = me.and_then(|me| self.trouble(now, &me));
        View { rows, sent, asks, trouble }
    }

    /// Por que o gerente que está em `me` não pode funcionar.
    fn trouble(&self, now: Ms, me: &Live) -> Option<String> {
        if old(&me.version) {
            let [a, b, c] = OLDEST;
            let text = format!("o gerente precisa do Claude Code {a}.{b}.{c} ou mais novo, e este é o {}", me.version);
            return Some(text);
        }
        // a espera do aviso é um hook que começa junto com a sessão
        let hooks = self.claim.home.join(WAITING).exists();
        let ready = me.status.done() && passed(now, me.since, STARTING);
        (ready && !hooks).then(|| "os hooks do Claude estão desligados: sem eles o gerente não recebe avisos nem tem travas".into())
    }

    fn rows(&mut self, now: Ms, me: Option<&Live>, sessions: &[(Live, Option<PathBuf>)]) -> Vec<Row> {
        let mine = me.and_then(|me| me.address.as_deref());
        self.open.retain(|id, _| sessions.iter().any(|(live, _)| live.id == *id));
        let mut rows = Vec::new();
        for (live, other) in sessions {
            let talk = self.open.entry(live.id.clone()).or_default();
            let (mut status, mut from, mut title, mut person) = (live.status, None, String::new(), live.asked);
            if let Some(facts) = talk.read(live, now) {
                self.changes.tell(&live.id, facts.edits.drain());
                let recent = facts.commands.drain(..).filter(|command| command.to + WINDOW >= now);
                self.commands.extend(recent.map(|command| (live.id.clone(), command)));
                (from, title, person) = (facts.from.clone(), facts.title.clone(), person.max(facts.person));
                // ela parou por causa de uma mensagem retida, e não de uma permissão qualquer
                let held = facts.held.as_ref().filter(|(_, when)| when + NEAR >= live.since);
                if let (Status::Permission, Some((sender, _))) = (status, held) {
                    (status, from) = (Status::Held, Some(sender.clone()));
                }
            }
            let name = if live.derived && !title.is_empty() || live.name.is_empty() { &title } else { &live.name };
            rows.push(Row {
                id: live.id.clone(),
                pid: live.pid,
                name: short(if name.is_empty() { "sem nome" } else { name }, MAX_NAME),
                dir: live.dir.clone(),
                status,
                since: live.since,
                asked: live.asked,
                person,
                auto: live.auto,
                other: other.clone(),
                ours: mine.is_some() && from.as_deref() == mine,
                clashes: Vec::new(),
                plan: store::plan(&self.data, &live.id),
                address: live.address.clone(),
                talk: talk.history.as_ref().map(|history| history.path().into()),
            });
        }
        if !self.commands.is_empty() && passed(now, self.explained, SLOW) {
            self.explained = now;
            let dirs: Vec<_> = sessions.iter().map(|(live, _)| (live.id.clone(), live.dir.clone())).collect();
            self.changes.guess(std::mem::take(&mut self.commands), &dirs);
        }
        self.changes.forget(now, |id| rows.iter().any(|row| row.id == id));
        for Clash { one, other, file } in self.changes.clashes() {
            for (id, with) in [(&one, &other), (&other, &one)] {
                let row = rows.iter_mut().find(|row| row.id == *id);
                row.into_iter().for_each(|row| row.clashes.push((with.clone(), file.clone())));
            }
        }
        // quem espera há mais tempo vem primeiro. O resto não muda de lugar quando muda de estado
        rows.sort_by_cached_key(|row| {
            let waits = row.waits();
            (!waits, if waits { row.since } else { 0 }, row.dir.clone(), row.auto, row.pid, row.id.clone())
        });
        rows
    }

    /// O que aconteceu com as mensagens que ele mandou.
    fn follow(&mut self, now: Ms, me: Option<&Live>) {
        let size = store::log_size(&self.data);
        if size != self.logged {
            (self.logged, self.sent) = (size, store::sent(&self.data));
        }
        let fates = me.and_then(|me| self.own.read(me, now)).map(|facts| &facts.fates);
        for sent in self.sent.iter_mut().filter(|sent| sent.scope == self.claim.owner.scope) {
            let received = sent.fate != Fate::Delivered && self.open.values().any(|talk| talk.received(&sent.msg));
            let fate = if received { Some(Fate::Delivered) } else { fates.and_then(|fates| fates.get(&sent.msg)).copied() };
            if let Some(fate) = fate.filter(|fate| *fate != sent.fate) {
                sent.fate = fate;
                let _ = store::update(&self.data, &sent.msg, fate); // só o registro fica sem o fim da história
            }
        }
    }

    /// Escreve o aviso, que um subcomando espera para acordar o gerente.
    fn wake(&mut self, now: Ms, me: Option<&Live>, rows: &[Row]) {
        let path = self.claim.home.join(NOTICE);
        if let Some(when) = self.notice {
            if !path.exists() {
                self.notice = None; // lido
            } else if passed(now, when, UNREAD) {
                self.notice = None;
                if fs::remove_file(&path).is_ok() {
                    self.news.unread();
                }
            }
        }
        if self.notice.is_none() && me.is_some_and(|me| me.status.done()) {
            if let Some(text) = self.news.notice(now, &self.claim.owner.scope, rows) {
                self.notice = Some(now);
                if config::write(&path, &text).is_err() {
                    self.news.unread();
                }
            }
        }
    }

    /// O pedido de abrir uma sessão, uma vez só.
    pub fn asked(&self) -> Option<Ask> {
        let path = self.claim.home.join(ASK);
        let text = fs::read(&path).ok()?;
        fs::remove_file(&path).ok()?;
        serde_json::from_slice(&text).ok()
    }

    /// Outra janela pediu esta conversa.
    pub fn called(&self) -> bool {
        self.claim.called()
    }
}

/// Falta nesta versão do Claude algo de que o gerente precisa?
fn old(version: &str) -> bool {
    let parts = version.split(|c: char| !c.is_ascii_digit()).map_while(|n| n.parse().ok());
    let found: Vec<u32> = parts.take(OLDEST.len()).collect();
    found.len() == OLDEST.len() && found[..] < OLDEST[..]
}

/// O começo do número já diz qual é a conversa.
pub fn short_id(id: &str) -> &str {
    id.get(..8).unwrap_or(id)
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use std::io::Write;
    use std::process::{Child, Command, Stdio};

    /// Uma máquina de mentira: cada sessão numa pasta de configuração, porque o processo é o deste teste.
    pub struct World {
        pub tmp: PathBuf,
        pub roots: Vec<PathBuf>,
    }

    impl World {
        pub fn new(name: &str) -> Self {
            let tmp = std::env::temp_dir().join(format!("devtator-olha-{name}-{}", std::process::id()));
            let _ = fs::remove_dir_all(&tmp);
            fs::create_dir_all(&tmp).unwrap();
            let tmp = crate::sys::resolve(&tmp).unwrap();
            Self { roots: (0..4).map(|n| tmp.join(format!("claude{n}"))).collect(), tmp }
        }

        pub fn id(n: usize) -> String {
            format!("{n}aaaaaaa-0000-4000-8000-000000000000")
        }

        /// Um processo que não termina sozinho: o `sort` existe nos dois sistemas e fica esperando o texto.
        pub fn child() -> Child {
            Command::new("sort").stdin(Stdio::piped()).stdout(Stdio::null()).spawn().unwrap()
        }

        pub fn dir(&self, name: &str) -> PathBuf {
            let dir = self.tmp.join("projetos").join(name);
            fs::create_dir_all(&dir).unwrap();
            crate::sys::resolve(&dir).unwrap()
        }

        /// Escreve o estado da sessão `n`.
        pub fn state(&self, n: usize, dir: &str, more: &str) {
            let pid = std::process::id();
            let began = crate::sys::started(&pid.to_string()).unwrap();
            let sessions = self.roots[n].join("sessions");
            fs::create_dir_all(&sessions).unwrap();
            let (dir, id) = (serde_json::to_string(&self.dir(dir)).unwrap(), Self::id(n));
            let text = format!(
                r#"{{"sessionId":"{id}","cwd":{dir},"procStart":"{began}","version":"2.1.358",
                "messagingSocketPath":"/run/{n}.sock"{more}}}"#
            );
            fs::write(sessions.join(format!("{pid}.json")), text).unwrap();
        }

        /// O arquivo da conversa da sessão `n`, aberta em `dir`.
        pub fn talk(&self, n: usize, dir: &str) -> PathBuf {
            let folder = self.roots[n].join("projects").join(talks::folder(&self.dir(dir)));
            fs::create_dir_all(&folder).unwrap();
            folder.join(format!("{}.jsonl", Self::id(n)))
        }

        pub fn say_at(&self, n: usize, dir: &str, when: &str, line: &str) {
            let mut file = fs::File::options().create(true).append(true).open(self.talk(n, dir)).unwrap();
            writeln!(file, "{{\"timestamp\":\"{when}\",{line}}}").unwrap();
        }

        pub fn say(&self, n: usize, dir: &str, line: &str) {
            self.say_at(n, dir, "2026-12-26T03:30:00.000Z", line);
        }

        /// O gerente da sessão 0, na pasta dos projetos.
        fn watch(&self) -> Watch {
            let claim = owner::claim(&self.tmp, &self.dir(""), &Self::id(0)).unwrap().unwrap();
            Watch::new(&self.tmp, &self.roots, claim)
        }
    }

    impl Drop for World {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.tmp);
        }
    }

    /// 03:30 de 26/12/2026.
    const NOW: Ms = 1_798_255_800_000;

    #[test]
    fn monta_a_lista() {
        let world = World::new("estados");
        world.state(0, "", r#","status":"busy","name":"gerente""#);
        world.state(1, "loja", r#","status":"busy","name":"frete","nameSource":"user","promptedAt":1,"statusUpdatedAt":5"#);
        world.state(2, "api", r#","status":"waiting","waitingFor":"permission prompt","name":"api-1b","nameSource":"derived","promptedAt":1"#);
        world.state(3, "../fora", r#","status":"busy""#);
        let cart = world.dir("loja").join("Cart.php");
        let edit = format!(r#""type":"user","toolUseResult":{{"filePath":{},"structuredPatch":[]}}"#, serde_json::to_string(&cart).unwrap());
        world.say(1, "loja", &edit);
        world.say(1, "loja", r#""type":"user","turnOrigin":"peer","origin":{"kind":"peer","from":"uds:/run/0.sock","msg_id":"m1"},"message":{}"#);
        world.say(2, "api", &edit);
        world.say(2, "api", r#""type":"ai-title","aiTitle":"Contrato da API""#);
        let mut watch = world.watch();
        let view = watch.look(NOW);
        assert_eq!(view.trouble, None);
        // a própria sessão do gerente e a de fora não entram. Quem espera vem primeiro
        let got: Vec<_> = view.rows.iter().map(|row| (&*row.name, row.status, row.ours, row.asked)).collect();
        assert_eq!(got, [("Contrato da API", Status::Permission, false, 1), ("frete", Status::Busy, true, 1)]);
        assert_eq!(view.rows[0].clashes, [(World::id(1), cart.clone())]);
        assert_eq!(view.rows[1].clashes, [(World::id(2), cart)]);
        assert_eq!((view.rows[1].since, view.rows[1].address.as_deref()), (5, Some("uds:/run/1.sock")));
        assert!(view.rows[1].talk.as_ref().unwrap().ends_with(format!("{}.jsonl", World::id(1))));
        // as ferramentas leem o mesmo
        let saved: Vec<Row> = serde_json::from_slice(&fs::read(watch.claim.home.join(ROWS)).unwrap()).unwrap();
        assert_eq!(saved, view.rows);

        // uma mensagem retida é diferente de uma permissão; esta é do gerente
        world.state(2, "api", &format!(r#","status":"waiting","waitingFor":"permission prompt","statusUpdatedAt":{NOW}"#));
        world.say(2, "api", r#""type":"system","subtype":"informational","content":"Held peer message — from uds:/run/0.sock [verified pid 7]""#);
        let plan = Plan { goal: "g".into(), steps: vec![], next: "n".into(), waits: "".into(), when: 9, stuck: false };
        store::save_plan(&world.tmp, &World::id(2), &plan).unwrap();
        let row = watch.look(NOW + 1000).rows.swap_remove(0);
        assert_eq!((row.status, row.ours, row.plan), (Status::Held, true, Some(plan)));

        // o de dentro abre: as sessões de lá ficam só para leitura
        let inner = owner::claim(&world.tmp, &world.dir("api"), "outra").unwrap().unwrap();
        let rows = watch.look(NOW + 2000).rows;
        let of = |id: &str| rows.iter().find(|row| row.id == id).unwrap().other.clone();
        assert_eq!((of(&World::id(2)), of(&World::id(1))), (Some(world.dir("api")), None));
        drop(inner);
        assert!(watch.look(NOW + 3000).rows.iter().all(|row| row.other.is_none()));
    }

    /// Ela perguntou por escrito e encerrou o turno. Uma mensagem do gerente abre outro, e a pergunta continua.
    #[test]
    fn pergunta_continua_ate_a_pessoa_falar() {
        let world = World::new("pergunta");
        world.state(0, "", r#","status":"busy""#);
        let waits = "2 ou 3 casas?";
        let plan = Plan { goal: "g".into(), steps: vec![], next: "n".into(), waits: waits.into(), when: NOW + 2000, stuck: false };
        store::save_plan(&world.tmp, &World::id(1), &plan).unwrap();
        let mut watch = world.watch();
        // parou em `since`, depois de mais esta linha da conversa
        let mut asks = |since: Ms, second: u32, line: &str| {
            world.say_at(1, "loja", &format!("2026-12-26T03:30:{second:02}.000Z"), line);
            world.state(1, "loja", &format!(r#","status":"idle","promptedAt":1,"statusUpdatedAt":{}"#, NOW + since));
            watch.look(NOW + since + 1000).rows[0].asks().map(str::to_string)
        };
        assert_eq!(asks(1000, 0, r#""type":"user","turnOrigin":"human","message":{}"#).as_deref(), Some(waits));
        let peer = r#""type":"user","turnOrigin":"peer","origin":{"kind":"peer","from":"uds:/run/0.sock","msg_id":"m1"},"message":{}"#;
        assert_eq!(asks(9000, 5, peer).as_deref(), Some(waits));
        assert_eq!(asks(30_000, 20, r#""type":"user","toolUseResult":{"answers":{"Casas?":"2"}}"#), None);
    }

    /// Uma política da empresa pode desligar os hooks de todas as sessões, e as travas são hooks.
    #[test]
    fn sem_os_hooks_a_lista_avisa() {
        let world = World::new("hooks");
        world.state(0, "", &format!(r#","status":"idle","statusUpdatedAt":{NOW}"#));
        let mut watch = world.watch();
        assert_eq!(watch.look(NOW + 1000).trouble, None); // acabou de abrir
        assert!(watch.look(NOW + STARTING).trouble.unwrap().contains("hooks"));
        fs::write(watch.claim.home.join(WAITING), "1").unwrap();
        assert_eq!(watch.look(NOW + STARTING).trouble, None);
    }

    /// Antes do primeiro pedido o Claude pode perguntar algo, como se a pasta é de confiança. Até lá, a sessão
    /// não existe para ele, e ninguém saberia que ela espera.
    #[test]
    fn sessao_que_ainda_nao_comecou() {
        let world = World::new("comeca");
        world.state(0, "", r#","status":"idle""#);
        let mut watch = world.watch();
        let mut child = World::child();
        watch.expect(Live::new(World::id(1), child.id(), &world.dir("loja"), NOW));
        let mut look = |after: Ms| -> Vec<_> {
            let rows = watch.look(NOW + after).rows;
            rows.iter().map(|row| (row.id.clone(), row.name.clone(), row.state(NOW + after), row.waits())).collect()
        };
        let row = |state: &str, waits| (World::id(1), "loja".to_string(), state.to_string(), waits);
        assert_eq!(look(1000), [row("abrindo", false)]);
        assert_eq!(look(60_000), [row("espera você para começar há 1 min", true)]);
        // começou: vale o que o Claude diz
        world.state(1, "loja", r#","status":"busy","promptedAt":1"#);
        assert_eq!(look(61_000).len(), 1);
        fs::remove_dir_all(&world.roots[1]).unwrap();
        assert!(look(62_000).is_empty());
        // fechou sem começar
        watch.expect(Live::new(World::id(2), child.id(), &world.dir("loja"), NOW));
        assert_eq!(watch.look(NOW).rows.len(), 1);
        child.kill().unwrap();
        child.wait().unwrap();
        assert!(watch.look(NOW).rows.is_empty());
    }

    #[test]
    fn so_avisa_o_gerente_parado() {
        let world = World::new("avisa");
        let me = |status: &str, talk: usize| world.state(talk, "", &format!(r#","status":"{status}""#));
        me("busy", 0);
        world.state(1, "loja", r#","status":"busy","name":"frete","promptedAt":1"#);
        let mut watch = world.watch();
        let notice = watch.claim.home.join(NOTICE);
        watch.look(NOW);
        assert!(!notice.exists());
        me("idle", 0);
        watch.look(NOW + 1000);
        assert!(fs::read_to_string(&notice).unwrap().contains("«frete» loja"));
        fs::remove_file(&notice).unwrap(); // lido
        world.state(1, "loja", r#","status":"idle","name":"frete","promptedAt":1,"statusUpdatedAt":7"#);
        watch.look(NOW + 100_000);
        watch.look(NOW + 105_000);
        assert!(fs::read_to_string(&notice).unwrap().contains("terminou"));
        // ninguém leu: sai de lá, e volta no minuto seguinte
        watch.look(NOW + 114_000);
        assert!(notice.exists());
        watch.look(NOW + 115_000);
        assert!(!notice.exists());
        watch.look(NOW + 165_000);
        assert!(notice.exists());
        fs::remove_file(&notice).unwrap();
        watch.look(NOW + 200_000);
        assert!(!notice.exists());

        // um `/clear` muda o número da conversa dele: continua sendo ele, e a antiga não vira sessão
        fs::write(watch.claim.home.join(TALK), World::id(2)).unwrap();
        fs::remove_dir_all(&world.roots[0]).unwrap();
        me("idle", 2);
        world.state(1, "loja", r#","status":"waiting","waitingFor":"input needed","promptedAt":1,"statusUpdatedAt":8"#);
        assert_eq!(watch.look(NOW + 301_000).rows.len(), 1);
        watch.look(NOW + 310_000);
        assert!(fs::read_to_string(&notice).unwrap().contains("pergunta"));
        assert_eq!(owner::live(&world.tmp)[0].talk, World::id(2));
        assert_eq!(store::own_talks(&world.tmp).len(), 2);
    }

    #[test]
    fn registro_mostra_o_que_aconteceu_com_a_mensagem() {
        let world = World::new("registro");
        world.state(0, "", r#","status":"busy""#);
        world.state(1, "loja", r#","status":"busy""#);
        let mut watch = world.watch();
        assert!(watch.look(NOW).sent.is_empty());
        let numbers = [1, 2, 3].map(|n| format!("bbbbbbbb-0000-4000-8000-00000000000{n}"));
        for (n, msg) in numbers.iter().enumerate() {
            let sent = Sent {
                when: NOW,
                date: store::date(NOW),
                scope: world.dir(""),
                to: World::id(1),
                name: "frete".into(),
                dir: world.dir(if n == 2 { "../fora" } else { "loja" }),
                text: "oi".into(),
                why: "x".into(),
                msg: msg.clone(),
                fate: Fate::Sent,
            };
            store::log(&world.tmp, &sent).unwrap();
        }
        let fates = |view: View| view.sent.iter().map(|sent| sent.fate).collect::<Vec<_>>();
        assert_eq!(fates(watch.look(NOW)), [Fate::Sent, Fate::Sent]); // a terceira foi para fora desta pasta
        // uma aparece na conversa de quem recebeu, a outra volta como retida e depois liberada
        world.say(1, "loja", &format!(r#""type":"user","turnOrigin":"peer","origin":{{"kind":"peer","msg_id":"{}"}},"message":{{}}"#, numbers[0]));
        let notice = |text: &str| {
            let text = format!("[Cross-session delivery notice] {text} (msg_id: {})", numbers[1]);
            world.say(0, "", &format!(r#""type":"user","turnOrigin":"system","message":{{"role":"user","content":"{text}"}}"#));
        };
        notice("was held");
        assert_eq!(fates(watch.look(NOW + SLOW)), [Fate::Delivered, Fate::Held]);
        notice("was approved and released");
        assert_eq!(fates(watch.look(NOW + SLOW + 1000)), [Fate::Delivered, Fate::Delivered]);
        // ao abrir de novo, a conversa é relida, e o registro não ganha linhas repetidas
        let size = || fs::metadata(world.tmp.join("registro.jsonl")).unwrap().len();
        let before = size();
        drop(watch);
        let mut watch = world.watch();
        watch.look(NOW + 2 * SLOW);
        assert_eq!(fates(watch.look(NOW + 3 * SLOW)), [Fate::Delivered, Fate::Delivered]);
        assert_eq!(size(), before);
    }

    #[test]
    fn pedidos_que_chegam_por_arquivo() {
        let world = World::new("pedidos");
        let watch = world.watch();
        assert!(watch.asked().is_none() && !watch.called());
        let ask = Ask { number: 7, dir: world.dir("loja"), text: "faz 'isso'".into() };
        fs::write(watch.claim.home.join(ASK), serde_json::to_string(&ask).unwrap()).unwrap();
        assert_eq!(watch.asked(), Some(ask));
        assert_eq!(watch.asked(), None);
        owner::call(&world.tmp, &world.dir("")).unwrap();
        assert!(watch.called());
    }

    #[test]
    fn versao_antiga_do_claude() {
        assert!(!old("2.1.358") && !old("2.1.295") && !old("3.0.0") && !old("2.2.0-beta.1"));
        assert!(old("2.1.294") && old("1.9.999") && old("2.0.400"));
        assert!(!old("") && !old("nova")); // sem saber, não atrapalha
        let world = World::new("versao");
        world.state(0, "", r#","status":"idle""#);
        let file = world.roots[0].join("sessions").join(format!("{}.json", std::process::id()));
        fs::write(&file, fs::read_to_string(&file).unwrap().replace("2.1.358", "2.1.200")).unwrap();
        let trouble = world.watch().look(NOW).trouble.unwrap();
        assert!(trouble.contains("2.1.295") && trouble.contains("2.1.200"), "{trouble}");
    }
}
