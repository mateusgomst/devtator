//! Quem cuida de qual pasta.
//!
//! Cada gerente aberto tem uma pasta com os arquivos dele e uma trava, que o sistema solta sozinho
//! quando o processo termina. Uma sessão é do gerente da pasta mais próxima dela.

use std::fs::{self, File, TryLockError};
use std::io;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::{config, sys, talks};

const LOCK: &str = "trava";
const OWNER: &str = "dono.json";
const CALL: &str = "chamado";
const EDITOR: &str = "editor";

/// Um gerente aberto.
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub struct Owner {
    /// Cuida desta pasta e de tudo o que está dentro.
    pub scope: PathBuf,
    /// O número da conversa dele.
    pub talk: String,
    /// O devtator em que ele está, e quando esse processo começou.
    pid: u32,
    start: String,
}

/// A vez de cuidar de uma pasta. Vale enquanto existir.
pub struct Claim {
    pub home: PathBuf,
    pub owner: Owner,
    lock: File,
}

/// A pasta com os arquivos do gerente de `scope`.
pub fn home(data: &Path, scope: &Path) -> PathBuf {
    let name = scope.file_name().map(|name| talks::folder(Path::new(name))).unwrap_or_default();
    // FNV-1a: o nome sozinho se repete, e o caminho inteiro sem as barras também
    let hash = |hash: u32, byte: &u8| (hash ^ *byte as u32).wrapping_mul(0x0100_0193);
    let number = scope.as_os_str().as_encoded_bytes().iter().fold(0x811c_9dc5, hash);
    data.join("abertos").join(format!("{name}-{number:08x}"))
}

/// Passa a cuidar de `scope`. None se outro já cuida.
pub fn claim(data: &Path, scope: &Path, talk: &str) -> io::Result<Option<Claim>> {
    let home = home(data, scope);
    sys::private_dir(&home)?;
    // só para escrever: no Windows, um arquivo aberto para acrescentar não aceita trava
    let lock = File::options().create(true).write(true).truncate(false).open(home.join(LOCK))?;
    match lock.try_lock() {
        Ok(()) => {}
        Err(TryLockError::WouldBlock) => return Ok(None),
        Err(TryLockError::Error(e)) => return Err(e),
    }
    // o que o dono anterior deixou não vale para este
    for file in talks::list(&home).filter(|path| !path.ends_with(LOCK)) {
        fs::remove_file(file)?;
    }
    let pid = std::process::id();
    let start = sys::started(&pid.to_string()).unwrap_or_default();
    let owner = Owner { scope: scope.into(), talk: talk.into(), pid, start };
    owner.save(&home)?;
    Ok(Some(Claim { home, owner, lock }))
}

impl Owner {
    /// A janela dele está com um editor aberto na sala do gerente: trazer a conversa fecha o editor.
    pub fn editing(&self, data: &Path) -> bool {
        home(data, &self.scope).join(EDITOR).exists()
    }

    fn save(&self, home: &Path) -> io::Result<()> {
        config::write(&home.join(OWNER), &serde_json::to_string(self)?)
    }
}

impl Claim {
    /// A conversa do gerente mudou de número, com um `/clear` por exemplo.
    pub fn rename(&mut self, talk: &str) {
        if self.owner.talk != talk {
            self.owner.talk = talk.into();
            let _ = self.owner.save(&self.home); // sem gravar, quem trouxer o gerente volta à conversa antiga
        }
    }

    /// Outra janela pediu esta conversa. Quem pergunta fica com o pedido: ninguém mais desiste dele.
    pub fn called(&self) -> bool {
        fs::remove_file(self.home.join(CALL)).is_ok()
    }
}

impl Drop for Claim {
    fn drop(&mut self) {
        let _ = fs::remove_file(self.home.join(OWNER));
        // só fechar o arquivo não basta: um programa que outra thread está abrindo neste instante ainda tem ele
        let _ = self.lock.unlock();
    }
}

/// Diz às outras janelas se há um editor aberto na sala do gerente. A próxima a cuidar da pasta apaga o aviso.
pub fn mark_editor(home: &Path, open: bool) {
    let file = home.join(EDITOR);
    // sem gravar, só falta o aviso: trazer o gerente continua funcionando
    let _ = if open { config::write(&file, "") } else { fs::remove_file(file) };
}

/// O dono da pasta `home`, se ele está vivo.
pub fn read(home: &Path) -> Option<Owner> {
    let owner: Owner = serde_json::from_slice(&fs::read(home.join(OWNER)).ok()?).ok()?;
    (sys::started(&owner.pid.to_string())? == owner.start).then_some(owner)
}

/// Todos os gerentes abertos.
pub fn live(data: &Path) -> Vec<Owner> {
    talks::list(&data.join("abertos")).filter_map(|home| read(&home)).collect()
}

/// O gerente de uma sessão que está em `dir`: o da pasta mais próxima.
pub fn nearest<'a>(owners: &'a [Owner], dir: &Path) -> Option<&'a Owner> {
    let over = owners.iter().filter(|owner| dir.starts_with(&owner.scope));
    over.max_by_key(|owner| owner.scope.components().count())
}

