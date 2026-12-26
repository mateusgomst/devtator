//! As travas do gerente. O Claude chama um hook antes de cada ação dele, também no modo que não pede
//! permissão, e aqui se decide se ela passa. Se isto falhar, o Claude bloqueia a ação.

use std::io::{self, Read};
use std::path::{Path, PathBuf};
use std::time::Duration;
use std::{fs, thread};

use serde_json::{Value, json};

use super::history::{self, Facts, Fate, History};
use super::live::Live;
use super::store::{self, Sent};
use super::watch::{Around, NOTICE, TALK, WAITING, around};
use super::{APP, Desk, now, owner, place, short, tools};
use crate::{config, sys};

/// Quantas mensagens seguidas a uma sessão sem a pessoa falar. Duas sessões que respondem uma à outra
/// ficariam nisso para sempre.
const MAX_IN_A_ROW: usize = 3;
/// O modo em que o Claude não pede permissão.
const SKIP: &str = "bypassPermissions";
/// De quanto em quanto tempo olhar se há aviso.
const LOOK: Duration = Duration::from_millis(500);

#[derive(Clone, PartialEq, Debug)]
enum Verdict {
    /// Segue o caminho normal do Claude.
    Pass,
    Allow,
    /// Só com o ok da pessoa.
    Ask(String),
    Deny(String),
}

/// Atende um hook: confere uma ação antes, ou registra uma mensagem depois.
pub fn check(home: &Path, roots: &[PathBuf]) -> io::Result<()> {
    let mut text = String::new();
    io::stdin().read_to_string(&mut text)?;
    let input: Value = serde_json::from_str(&text)?;
    if input["hook_event_name"] == "PostToolUse" {
        return record(home, roots, &input);
    }
    let (decision, reason) = match verdict(home, roots, &input) {
        Verdict::Pass => return Ok(()),
        Verdict::Allow => ("allow", String::new()),
        Verdict::Ask(why) => ("ask", why),
        Verdict::Deny(why) => ("deny", why),
    };
    let output = json!({
        "hookEventName": "PreToolUse",
        "permissionDecision": decision,
        "permissionDecisionReason": reason,
    });
    println!("{}", json!({ "hookSpecificOutput": output }));
    Ok(())
}

fn verdict(home: &Path, roots: &[PathBuf], input: &Value) -> Verdict {
    let Some(desk) = Desk::at(home) else {
        return Verdict::Deny(format!("o {APP} fechou, e sem ele não há quem confira o que o gerente faz"));
    };
    let tool = input["tool_name"].as_str().unwrap_or_default();
    let own = tool.strip_prefix("mcp__").and_then(|name| name.strip_prefix(tools::SERVER)?.strip_prefix("__"));
    let verdict = match own.filter(|name| tools::NAMES.contains(name)).unwrap_or(tool) {
        "AskUserQuestion" | "ToolSearch" => Ok(Verdict::Pass),
        "Read" => read(&desk, roots, input),
        "SendMessage" => send(&desk, roots, input),
        "abrir" if own.is_some() => open(input),
        _ if own.is_some_and(|name| tools::NAMES.contains(&name)) => Ok(Verdict::Allow),
        _ => Err(format!("o gerente não usa {tool}: quem trabalha nos projetos são as sessões")),
    };
    verdict.unwrap_or_else(Verdict::Deny)
}

/// O que o hook recebeu num campo da ferramenta, se for texto.
fn arg<'a>(input: &'a Value, key: &str) -> &'a str {
    input["tool_input"][key].as_str().unwrap_or_default().trim()
}

/// No modo que não pede permissão ela passa. Nos outros, só com o ok da pessoa.
fn consent(input: &Value, question: String) -> Verdict {
    if input["permission_mode"] == SKIP { Verdict::Allow } else { Verdict::Ask(question) }
}

fn read(desk: &Desk, roots: &[PathBuf], input: &Value) -> Result<Verdict, String> {
    let (scope, wanted) = (&desk.owner.scope, arg(input, "file_path"));
    let path = sys::resolve(&scope.join(wanted)).ok().filter(|path| path.is_file());
    let path = path.ok_or_else(|| format!("o arquivo «{wanted}» não existe"))?;
    if !path.starts_with(scope) {
        return Err(format!("{} está fora da sua pasta, que é {}", path.display(), scope.display()));
    }
    // lá ficam os segredos do Claude e as conversas inteiras, que só chegam ao gerente como dado
    if roots.iter().filter_map(|root| sys::resolve(root).ok()).any(|root| path.starts_with(root)) {
        return Err("esse arquivo é do Claude, e não de um projeto. Para ler uma sessão, use conversa".into());
    }
    Ok(Verdict::Pass)
}

