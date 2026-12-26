//! Quem mudou qual arquivo, e quando duas sessões mexem no mesmo.
//!
//! O que a ferramenta de edição muda fica na conversa. O que um comando do Bash muda quase nunca fica:
//! aí o git diz quais arquivos mudaram, e a hora de cada um diz durante qual comando foi.

use std::collections::HashMap;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{self, Stdio};
use std::time::UNIX_EPOCH;

use super::Ms;
use super::history::Command;

/// Por quanto tempo uma mudança conta para o conflito.
pub const WINDOW: Ms = 30 * 60 * 1000;
/// Diferença entre a hora do arquivo e a da conversa para ser a mesma mudança.
const NEAR: Ms = 2000;
/// Teto do que é lido do git.
const MAX_BYTES: u64 = 4 << 20;

#[derive(Clone, Copy)]
struct Change {
    when: Ms,
    /// Está na conversa, e não deduzido pela hora.
    told: bool,
    /// O git não conhece o arquivo e só comandos mexeram nele: um cache, o que os testes compilam.
    rest: bool,
}

/// Os arquivos que cada sessão mudou há pouco.
#[derive(Default)]
pub struct Changes(HashMap<String, HashMap<PathBuf, Change>>);

/// Duas sessões que mudaram o mesmo arquivo.
#[derive(Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Debug)]
pub struct Clash {
    pub one: String,
    pub other: String,
    pub file: PathBuf,
}

impl Changes {
    /// O que está na conversa da sessão `id`.
    pub fn tell(&mut self, id: &str, edits: impl IntoIterator<Item = (PathBuf, Ms)>) {
        for (file, when) in edits {
            self.add(id, file, Change { when, told: true, rest: false });
        }
    }

    fn add(&mut self, id: &str, file: PathBuf, new: Change) {
        let old = self.0.entry(id.into()).or_default().entry(file).or_insert(new);
        old.rest &= new.rest;
        if new.when > old.when {
            (old.when, old.told) = (new.when, new.told);
        }
    }

    /// Descobre o que cada comando mudou. `dirs`: a pasta de cada sessão aberta. Só vale o trabalho num
    /// repositório em que outra sessão também mexe.
    pub fn guess(&mut self, commands: Vec<(String, Command)>, dirs: &[(String, PathBuf)]) {
        let mut repos: HashMap<PathBuf, Vec<(String, Command)>> = HashMap::new();
        for (id, command) in commands {
            if let Some(root) = repo(&command.dir).filter(|root| self.shared(root, &id, dirs)) {
                repos.entry(root).or_default().push((id, command));
            }
        }
        for (root, commands) in repos {
            for (file, when, rest) in changed(&root) {
                // o mais curto é o mais provável
                let during = commands.iter().filter(|(_, command)| (command.from..=command.to).contains(&when));
                let Some((id, _)) = during.min_by_key(|(_, command)| command.to - command.from) else { continue };
                let told = |files: &HashMap<_, Change>| {
                    files.get(&file).is_some_and(|change| change.told && change.when.abs_diff(when) < NEAR)
                };
                if !self.0.values().any(told) {
                    self.add(id, file, Change { when, told: false, rest });
                }
            }
        }
    }

    /// Outra sessão, além de `id`, também mexe neste repositório?
    fn shared(&self, root: &Path, id: &str, dirs: &[(String, PathBuf)]) -> bool {
        dirs.iter().any(|(other, dir)| other != id && repo(dir).as_deref() == Some(root))
            || self.0.iter().any(|(other, files)| other != id && files.keys().any(|file| file.starts_with(root)))
    }

    /// Esquece o que é antigo e as sessões que fecharam.
    pub fn forget(&mut self, now: Ms, open: impl Fn(&str) -> bool) {
        self.0.retain(|id, files| {
            files.retain(|_, change| change.when + WINDOW >= now);
            open(id)
        });
    }

