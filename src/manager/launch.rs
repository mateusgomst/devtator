//! O comando que abre o gerente: um Claude Code com as instruções, as ferramentas e as travas dele.
//!
//! Nada disto muda a configuração da pessoa: os ajustes vão em arquivos da pasta do gerente e valem só
//! para esta sessão.

use std::fs;
use std::hash::{BuildHasher, RandomState};
use std::io;
use std::path::{Path, PathBuf};

use serde_json::{Map, Value, json};

use super::{APP, place, tools};
use crate::config;

/// Os subcomandos que o Claude chama, com a pasta do gerente em seguida.
pub const TOOLS: &str = "--gerente-mcp";
pub const GATE: &str = "--gerente-porta";
pub const WAIT: &str = "--gerente-aviso";
/// 20 dias, em segundos. O Claude conta em milésimos, e com mais do que isso a conta dele estoura.
const LONG: u32 = 20 * 86400;

/// O que o motor precisa de quem o usa.
pub struct Host {
    /// Onde ficam os arquivos dele.
    pub data: PathBuf,
    /// As pastas de configuração do Claude. A primeira é a do gerente.
    pub roots: Vec<PathBuf>,
    /// O programa que atende os subcomandos.
    pub exe: PathBuf,
    pub model: String,
    /// Manda mensagens e abre sessões sem pedir o ok da pessoa.
    pub skip: bool,
    /// Ajustes a mais para o Claude, em JSON. Ex.: a status line.
    pub extra: Value,
}

/// Escreve os arquivos dele em `home` e devolve os argumentos para o `claude`.
pub fn args(host: &Host, home: &Path, scope: &Path, talk: &str, resume: bool) -> io::Result<Vec<String>> {
    let text = |path: &Path| path.display().to_string();
    let hook = |args: Vec<String>, more: Value| {
        let mut hook = json!({"type": "command", "command": text(&host.exe), "args": args});
        merge(&mut hook, more);
        hook
    };
    let gate: Vec<_> = [GATE.into(), text(home)].into_iter().chain(host.roots.iter().map(|root| text(root))).collect();
    // fica à espera em segundo plano e, quando termina, abre um turno
    let wait = json!([{"hooks": [hook(vec![WAIT.into(), text(home)], json!({
        "asyncRewake": true,
        "timeout": LONG,
        "rewakeSummary": "novidades das sessões",
        "rewakeMessage": format!("Aviso do {APP}:"),
    }))]}]);
    let mut settings = json!({
        // as travas são hooks: valem também para quem desligou os seus
        "disableAllHooks": false,
        "disableClaudeAiConnectors": true,
        // as ferramentas de um plugin não passam pela trava
        "enabledPlugins": plugins(&host.roots, scope),
        "hooks": {
            "PreToolUse": [{"matcher": "*", "hooks": [hook(gate.clone(), json!({"onFailure": "block"}))]}],
            "PostToolUse": [{"matcher": "SendMessage", "hooks": [hook(gate, json!({}))]}],
            "SessionStart": wait,
            "UserPromptSubmit": wait,
            "Stop": wait,
        },
    });
    merge(&mut settings, host.extra.clone());
    let server = json!({"type": "stdio", "command": text(&host.exe), "args": [TOOLS, text(home)], "alwaysLoad": true});
    let about = include_str!("instrucoes.md").replace("{scope}", &text(scope)).replace("{app}", APP);
    let write = |name: &str, content: String| {
        let path = home.join(name);
        config::write(&path, &content).map(|()| text(&path))
    };

    let mut args: Vec<String> = vec!["--model".into(), host.model.clone()];
    args.extend(["--name".into(), format!("{} · {}", tools::SERVER, place(scope, scope))]);
    args.extend([if resume { "--resume" } else { "--session-id" }.into(), talk.into()]);
    args.extend(["--settings".into(), write("ajustes.json", settings.to_string())?]);
    args.extend(["--mcp-config".into(), write("mcp.json", json!({"mcpServers": {tools::SERVER: server}}).to_string())?]);
    args.extend(["--append-system-prompt-file".into(), write("instrucoes.md", about)?]);
    args.extend(["--tools".into(), "Read,SendMessage,AskUserQuestion".into()]);
    args.extend(["--strict-mcp-config".into(), "--no-chrome".into()]);
    if host.skip {
        args.push("--dangerously-skip-permissions".into());
    }
    Ok(args)
}

