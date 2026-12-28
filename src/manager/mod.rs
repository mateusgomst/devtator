//! O gerente: uma sessão do Claude Code que acompanha, orienta e conecta as outras.
//!
//! Aqui fica só o motor, sem tela, para poder virar um programa à parte. Quem usa entrega um `Host`, roda
//! num terminal o `claude` com os argumentos do `Manager::open`, mostra a `View` e repassa os subcomandos a
//! `command`. Do devtator, o motor só usa `talks`, `sys` e `config::write`.
//!
//! Quatro partes conversam por arquivos em `<dados>/abertos/<pasta>/`: a thread daqui, que olha as sessões;
//! as ferramentas (`tools`); as travas (`gate`); e a espera do aviso, que acorda o gerente.

mod changes;
mod gate;
mod history;
mod launch;
mod live;
mod news;
mod owner;
mod store;
mod story;
mod tools;
mod watch;

use std::ffi::OsString;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::thread::{self, JoinHandle};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use crate::{config, sys, talks};

pub use launch::{Host, new_id};
pub use live::Status;
pub use owner::{Owner, call, uncall};
pub use store::{Sent, date};
pub use watch::{Ask, Row, View};
use live::Live;
use watch::{Answer, Watch};

/// Quem abre o gerente. Num programa à parte, muda só aqui.
pub const APP: &str = "devtator";

/// Um instante, em milésimos de segundo desde 1970, como o Claude guarda.
pub type Ms = u64;

pub fn now() -> Ms {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |t| t.as_millis() as Ms)
}

/// Já passou `wait` desde `then`? O relógio do sistema pode voltar, e esperar por ele calaria o gerente.
fn passed(now: Ms, then: Ms, wait: Ms) -> bool {
    now < then || now >= then + wait
}

/// O nome da thread que olha as sessões.
pub const THREAD: &str = "gerente";
/// De quanto em quanto tempo ela olha.
const EVERY: Duration = Duration::from_secs(1);

/// O que a janela precisa fazer pelo gerente.
#[derive(Debug, PartialEq)]
pub enum Wish {
    /// Abrir uma sessão, e responder com `opened`.
    Open(Ask),
    /// Outra janela pediu esta conversa: fechar aqui.
    Leave,
}

enum Word {
    View(View),
    Wish(Wish),
}

/// O gerente aberto nesta janela. Ele deixa de cuidar da pasta quando isto é descartado.
pub struct Manager {
    pub scope: PathBuf,
    /// A última lista que a thread montou.
    pub view: View,
    home: PathBuf,
    /// As sessões que a janela abriu a pedido dele. None ao fechar, para a thread parar.
    opened: Option<Sender<Live>>,
    words: Receiver<Word>,
    /// Fica legível quando há o que receber.
    ready: sys::Bell,
    /// A thread parou por um erro.
    dead: bool,
    thread: Option<JoinHandle<()>>,
}

impl Manager {
    /// Passa a cuidar de `scope`. Devolve também os argumentos para o `claude`, que deve rodar nessa pasta.
    /// None se outra janela já cuida dela. `talk`: a conversa a continuar, em vez de começar uma nova.
    pub fn open(host: &Host, scope: &Path, talk: Option<&str>) -> io::Result<Option<(Self, Vec<String>)>> {
        let scope = &sys::resolve(scope)?; // as sessões gravam a pasta de verdade, sem os links
        // sem nenhuma mensagem, o Claude não gravou a conversa, e não há como continuar ela
        let talk = talk.filter(|id| host.roots.iter().any(|root| history::find(root, scope, id).is_some()));
        let id = talk.map_or_else(new_id, str::to_string);
        let Some(claim) = owner::claim(&host.data, scope, &id)? else { return Ok(None) };
        let home = claim.home.clone();
        let args = launch::args(host, &home, scope, &id, talk.is_some())?;
        store::sweep(&host.data, now());
        let mut watch = Watch::new(&host.data, &host.roots, claim);
        let ((opened, new), (send, words), (ready, bell)) = (channel(), channel(), sys::bell()?);
        let thread = thread::Builder::new().name(THREAD.into()).spawn(move || look(&mut watch, &new, &send, bell))?;
        let (opened, thread) = (Some(opened), Some(thread));
        let view = View::default();
        Ok(Some((Self { scope: scope.into(), view, home, opened, words, ready, dead: false, thread }, args)))
    }

    /// O que o loop espera. None se a thread parou: o canal fechado acordaria o loop sem parar.
    pub fn bell(&self) -> Option<&sys::Bell> {
        (!self.dead).then_some(&self.ready)
    }