    pub fn clashes(&self) -> Vec<Clash> {
        let mut who: HashMap<&PathBuf, Vec<&String>> = HashMap::new();
        for (id, files) in &self.0 {
            files.keys().for_each(|file| who.entry(file).or_default().push(id));
        }
        let mut out = Vec::new();
        for (file, mut ids) in who {
            if ids.iter().all(|id| self.0[*id][file].rest) {
                continue;
            }
            ids.sort();
            for (i, one) in ids.iter().enumerate() {
                let clash = |other: &&String| Clash { one: one.to_string(), other: other.to_string(), file: file.clone() };
                out.extend(ids[i + 1..].iter().map(clash));
            }
        }
        out.sort();
        out
    }
}

/// A raiz do repositório em que `dir` está.
fn repo(dir: &Path) -> Option<PathBuf> {
    dir.ancestors().find(|dir| dir.join(".git").exists()).map(Path::to_path_buf)
}

/// Os arquivos mudados e os novos de um repositório, com a hora de cada um e se é novo. Um apagado não tem hora.
fn changed(root: &Path) -> Vec<(PathBuf, Ms, bool)> {
    // sem travar o índice, para não atrapalhar os comandos das sessões
    let child = process::Command::new("git")
        .args(["--no-optional-locks", "status", "--porcelain", "-z", "--untracked-files=all", "--no-renames"])
        .arg("--ignore-submodules=dirty")
        .current_dir(root)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn();
    let Ok(mut child) = child else { return Vec::new() };
    let mut out = Vec::new();
    if let Some(stdout) = child.stdout.take() {
        let _ = stdout.take(MAX_BYTES).read_to_end(&mut out);
    }
    let _ = child.kill(); // só faz diferença se passou do teto
    let _ = child.wait();
    let file = |entry: &[u8]| {
        let path = root.join(String::from_utf8_lossy(entry.get(3..)?).as_ref());
        let when = path.symlink_metadata().ok()?.modified().ok()?.duration_since(UNIX_EPOCH).ok()?;
        Some((path, when.as_millis() as Ms, entry.starts_with(b"??")))
    };
    out.split(|b| *b == 0).filter_map(file).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs::{self, File};
    use std::time::Duration;

    fn pairs(changes: &Changes) -> Vec<(String, String, String)> {
        let name = |c: Clash| (c.one, c.other, c.file.file_name().unwrap().to_str().unwrap().to_string());
        changes.clashes().into_iter().map(name).collect()
    }

    fn pair(one: &str, other: &str, file: &str) -> (String, String, String) {
        (one.into(), other.into(), file.into())
    }

    #[test]
    fn mesmo_arquivo_ha_pouco() {
        let mut c = Changes::default();
        let file = |name: &str| PathBuf::from("/x").join(name);
        c.tell("a", [(file("Cart.php"), 1000), (file("so-a.php"), 1000)]);
        assert!(c.clashes().is_empty());
        c.tell("b", [(file("Cart.php"), 5000), (file("so-b.php"), 5000)]);
        assert_eq!(pairs(&c), [pair("a", "b", "Cart.php")]);
        c.tell("c", [(file("Cart.php"), 6000)]);
        assert_eq!(pairs(&c), [pair("a", "b", "Cart.php"), pair("a", "c", "Cart.php"), pair("b", "c", "Cart.php")]);
        // a sessão fechou, e o que passou de meia hora não conta
        c.forget(7000, |id| id != "c");
        assert_eq!(pairs(&c), [pair("a", "b", "Cart.php")]);
        c.forget(1000 + WINDOW, |_| true);
        assert_eq!(pairs(&c), [pair("a", "b", "Cart.php")]);
        c.forget(1001 + WINDOW, |_| true);
        assert!(c.clashes().is_empty());
        // vale a última mudança, mesmo que uma mais antiga chegue depois
        c.tell("a", [(file("Cart.php"), 9000)]);
        c.tell("a", [(file("Cart.php"), 1000)]);
        c.forget(5000 + WINDOW, |_| true);
        assert_eq!(pairs(&c), [pair("a", "b", "Cart.php")]);
    }

    /// O Bash não conta o que mudou: vale o git com a hora de cada arquivo.
    #[test]
    fn mudanca_pelo_bash() {
        let tmp = std::env::temp_dir().join(format!("devtator-mudancas-{}", std::process::id()));
        let _ = fs::remove_dir_all(&tmp);
        let shop = tmp.join("loja");
        fs::create_dir_all(shop.join("app/nova pasta")).unwrap();
        let git = |args: &[&str]| {
            let id = ["-c", "user.name=t", "-c", "user.email=t@t", "-c", "commit.gpgsign=false"];
            assert!(std::process::Command::new("git").args(id).args(args).current_dir(&shop).output().unwrap().status.success());
        };
        let touch = |name: &str, at: Ms| {
            fs::write(shop.join(name), format!("{name} {at}")).unwrap();
            let file = File::options().write(true).open(shop.join(name)).unwrap();
            file.set_modified(UNIX_EPOCH + Duration::from_millis(at)).unwrap();
        };
        git(&["init", "-q"]);
        for name in ["app/igual.php", "app/frete.php", "app/ação.php", "app/apagado.php"] {
            touch(name, 1000);
        }
        git(&["add", "-A"]);
        git(&["commit", "-qm", "x"]);

        let run = |dir: &Path, from, to| Command { dir: dir.into(), from, to };
        let open = |dirs: &[(&str, &Path)]| -> Vec<(String, PathBuf)> {
            dirs.iter().map(|(id, dir)| (id.to_string(), dir.to_path_buf())).collect()
        };
        touch("app/frete.php", 50_000);
        touch("app/ação.php", 52_000);
        touch("app/nova pasta/x y.php", 55_000);
        fs::remove_file(shop.join("app/apagado.php")).unwrap();

        // sozinha no repositório: nem olha
        let mut c = Changes::default();
        c.guess(vec![("a".into(), run(&shop, 40_000, 60_000))], &open(&[("a", &shop), ("b", &tmp)]));
        assert!(c.0.values().all(HashMap::is_empty));

        // um comando longo de "a" e um curto de "b" ao mesmo tempo: o curto é o mais provável
        let both = open(&[("a", &shop.join("app")), ("b", &shop)]);
        let commands = || vec![("a".into(), run(&shop.join("app"), 40_000, 60_000)), ("b".into(), run(&shop, 49_000, 51_000))];
        c.guess(commands(), &both);
        let has = |c: &Changes, id: &str| {
            let mut names: Vec<_> = c.0.get(id).into_iter().flatten().map(|(f, _)| f.strip_prefix(&shop).unwrap().to_str().unwrap().to_string()).collect();
            names.sort();
            names
        };
        assert_eq!(has(&c, "a"), ["app/ação.php", "app/nova pasta/x y.php"]);
        assert_eq!(has(&c, "b"), ["app/frete.php"]);
        assert!(c.clashes().is_empty());

        // outra sessão contou que foi ela quem mudou: o comando que rodava junto não leva a culpa
        let mut c = Changes::default();
        c.tell("b", [(shop.join("app/ação.php"), 52_300)]);
        c.guess(vec![("a".into(), run(&shop, 40_000, 60_000))], &both);
        assert_eq!(has(&c, "a"), ["app/frete.php", "app/nova pasta/x y.php"]);

        // a mesma sessão muda pelo Bash o que a outra mudou antes: conflito
        c.tell("b", [(shop.join("app/frete.php"), 10_000)]);
        assert_eq!(pairs(&c), [pair("a", "b", "frete.php")]);

        // arquivo novo em que só comandos mexeram é resto deles, como o que os testes compilam
        let rest = |name: &str| {
            let mut c = Changes::default();
            for (id, at) in [("a", 50_000), ("b", 90_000)] {
                touch(name, at);
                c.guess(vec![(id.into(), run(&shop, at - 100, at + 100))], &both);
            }
            c
        };
        assert!(rest("app/cache.pyc").clashes().is_empty());
        assert_eq!(pairs(&rest("app/frete.php")), [pair("a", "b", "frete.php")]); // este já estava no git
        let mut c = rest("app/cache.pyc");
        c.tell("a", [(shop.join("app/cache.pyc"), 95_000)]); // mas se alguém editou, é de verdade
        assert_eq!(pairs(&c), [pair("a", "b", "cache.pyc")]);
        // fora de um repositório não há o que olhar
        c.guess(vec![("a".into(), run(&tmp, 0, 99_000))], &open(&[("a", &tmp), ("b", &tmp)]));
        fs::remove_dir_all(&tmp).unwrap();
    }
}