fn merge(to: &mut Value, from: Value) {
    if let (Some(to), Value::Object(from)) = (to.as_object_mut(), from) {
        to.extend(from);
    }
}

/// Um que já vem com o Claude, e só desenha gráficos. Não está em nenhum arquivo.
const BUILT_IN: &str = "cc-plugin-easel@builtin";

/// Todos os plugins que a pessoa ou o projeto ligou, desligados.
fn plugins(roots: &[PathBuf], scope: &Path) -> Map<String, Value> {
    let project = scope.ancestors().map(|dir| dir.join(".claude"));
    let dirs = roots.iter().take(1).cloned().chain(project);
    let files = dirs.flat_map(|dir| ["settings.json", "settings.local.json"].map(|name| dir.join(name)));
    let read = |file: PathBuf| serde_json::from_slice::<Value>(&fs::read(file).ok()?).ok();
    let mut off = Map::from_iter([(BUILT_IN.into(), false.into())]);
    for data in files.filter_map(read) {
        let names = data["enabledPlugins"].as_object().into_iter().flat_map(|all| all.keys().cloned());
        off.extend(names.map(|name| (name, false.into())));
    }
    off
}

/// Um número de conversa novo. O sorteio é o que a biblioteca padrão pede ao sistema para os seus mapas.
pub fn new_id() -> String {
    let (a, b) = (RandomState::new().hash_one(0), RandomState::new().hash_one(1));
    let part = |n: u64, from: u32, bits: u32| n >> from & ((1 << bits) - 1);
    let (one, two, three) = (part(a, 32, 32), part(a, 16, 16), part(a, 0, 12));
    format!("{one:08x}-{two:04x}-4{three:03x}-{:04x}-{:012x}", 0x8000 | part(b, 48, 14), part(b, 0, 48))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::talks;

    const ID: &str = "aaaaaaaa-0000-4000-8000-000000000001";

    /// Abre em `<tmp>/www`, com plugins ligados na pasta do Claude e na do projeto.
    fn open(name: &str, skip: bool, resume: bool) -> (PathBuf, Vec<String>) {
        let tmp = std::env::temp_dir().join(format!("devtator-abre-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&tmp);
        let write = |path: &str, text: &str| {
            let path = tmp.join(path);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, text).unwrap();
        };
        write("claude/settings.json", r#"{"enabledPlugins":{"a@x":true,"b@x":false},"model":"haiku"}"#);
        write("www/.claude/settings.local.json", r#"{"enabledPlugins":{"c@y":true}}"#);
        write("www/.claude/settings.json", "{ quebrado");
        let host = Host {
            data: tmp.clone(),
            roots: vec![tmp.join("claude"), tmp.join("claude 2")],
            exe: "/usr/bin/devtator".into(),
            model: "opus".into(),
            skip,
            extra: json!({"statusLine": {"type": "command", "command": "x"}}),
        };
        let args = args(&host, &tmp.join("home"), &tmp.join("www"), ID, resume).unwrap();
        (tmp, args)
    }

    #[test]
    fn os_argumentos() {
        let (tmp, args) = open("argumentos", false, false);
        let after = |key: &str| args.iter().position(|arg| arg == key).map(|at| &*args[at + 1]);
        assert_eq!(after("--model"), Some("opus"));
        assert_eq!(after("--name"), Some("gerente · www"));
        assert_eq!((after("--session-id"), after("--resume")), (Some(ID), None));
        // sem o Bash e sem editar, ele não tem como mudar um projeto
        assert_eq!(after("--tools"), Some("Read,SendMessage,AskUserQuestion"));
        for flag in ["--strict-mcp-config", "--no-chrome"] {
            assert!(args.iter().any(|arg| arg == flag), "{flag}");
        }
        assert!(!args.iter().any(|arg| arg.contains("dangerously")));
        fs::remove_dir_all(tmp).unwrap();

        let (tmp, args) = open("volta", true, true);
        let after = |key: &str| args.iter().position(|arg| arg == key).map(|at| &*args[at + 1]);
        assert_eq!((after("--session-id"), after("--resume")), (None, Some(ID)));
        assert!(args.iter().any(|arg| arg == "--dangerously-skip-permissions"));
        fs::remove_dir_all(tmp).unwrap();
    }

    #[test]
    fn os_ajustes() {
        let (tmp, args) = open("ajustes", true, false);
        let file = |key: &str| {
            let path = &args[args.iter().position(|arg| arg == key).unwrap() + 1];
            fs::read_to_string(path).unwrap()
        };
        let settings: Value = serde_json::from_str(&file("--settings")).unwrap();
        let home = tmp.join("home").display().to_string();
        // as ferramentas de um plugin não passam pela trava: todos ficam desligados
        assert_eq!(settings["enabledPlugins"], json!({"a@x": false, "b@x": false, "c@y": false, BUILT_IN: false}));
        assert_eq!(settings["disableClaudeAiConnectors"], true);
        // as travas são hooks: quem desligou os seus continua com as do gerente
        assert_eq!(settings["disableAllHooks"], false);
        assert_eq!(settings["statusLine"]["command"], "x");
        // a retenção de mensagens é da pessoa: aqui ninguém mexe nela
        assert!(settings.get("crossSessionInbound").is_none() && settings.get("permissions").is_none());

        let gate = &settings["hooks"]["PreToolUse"][0];
        let roots = [tmp.join("claude"), tmp.join("claude 2")].map(|root| root.display().to_string());
        assert_eq!(gate["matcher"], "*");
        assert_eq!(gate["hooks"][0]["onFailure"], "block");
        assert_eq!(gate["hooks"][0]["command"], "/usr/bin/devtator");
        assert_eq!(gate["hooks"][0]["args"], json!([GATE, home, roots[0], roots[1]]));
        let log = &settings["hooks"]["PostToolUse"][0];
        assert_eq!((&log["matcher"], &log["hooks"][0]["args"][0]), (&json!("SendMessage"), &json!(GATE)));
        for event in ["SessionStart", "UserPromptSubmit", "Stop"] {
            let wait = &settings["hooks"][event][0]["hooks"][0];
            assert_eq!((&wait["args"], &wait["asyncRewake"]), (&json!([WAIT, home]), &json!(true)), "{event}");
            assert!(wait["timeout"].as_u64().unwrap() * 1000 < i32::MAX as u64);
        }

        let mcp: Value = serde_json::from_str(&file("--mcp-config")).unwrap();
        let server = &mcp["mcpServers"][tools::SERVER];
        assert_eq!((&server["command"], &server["args"]), (&json!("/usr/bin/devtator"), &json!([TOOLS, home])));
        assert_eq!(server["alwaysLoad"], true);

        let text = file("--append-system-prompt-file");
        assert!(text.contains(&format!("`{}`", tmp.join("www").display())) && text.contains("aberto no devtator"));
        assert!(!text.contains('{'), "ficou algo por trocar");
        fs::remove_dir_all(tmp).unwrap();
    }

    #[test]
    fn cada_conversa_tem_um_numero() {
        let ids: std::collections::HashSet<_> = (0..1000).map(|_| new_id()).collect();
        assert_eq!(ids.len(), 1000);
        for id in ids {
            assert!(talks::is_id(&id) && id.as_bytes()[14] == b'4' && b"89ab".contains(&id.as_bytes()[19]), "{id}");
        }
    }
}