    /// Recebe o que a thread mandou: se a lista mudou, e o que a janela tem a fazer.
    pub fn receive(&mut self) -> (bool, Vec<Wish>) {
        let end = self.ready.clear();
        let (mut changed, mut wishes) = (end, Vec::new());
        while let Ok(word) = self.words.try_recv() {
            match word {
                Word::View(view) => (self.view, changed) = (view, true),
                Word::Wish(wish) => wishes.push(wish),
            }
        }
        if end {
            self.dead = true;
            self.view.trouble = Some("parei de olhar as sessões por um erro: feche e abra o gerente de novo".into());
        }
        (changed, wishes)
    }

    /// O editor da sala do gerente abriu ou fechou: quem for trazer a conversa para outra janela avisa antes.
    pub fn mark_editor(&self, open: bool) {
        owner::mark_editor(&self.home, open);
    }

    /// Diz ao gerente se a sessão que ele pediu abriu: o número da conversa e o processo dela, ou o erro.
    pub fn opened(&self, ask: &Ask, done: Result<(String, u32), String>) {
        let answer = Answer { number: ask.number, error: done.as_ref().err().cloned() };
        if let (Ok((id, pid)), Some(opened)) = (done, &self.opened) {
            let _ = opened.send(Live::new(id, pid, &ask.dir, now()));
        }
        // sem a resposta, a ferramenta diz ao gerente para conferir na lista
        let _ = config::write(&self.home.join(watch::ANSWER), &serde_json::to_string(&answer).unwrap_or_default());
    }
}

impl Drop for Manager {
    /// Espera a thread, para a pasta já estar livre quando isto volta.
    fn drop(&mut self) {
        self.opened = None;
        // ponytail: se o git estiver lento no meio de uma olhada, a janela espera ele junto
        let _ = self.thread.take().map(JoinHandle::join);
    }
}

/// Olha as sessões até a janela fechar o gerente.
fn look(watch: &mut Watch, opened: &Receiver<Live>, words: &Sender<Word>, mut bell: sys::Ringer) {
    let (mut shown, mut minute) = (None, 0);
    loop {
        let at = now();
        let view = watch.look(at);
        let mut new = Vec::new();
        // o tempo que aparece na tela anda de minuto em minuto
        if shown.as_ref() != Some(&view) || minute != at / 60_000 {
            if shown.is_none() {
                sys::give_back(); // a primeira olhada lê o fim de cada conversa
            }
            (shown, minute) = (Some(view.clone()), at / 60_000);
            new.push(Word::View(view));
        }
        new.extend(watch.asked().map(|ask| Word::Wish(Wish::Open(ask))));
        new.extend(watch.called().then_some(Word::Wish(Wish::Leave)));
        if !new.is_empty() && (new.into_iter().any(|word| words.send(word).is_err()) || !bell.ring()) {
            return;
        }
        match opened.recv_timeout(EVERY) {
            Ok(live) => watch.expect(live),
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => return,
        }
    }
}

/// O gerente que cuida de `dir`, aberto em qualquer janela.
pub fn covering(data: &Path, dir: &Path) -> Option<Owner> {
    let dir = sys::resolve(dir).unwrap_or_else(|_| dir.into());
    owner::nearest(&owner::live(data), &dir).cloned()
}

/// As conversas que são de um gerente, abertas ou não.
pub fn is_manager(data: &Path) -> impl Fn(&str) -> bool + use<> {
    let own = store::own_talks(data);
    move |id| own.contains(id)
}

/// Atende um subcomando, chamado pelo Claude do gerente. Devolve com que código terminar. None se não é um.
pub fn command(args: &[OsString]) -> Option<io::Result<i32>> {
    let (flag, rest) = args.split_first()?;
    let rest: Vec<PathBuf> = rest.iter().map(PathBuf::from).collect();
    let (home, roots) = rest.split_first()?;
    match flag.to_str()? {
        launch::TOOLS => Some(tools::serve(home).map(|()| 0)),
        launch::GATE => Some(gate::check(home, roots).map(|()| 0)),
        launch::WAIT => Some(gate::wait(home)),
        _ => None,
    }
}

/// O gerente a que um subcomando pertence.
struct Desk {
    home: PathBuf,
    data: PathBuf,
    owner: owner::Owner,
}

impl Desk {
    /// None se o devtator que cuidava dele fechou.
    fn at(home: &Path) -> Option<Self> {
        let data = home.parent()?.parent()?.into();
        Some(Self { home: home.into(), data, owner: owner::read(home)? })
    }
}