fn send(desk: &Desk, roots: &[PathBuf], input: &Value) -> Result<Verdict, String> {
    let (to, why) = (arg(input, "to"), arg(input, "summary"));
    if !to.starts_with("uds:") {
        return Err("mande pelo endereço da sessão, que começa com uds: e aparece em sessoes".into());
    }
    if arg(input, "message").is_empty() {
        return Err("só dá para mandar texto, no campo message".into());
    }
    if why.is_empty() {
        return Err("diga em summary por que está mandando: é o que o usuário lê no registro".into());
    }
    if input["tool_input"]["notify_when_idle"] == true {
        return Err(format!("mande sem notify_when_idle: o {APP} já avisa quando uma sessão termina"));
    }
    let scope = &desk.owner.scope;
    let Some((live, other)) = target(desk, roots, to) else {
        return Err(format!("{to} não é uma sessão aberta na sua pasta. Confira o endereço em sessoes"));
    };
    if live.auto {
        return Err("essa sessão é automática: só para leitura".into());
    }
    if let Some(other) = other {
        return Err(format!("essa sessão está com o gerente de {}: só para leitura", place(scope, &other)));
    }
    let hers = history::find(&live.root, &live.dir, &live.id).map(facts).unwrap_or_default();
    let person = hers.person.max(own(input).person);
    let sent = store::sent(&desk.data);
    if sent.iter().filter(|sent| sent.to == live.id && sent.when > person).count() >= MAX_IN_A_ROW {
        return Err(format!(
            "você já mandou {MAX_IN_A_ROW} mensagens seguidas a ela sem o usuário falar. Pergunte a ele antes da próxima"
        ));
    }
    let question = format!("Mandar a «{}», em {}? Motivo: {why}", name(desk, &live), place(scope, &live.dir));
    Ok(consent(input, question))
}

fn open(input: &Value) -> Result<Verdict, String> {
    let own = own(input);
    if own.person == 0 || own.person < own.began {
        return Err("sessão nova, só quando o usuário pede. Pergunte a ele antes".into());
    }
    let question = format!("Abrir uma sessão em {} com este pedido? {}", arg(input, "pasta"), arg(input, "pedido"));
    let question = short(&question, 300);
    // a resposta a uma pergunta dele pode ter sido um «não»
    Ok(if own.typed < own.began { Verdict::Ask(question) } else { consent(input, question) })
}

/// A sessão que atende neste endereço, e o gerente dela, se for outro.
fn target(desk: &Desk, roots: &[PathBuf], to: &str) -> Option<(Live, Option<PathBuf>)> {
    let Around { sessions, .. } = around(&desk.data, roots, &desk.owner.scope, &desk.owner.talk);
    sessions.into_iter().find(|(live, _)| live.address.as_deref() == Some(to))
}

/// O nome dela na lista, que pode ser o título da conversa.
fn name(desk: &Desk, live: &Live) -> String {
    let row = tools::rows(desk).into_iter().find(|row| row.id == live.id);
    row.map_or_else(|| live.name.clone(), |row| row.name)
}

fn facts(path: PathBuf) -> Facts {
    let mut history = History::new(path);
    history.read();
    history.facts
}

/// O que há na conversa do próprio gerente.
fn own(input: &Value) -> Facts {
    input["transcript_path"].as_str().map(|path| facts(path.into())).unwrap_or_default()
}

/// Anota a mensagem que acabou de sair.
fn record(home: &Path, roots: &[PathBuf], input: &Value) -> io::Result<()> {
    let Some(desk) = Desk::at(home).filter(|_| input["tool_name"] == "SendMessage") else { return Ok(()) };
    let (to, when, response) = (arg(input, "to"), now(), &input["tool_response"]);
    // se ela fechou agora, ficam o endereço e a pasta do gerente
    let (id, name, dir) = match target(&desk, roots, to) {
        Some((live, _)) => (live.id.clone(), name(&desk, &live), live.dir),
        None => (String::new(), to.into(), desk.owner.scope.clone()),
    };
    let sent = Sent {
        when,
        date: store::date(when),
        scope: desk.owner.scope.clone(),
        to: id,
        name,
        dir,
        text: arg(input, "message").into(),
        why: arg(input, "summary").into(),
        msg: response["msg_id"].as_str().unwrap_or_default().into(),
        fate: if response["success"] == true { Fate::Sent } else { Fate::Failed },
    };
    store::log(&desk.data, &sent)
}