/// Pede à janela em que o gerente de `scope` está para fechar ele: a conversa vem para cá.
pub fn call(data: &Path, scope: &Path) -> io::Result<()> {
    config::write(&home(data, scope).join(CALL), "")
}

/// Desiste do pedido. Se ficasse lá, o gerente fecharia sem ninguém para receber ele. Devolve false se já é
/// tarde: a janela dele pegou o pedido e está fechando ele.
pub fn uncall(data: &Path, scope: &Path) -> bool {
    fs::remove_file(home(data, scope).join(CALL)).is_ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scratch(name: &str) -> PathBuf {
        let tmp = std::env::temp_dir().join(format!("devtator-dono-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&tmp);
        tmp
    }

    #[test]
    fn um_gerente_por_pasta() {
        let data = scratch("trava");
        let (www, shop) = (Path::new("/var/www"), Path::new("/var/www/loja"));
        assert!(live(&data).is_empty());
        let mut first = claim(&data, www, "c1").unwrap().unwrap();
        assert!(claim(&data, www, "c2").unwrap().is_none());
        let second = claim(&data, shop, "c3").unwrap().unwrap(); // o de uma pasta de dentro pode
        let mut got: Vec<_> = live(&data).into_iter().map(|o| (o.scope, o.talk)).collect();
        got.sort();
        assert_eq!(got, [(www.to_path_buf(), "c1".to_string()), (shop.to_path_buf(), "c3".to_string())]);

        first.rename("c9");
        assert_eq!(read(&first.home).unwrap().talk, "c9");
        // o editor aberto lá é de um gerente só, e some do aviso quando fecha
        mark_editor(&first.home, true);
        assert!(first.owner.editing(&data) && !second.owner.editing(&data));
        mark_editor(&first.home, false);
        assert!(!first.owner.editing(&data));
        mark_editor(&first.home, true);
        // o pedido é de quem pega ele primeiro: a janela que fecha o gerente, ou a que desiste
        assert!(!first.called());
        call(&data, www).unwrap();
        assert!(!second.called() && first.called());
        assert!(!uncall(&data, www)); // tarde demais
        call(&data, www).unwrap();
        assert!(uncall(&data, www) && !first.called());
        // e quem abre depois não herda ele
        call(&data, www).unwrap();
        drop(first);
        assert_eq!(live(&data).len(), 1);
        let again = claim(&data, www, "c4").unwrap().unwrap();
        assert!(!again.called() && !again.owner.editing(&data));
        drop((again, second));
        assert!(live(&data).is_empty());
        fs::remove_dir_all(&data).unwrap();
    }

    /// O devtator que morreu de repente deixa os arquivos para trás. A trava, não.
    #[test]
    fn dono_que_morreu_nao_atrapalha() {
        let data = scratch("morto");
        let www = Path::new("/var/www");
        let place = home(&data, www);
        fs::create_dir_all(&place).unwrap();
        // o número do processo é o deste teste, mas ele começou em outra hora
        let old = format!(r#"{{"scope":"/var/www","talk":"c1","pid":{},"start":"1"}}"#, std::process::id());
        for junk in [&*old, "{", "", "[]"] {
            fs::write(place.join(OWNER), junk).unwrap();
            fs::write(place.join(CALL), "").unwrap();
            assert!(live(&data).is_empty(), "{junk}");
            let claim = claim(&data, www, "c2").unwrap().unwrap();
            assert!(!claim.called());
            assert_eq!(live(&data)[0].talk, "c2");
        }
        fs::remove_dir_all(&data).unwrap();
    }

    #[test]
    fn cada_pasta_tem_os_seus_arquivos() {
        let data = Path::new("/d");
        let all = ["/x/a/b", "/x/a-b", "/x/a_b", "/x/b", "/"].map(|dir| home(data, Path::new(dir)));
        for (i, one) in all.iter().enumerate() {
            assert!(one.starts_with("/d/abertos") && all[..i].iter().all(|other| other != one), "{all:?}");
        }
        assert_eq!(home(data, Path::new("/x/b")), home(data, Path::new("/x/b")));
    }

    #[test]
    fn o_da_pasta_mais_proxima() {
        let owner = |scope: &str| Owner { scope: scope.into(), talk: scope.into(), pid: 1, start: String::new() };
        let all = [owner("/var/www"), owner("/var/www/geo/api"), owner("/var/www/geo")];
        let of = |dir: &str| nearest(&all, Path::new(dir)).map(|o| o.scope.to_str().unwrap());
        assert_eq!(of("/var/www"), Some("/var/www"));
        assert_eq!(of("/var/www/geo"), Some("/var/www/geo"));
        assert_eq!(of("/var/www/geo/site"), Some("/var/www/geo"));
        assert_eq!(of("/var/www/geo/api/v2"), Some("/var/www/geo/api"));
        // `geo` não cobre `geologia`
        assert_eq!(of("/var/www/geologia"), Some("/var/www"));
        assert_eq!(of("/home"), None);
    }
}