/// Quanto tempo passou: `4 min`, `3 h` ou `2 dias`. Vazio antes de um minuto.
pub fn lasted(ms: Ms) -> String {
    match ms / 60_000 {
        0 => String::new(),
        min @ 1..60 => format!("{min} min"),
        min @ 60..1440 => format!("{} h", min / 60),
        min @ 1440..2880 => format!("{} dia", min / 1440),
        min => format!("{} dias", min / 1440),
    }
}

/// A pasta a partir da do gerente: `loja/api`. A própria pasta do gerente fica com o nome dela.
pub fn place(scope: &Path, dir: &Path) -> String {
    let inside = dir.strip_prefix(scope).ok().filter(|inside| !inside.as_os_str().is_empty());
    let shown = inside.or(dir.file_name().map(Path::new)).unwrap_or(dir);
    short(&shown.display().to_string(), 80)
}

/// O texto numa linha só, sem códigos de terminal e com no máximo `max` letras.
fn short(text: &str, max: usize) -> String {
    let text = talks::clean(text);
    match text.char_indices().nth(max) {
        None => text,
        Some(_) => text.chars().take(max.saturating_sub(1)).chain(['…']).collect(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::time::Instant;
    use watch::tests::World;

    fn host(world: &World) -> Host {
        Host {
            data: world.tmp.clone(),
            roots: world.roots.clone(),
            exe: "/usr/bin/devtator".into(),
            model: "opus".into(),
            skip: false,
            extra: serde_json::json!({}),
        }
    }

    /// Espera a thread mandar algo que sirva.
    fn until<T>(manager: &mut Manager, found: impl Fn(&Manager, Vec<Wish>) -> Option<T>) -> T {
        let start = Instant::now();
        while start.elapsed() < Duration::from_secs(10) {
            let (_, wishes) = manager.receive();
            if let Some(found) = found(manager, wishes) {
                return found;
            }
            thread::sleep(Duration::from_millis(10));
        }
        panic!("a thread não mandou o que se esperava: {:?}", manager.view);
    }

    #[test]
    fn abre_mostra_e_fecha() {
        let world = World::new("janela");
        world.state(1, "loja", r#","status":"busy","name":"frete""#);
        let (host, scope) = (host(&world), world.dir(""));
        assert!(covering(&world.tmp, &world.dir("loja")).is_none());
        let (mut manager, args) = Manager::open(&host, &scope, None).unwrap().unwrap();
        let talk = &args[args.iter().position(|arg| arg == "--session-id").unwrap() + 1];
        assert!(is_manager(&world.tmp)(talk) && !is_manager(&world.tmp)(&World::id(1)));
        until(&mut manager, |manager, _| (manager.view.rows.len() == 1).then_some(()));

        // só um por pasta, e quem procura acha
        assert!(Manager::open(&host, &scope, None).unwrap().is_none());
        let owner = covering(&world.tmp, &world.dir("loja")).unwrap();
        assert_eq!((&owner.scope, &owner.talk), (&scope, talk));

        // ele pede uma sessão, e a janela responde
        let ask = Ask { number: 7, dir: world.dir("loja"), text: "x".into() };
        fs::write(manager.home.join(watch::ASK), serde_json::to_string(&ask).unwrap()).unwrap();
        let got = until(&mut manager, |_, mut wishes| wishes.pop());
        assert_eq!(got, Wish::Open(ask.clone()));
        manager.opened(&ask, Err("sem espaço".into()));
        let answer = fs::read_to_string(manager.home.join(watch::ANSWER)).unwrap();
        assert_eq!(answer, r#"{"number":7,"error":"sem espaço"}"#);
        let mut child = World::child();
        manager.opened(&ask, Ok((World::id(2), child.id())));
        assert_eq!(fs::read_to_string(manager.home.join(watch::ANSWER)).unwrap(), r#"{"number":7,"error":null}"#);
        // ela já aparece, antes de o Claude dizer que ela existe
        until(&mut manager, |manager, _| manager.view.rows.iter().any(|row| row.id == World::id(2)).then_some(()));
        child.kill().unwrap();
        child.wait().unwrap();

        // outra janela pede a conversa: esta fecha, e a de lá continua a mesma
        call(&world.tmp, &scope).unwrap();
        assert_eq!(until(&mut manager, |_, mut wishes| wishes.pop()), Wish::Leave);
        drop(manager);
        let file = world.talk(0, "").with_file_name(format!("{talk}.jsonl"));
        // sem nenhuma mensagem não há arquivo para continuar: começa outra
        let (manager, args) = Manager::open(&host, &scope, Some(talk)).unwrap().unwrap();
        assert!(args.contains(&"--session-id".to_string()) && !args.contains(talk));
        drop(manager);
        fs::write(file, "{}\n").unwrap();
        let (_manager, args) = Manager::open(&host, &scope, Some(talk)).unwrap().unwrap();
        assert!(args.windows(2).any(|pair| pair == ["--resume", talk]));
    }

    /// As sessões gravam a pasta de verdade. Aberto por um link, o gerente tem de ser o mesmo.
    #[cfg(unix)]
    #[test]
    fn pasta_aberta_por_um_link() {
        let world = World::new("link");
        world.state(1, "loja", r#","status":"busy""#);
        let (host, scope, link) = (host(&world), world.dir(""), world.tmp.join("atalho"));
        std::os::unix::fs::symlink(&scope, &link).unwrap();
        let (mut manager, _) = Manager::open(&host, &link, None).unwrap().unwrap();
        assert_eq!(manager.scope, scope);
        until(&mut manager, |manager, _| (manager.view.rows.len() == 1).then_some(()));
        for dir in [&scope, &link] {
            assert!(Manager::open(&host, dir, None).unwrap().is_none());
            assert_eq!(covering(&world.tmp, &dir.join("loja")).unwrap().scope, scope);
        }
    }

    /// Fechar não pode esperar a próxima olhada.
    #[test]
    fn fecha_na_hora() {
        let world = World::new("fecha");
        let (manager, _) = Manager::open(&host(&world), &world.dir(""), None).unwrap().unwrap();
        thread::sleep(Duration::from_millis(100));
        let start = Instant::now();
        drop(manager);
        assert!(start.elapsed() < EVERY / 2, "{:?}", start.elapsed());
        assert!(covering(&world.tmp, &world.dir("loja")).is_none());
    }

    /// Se a thread cair, a janela continua, e a pessoa fica sabendo.
    #[test]
    fn thread_que_parou() {
        let world = World::new("parou");
        let (mut manager, _) = Manager::open(&host(&world), &world.dir(""), None).unwrap().unwrap();
        manager.ready = sys::bell().unwrap().0; // o outro lado já fechou
        assert!(manager.bell().is_some());
        until(&mut manager, |manager, _| manager.view.trouble.is_some().then_some(()));
        assert!(manager.bell().is_none());
    }

    #[test]
    fn subcomandos() {
        let args = |all: &[&str]| all.iter().map(OsString::from).collect::<Vec<_>>();
        for other in [&[][..], &["--uso"], &["--version", "x"], &["/tmp"], &[launch::GATE]] {
            assert!(command(&args(other)).is_none(), "{other:?}");
        }
    }

    /// O motor tem que poder sair daqui e virar um programa à parte.
    #[test]
    fn o_motor_nao_conhece_as_telas() {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("src/manager");
        for path in talks::list(&dir).filter(|path| path.extension().is_some_and(|e| e == "rs")) {
            let text = fs::read_to_string(&path).unwrap();
            let code = text.split("#[cfg(test)]").next().unwrap();
            for line in code.lines().filter(|line| !line.trim_start().starts_with("//")) {
                let outside = line.split("crate::").nth(1).unwrap_or("manager");
                let names = outside.trim_start_matches('{').split(|c: char| !c.is_alphanumeric() && !", ".contains(c)).next().unwrap();
                let known = names.split(", ").all(|name| ["config", "manager", "sys", "talks"].contains(&name));
                assert!(known, "{}: {line}", path.display());
                assert!(!line.contains("ratatui"), "{}: {line}", path.display());
                let uses = line.split("config::").skip(1).all(|rest| rest.starts_with("write("));
                assert!(uses, "{}: do `config`, só o `write`: {line}", path.display());
            }
        }
    }

    #[test]
    fn textos_de_tempo_e_de_pasta() {
        let min = 60_000;
        for (ms, want) in [
            (59_999, ""),
            (min, "1 min"),
            (59 * min, "59 min"),
            (60 * min, "1 h"),
            (23 * 60 * min, "23 h"),
            (24 * 60 * min, "1 dia"),
            (50 * 60 * min, "2 dias"),
        ] {
            assert_eq!(lasted(ms), want);
        }
        let place = |scope: &str, dir: &str| super::place(Path::new(scope), Path::new(dir));
        assert_eq!(place("/var/www", "/var/www/loja/api"), "loja/api");
        assert_eq!(place("/var/www", "/var/www"), "www");
        assert_eq!(place("/", "/"), "/");
        assert_eq!(short("a\n b\u{1b}[2J", 9), "a b [2J");
        assert_eq!(short("ação longa", 5), "ação…");
    }
}