/// Espera haver o que contar ao gerente. O Claude deixa isto rodando em segundo plano e, quando termina
/// com 2, abre um turno com o que saiu no erro padrão.
pub fn wait(home: &Path) -> io::Result<i32> {
    let mut text = String::new();
    io::stdin().read_to_string(&mut text)?;
    let input: Value = serde_json::from_str(&text)?;
    if let Some(id) = input["session_id"].as_str() {
        config::write(&home.join(TALK), id)?;
    }
    match notice(home, &std::process::id().to_string())? {
        Some(text) => {
            eprint!("{text}");
            Ok(2)
        }
        None => Ok(0),
    }
}

/// O próximo aviso. None se outro passou a esperar no lugar deste, ou se o gerente fechou.
fn notice(home: &Path, me: &str) -> io::Result<Option<String>> {
    let (turn, path) = (home.join(WAITING), home.join(NOTICE));
    config::write(&turn, me)?;
    // ponytail: olha duas vezes por segundo. Se pesar, trocar por uma espera do sistema em `sys/`
    while fs::read_to_string(&turn).is_ok_and(|last| last == me) && owner::read(home).is_some() {
        // só conta o que conseguiu apagar: o motor pode ter desistido deste aviso agora mesmo
        if let Some(text) = fs::read_to_string(&path).ok().filter(|_| fs::remove_file(&path).is_ok()) {
            return Ok(Some(text));
        }
        thread::sleep(LOOK);
    }
    Ok(None)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::manager::watch::tests::World;

    /// O gerente (sessão 0) na pasta dos projetos, e uma sessão da loja (1).
    fn world(name: &str) -> (World, owner::Claim) {
        let world = World::new(name);
        world.state(0, "", r#","status":"busy""#);
        world.state(1, "loja", r#","status":"busy","name":"frete""#);
        let claim = owner::claim(&world.tmp, &world.dir(""), &World::id(0)).unwrap().unwrap();
        (world, claim)
    }

    fn call(world: &World, tool: &str, args: Value, mode: &str) -> Value {
        json!({
            "hook_event_name": "PreToolUse",
            "permission_mode": mode,
            "transcript_path": world.talk(0, ""),
            "cwd": world.dir(""),
            "tool_name": tool,
            "tool_input": args,
        })
    }

    fn denied(verdict: Verdict, why: &str) {
        assert!(matches!(&verdict, Verdict::Deny(text) if text.contains(why)), "{verdict:?}");
    }

    #[test]
    fn so_passa_o_que_e_dele() {
        let (world, claim) = world("porta");
        let ask = |tool: &str| verdict(&claim.home, &world.roots, &call(&world, tool, json!({}), SKIP));
        for tool in ["Bash", "Edit", "Write", "Agent", "WebFetch", "mcp__outro__sessoes", "mcp__gerente__apagar", "", "Novidade"] {
            denied(ask(tool), "não usa");
        }
        for tool in ["mcp__gerente__sessoes", "mcp__gerente__conversa", "mcp__gerente__plano"] {
            assert_eq!(ask(tool), Verdict::Allow, "{tool}");
        }
        assert_eq!(ask("AskUserQuestion"), Verdict::Pass);
        assert_eq!(ask("ToolSearch"), Verdict::Pass);
        for odd in [json!({}), json!([]), json!({"tool_name": 7}), json!({"tool_name": "Read"}), json!({"tool_name": "SendMessage"})] {
            assert!(matches!(verdict(&claim.home, &world.roots, &odd), Verdict::Deny(_)), "{odd}");
        }
        // sem o devtator não há quem confira
        let home = claim.home.clone();
        drop(claim);
        let ask = call(&world, "mcp__gerente__sessoes", json!({}), SKIP);
        denied(verdict(&home, &world.roots, &ask), "fechou");
    }

    #[test]
    fn le_so_dentro_da_pasta() {
        let (world, claim) = world("leitura");
        let read = |path: &Path| verdict(&claim.home, &world.roots, &call(&world, "Read", json!({"file_path": path}), SKIP));
        let write = |path: PathBuf| {
            fs::write(&path, "x").unwrap();
            path
        };
        let inside = write(world.dir("loja").join("a.php"));
        let outside = write(world.dir("../fora").join("b.php"));
        assert_eq!(read(&inside), Verdict::Pass);
        assert_eq!(read(Path::new("loja/a.php")), Verdict::Pass);
        denied(read(&outside), "fora da sua pasta");
        denied(read(&world.dir("loja").join("../../fora/b.php")), "fora da sua pasta");
        denied(read(&world.dir("loja").join("nada.php")), "não existe");
        #[cfg(unix)]
        {
            let link = world.dir("loja").join("link.php");
            std::os::unix::fs::symlink(&outside, &link).unwrap();
            denied(read(&link), "fora da sua pasta");
        }
        // as pastas do próprio Claude, com os segredos dele, nem quando estão dentro
        let secret = write(world.dir("loja").join("7.key"));
        let roots = [world.dir("loja")];
        let ask = call(&world, "Read", json!({"file_path": secret}), SKIP);
        denied(verdict(&claim.home, &roots, &ask), "do Claude");
    }

    #[test]
    fn mensagem_so_para_as_sessoes_dele() {
        let (world, claim) = world("mensagem");
        world.state(2, "../fora", r#","status":"idle""#);
        let send = |to: &str, mode: &str| {
            let args = json!({"to": to, "summary": "o usuário pediu", "message": "Pare depois dos testes."});
            verdict(&claim.home, &world.roots, &call(&world, "SendMessage", args, mode))
        };
        assert_eq!(send("uds:/run/1.sock", SKIP), Verdict::Allow);
        for mode in ["default", "auto", "plan", ""] {
            let ask = send("uds:/run/1.sock", mode);
            assert!(matches!(&ask, Verdict::Ask(why) if why.contains("frete") && why.contains("o usuário pediu")), "{ask:?}");
        }
        denied(send("uds:/run/2.sock", SKIP), "não é uma sessão"); // de fora
        denied(send("uds:/run/0.sock", SKIP), "não é uma sessão"); // ele mesmo
        denied(send("uds:/run/9.sock", SKIP), "não é uma sessão");
        denied(send("frete", SKIP), "endereço"); // pelo nome, quem escolhe a sessão é o Claude
        denied(send("", SKIP), "endereço");

        world.state(2, "api", r#","status":"busy","entrypoint":"sdk-cli""#);
        denied(send("uds:/run/2.sock", SKIP), "automática");
        world.state(2, "api", r#","status":"busy""#);
        assert_eq!(send("uds:/run/2.sock", SKIP), Verdict::Allow);
        let inner = owner::claim(&world.tmp, &world.dir("api"), "outra").unwrap().unwrap();
        denied(send("uds:/run/2.sock", SKIP), "com o gerente de api");
        drop(inner);

        let odd = |args: Value| verdict(&claim.home, &world.roots, &call(&world, "SendMessage", args, SKIP));
        let to = "uds:/run/1.sock";
        denied(odd(json!({"to": to, "message": "oi"})), "summary");
        denied(odd(json!({"to": to, "summary": " ", "message": "oi"})), "summary");
        denied(odd(json!({"to": to, "summary": "x"})), "texto");
        denied(odd(json!({"to": to, "summary": "x", "message": {"type": "shutdown_request"}})), "texto");
        denied(odd(json!({"to": to, "summary": "x", "message": "oi", "notify_when_idle": true})), "já avisa");
    }

    #[test]
    fn depois_de_tres_mensagens_ele_pergunta() {
        let (world, claim) = world("tres");
        world.say(0, "", r#""type":"user","turnOrigin":"human","message":{"content":"cuide delas"}"#);
        let args = json!({"to": "uds:/run/1.sock", "summary": "x", "message": "oi"});
        let mut ask = call(&world, "SendMessage", args, SKIP);
        for _ in 0..MAX_IN_A_ROW {
            assert_eq!(verdict(&claim.home, &world.roots, &ask), Verdict::Allow);
            ask["hook_event_name"] = "PostToolUse".into();
            ask["tool_response"] = json!({"success": true, "msg_id": "m"});
            record(&claim.home, &world.roots, &ask).unwrap();
            ask["hook_event_name"] = "PreToolUse".into();
        }
        denied(verdict(&claim.home, &world.roots, &ask), "3 mensagens seguidas");
        // a pessoa falou com a sessão, ou com ele
        for n in [1, 0] {
            let dir = if n == 1 { "loja" } else { "" };
            let line = r#""type":"user","turnOrigin":"human","message":{"content":"siga"}"#;
            world.say_at(n, dir, "2099-01-01T00:00:00.000Z", line);
            assert_eq!(verdict(&claim.home, &world.roots, &ask), Verdict::Allow, "{n}");
            fs::remove_file(world.talk(n, dir)).unwrap();
        }
    }

    #[test]
    fn so_abre_sessao_a_pedido() {
        let (world, claim) = world("abre");
        let ask = |mode: &str| {
            let args = json!({"pasta": "loja", "pedido": "arruma o frete"});
            verdict(&claim.home, &world.roots, &call(&world, "mcp__gerente__abrir", args, mode))
        };
        denied(ask(SKIP), "quando o usuário pede");
        let line = |origin: &str| format!(r#""type":"user","turnOrigin":"{origin}","message":{{"content":"x"}}"#);
        world.say_at(0, "", "2026-12-26T03:30:00.000Z", &line("human"));
        assert_eq!(ask(SKIP), Verdict::Allow);
        assert!(matches!(ask("default"), Verdict::Ask(why) if why.contains("loja") && why.contains("arruma o frete")));
        // um aviso abriu este turno: não há pedido
        world.say_at(0, "", "2026-12-26T03:31:00.000Z", &line("task_notification"));
        denied(ask(SKIP), "quando o usuário pede");
        // mas ele perguntou, e a pessoa respondeu. Pode ter sido um «não»: em qualquer modo, quem decide é ela
        world.say_at(0, "", "2026-12-26T03:32:00.000Z", r#""type":"user","toolUseResult":{"answers":{"abro?":"não"}}"#);
        for mode in [SKIP, "default"] {
            assert!(matches!(ask(mode), Verdict::Ask(why) if why.contains("arruma o frete")), "{mode}");
        }
        // o que ela escreve no meio do turno é um pedido
        let typed = r#""type":"attachment","attachment":{"type":"queued_command","prompt":"abra","origin":{"kind":"human"}}"#;
        world.say_at(0, "", "2026-12-26T03:33:00.000Z", typed);
        assert_eq!(ask(SKIP), Verdict::Allow);
    }

    #[test]
    fn registra_o_que_mandou() {
        let (world, claim) = world("anota");
        let args = json!({"to": "uds:/run/1.sock", "summary": "o usuário pediu", "message": "Pare\ndepois."});
        let mut ask = call(&world, "SendMessage", args, SKIP);
        ask["hook_event_name"] = "PostToolUse".into();
        ask["tool_response"] = json!({"success": true, "msg_id": "m1"});
        record(&claim.home, &world.roots, &ask).unwrap();
        ask["tool_response"] = json!({"success": false});
        record(&claim.home, &world.roots, &ask).unwrap();
        ask["tool_name"] = "Read".into();
        record(&claim.home, &world.roots, &ask).unwrap(); // não é uma mensagem
        let all = store::sent(&world.tmp);
        assert_eq!(all.iter().map(|sent| sent.fate).collect::<Vec<_>>(), [Fate::Sent, Fate::Failed]);
        let sent = &all[0];
        assert_eq!((&*sent.to, &*sent.name, &sent.dir), (&*World::id(1), "frete", &world.dir("loja")));
        assert_eq!((&*sent.text, &*sent.why, &*sent.msg), ("Pare\ndepois.", "o usuário pediu", "m1"));
        assert_eq!(sent.scope, world.dir(""));
    }

    #[test]
    fn espera_o_aviso() {
        let (_world, claim) = world("espera");
        let home = claim.home.clone();
        let path = home.join(NOTICE);
        let wait = |me: &'static str| {
            let home = home.clone();
            thread::spawn(move || notice(&home, me).unwrap())
        };
        let old = wait("1");
        thread::sleep(LOOK);
        let new = wait("2");
        assert_eq!(old.join().unwrap(), None); // o mais novo ficou no lugar
        assert!(!new.is_finished());
        config::write(&path, "«frete» terminou").unwrap();
        assert_eq!(new.join().unwrap(), Some("«frete» terminou".into()));
        assert!(!path.exists());
        // o que já estava lá é lido na hora
        config::write(&path, "outro").unwrap();
        assert_eq!(wait("3").join().unwrap(), Some("outro".into()));
        let last = wait("4");
        thread::sleep(LOOK);
        drop(claim);
        assert_eq!(last.join().unwrap(), None);
    }
}
