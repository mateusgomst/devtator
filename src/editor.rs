//! O Neovim que abre no lugar do harness, com as cores do tema e as pastas à vista.
//!
//! O pedido (`editor.lua`) vai no comando que abre ele. A configuração da pessoa, com ou sem o LazyVim,
//! continua como está. Quem não tem uma usa a que o `install.sh` instala, numa pasta à parte.

use std::io;
use std::path::Path;

use crate::config;
use crate::theme::Theme;

/// Grava numa pasta os arquivos do LazyVim, para o `install.sh`. Ele procura este texto no programa para saber
/// se a versão tem o editor.
pub const FILES_FLAG: &str = "--arquivos-do-editor";
const FILES: [(&str, &str); 3] = [
    ("init.lua", include_str!("../editor/init.lua")),
    ("instalar.lua", include_str!("../editor/instalar.lua")),
    ("lazy-lock.json", include_str!("../editor/lazy-lock.json")),
];

const PROGRAM: &str = "nvim";
/// O nome das pastas do LazyVim do devtator, no lugar de `nvim`.
const APP: &str = "devtator-nvim";
const SCRIPT: &str = include_str!("editor.lua");

pub fn write_files(dir: &Path) -> io::Result<()> {
    FILES.iter().try_for_each(|(name, text)| config::write(&dir.join(name), text))
}

/// O Neovim que vai abrir, e se é com a configuração do devtator.
#[derive(Debug, PartialEq)]
pub struct Found {
    program: String,
    ours: bool,
}

/// O que há para abrir, ou o nome do que falta.
pub fn find() -> Result<Found, Vec<&'static str>> {
    if cfg!(windows) {
        return if config::is_installed(PROGRAM) { Ok(Found { program: PROGRAM.into(), ours: false }) } else { Err(vec!["o Neovim"]) };
    }
    let name = std::env::var_os("NVIM_APPNAME").filter(|v| !v.is_empty()).unwrap_or(PROGRAM.into());
    let configs = config::dir().with_file_name(name);
    find_in(&config::data_dir(), &configs, config::is_installed(PROGRAM))
}

/// `own`: a pasta de configuração da pessoa. `path`: há um `nvim` no PATH.
fn find_in(data: &Path, own: &Path, path: bool) -> Result<Found, Vec<&'static str>> {
    // o nosso só está lá se o da pessoa não existia ou era antigo
    let program = data.join("devtator/nvim/bin/nvim");
    let program = match program.exists() {
        true => Some(program.to_string_lossy().into_owned()),
        false => path.then(|| PROGRAM.to_string()),
    };
    let ours = !["init.lua", "init.vim"].iter().any(|file| own.join(file).exists());
    let ready = !ours || data.join(APP).join("pronto").exists();
    match (program, ready) {
        (Some(program), true) => Ok(Found { program, ours }),
        (program, ready) => {
            Err([(program.is_none(), "o Neovim"), (!ready, "o LazyVim")].into_iter().filter_map(|(on, name)| on.then_some(name)).collect())
        }
    }
}

/// O texto da caixa que aparece no F8 quando falta algo.
pub fn guide(missing: &[&str]) -> String {
    let missing = missing.join(" e ");
    match cfg!(windows) {
        true => format!("Falta {missing}. Instale a versão 0.11.2 ou mais nova, com winget install Neovim.Neovim, e abra o devtator de novo."),
        false => format!(
            "Falta {missing}. O devtator instala tudo num terminal ao lado, sem mexer no seu Neovim. São uns 200 MB. No fim, aperte F8 de novo."
        ),
    }
}

/// O comando que instala o editor e depois deixa um shell. None onde a instalação é à mão.
#[cfg(unix)]
pub fn install() -> Option<String> {
    use crate::sys::{SHELL, quote};
    // o script vai junto com o programa: os dois são sempre da mesma versão
    let exe = std::env::current_exe().map_or("devtator".into(), |exe| exe.to_string_lossy().into_owned());
    Some(format!("DEVTATOR_BIN={} sh -c {} sh --editor; {SHELL}", quote(&exe), quote(include_str!("../install.sh"))))
}

#[cfg(windows)]
pub fn install() -> Option<String> {
    None
}

/// O comando que abre o editor com as cores de `t`.
#[cfg(unix)]
pub fn command(t: &Theme, found: &Found) -> String {
    use crate::sys::quote;
    let (theme, script, program) = (quote(&t.to_json()), quote(SCRIPT), quote(&found.program));
    let app = if found.ours { format!("NVIM_APPNAME={APP} ") } else { String::new() };
    format!("export {app}DEVTATOR_THEME={theme} DEVTATOR_EDITOR={script}; exec {program} --cmd 'lua load(vim.env.DEVTATOR_EDITOR)()'")
}

/// No Windows as aspas não passam inteiras, então o pedido vai num arquivo do devtator. Sem ele, o editor
/// abre como a pessoa o deixou.
#[cfg(windows)]
pub fn command(t: &Theme, found: &Found) -> String {
    let file = config::dir().join("editor.lua");
    let text = format!("vim.env.DEVTATOR_THEME = [==[{}]==]\n{SCRIPT}", t.to_json());
    match config::write(&file, &text) {
        Ok(()) => format!("{} --cmd \"luafile {}\"", found.program, file.display()),
        Err(_) => found.program.clone(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::theme;

    /// O script só pode usar cor que existe no tema: uma que falte some sem aviso.
    #[test]
    fn as_cores_do_script_existem_no_tema() {
        let json = theme::for_config(&config::Config::default()).0.to_json();
        let colors: serde_json::Value = serde_json::from_str(&json).unwrap();
        let is_name = |c: char| c.is_ascii_alphanumeric() || c == '_';
        let used: Vec<&str> = SCRIPT
            .match_indices("c.")
            .filter(|(i, _)| !SCRIPT[..*i].ends_with(|c: char| is_name(c) || c == '.'))
            .map(|(i, _)| SCRIPT[i + 2..].split(|c| !is_name(c)).next().unwrap())
            .collect();
        assert!(used.len() > 50);
        for name in used {
            assert!(colors.get(name).is_some(), "{name} não existe no tema");
        }
    }

    #[cfg(unix)]
    #[test]
    fn o_comando_chega_inteiro_no_sh() {
        let t = theme::for_config(&config::Config::default()).0;
        let found = Found { program: "nvim".into(), ours: false };
        let line = command(&t, &found).replace("exec 'nvim' --cmd", "printf '%s\\n%s' \"$DEVTATOR_THEME\" \"$DEVTATOR_EDITOR\"; :");
        let out = std::process::Command::new("sh").arg("-c").arg(line).output().unwrap();
        assert_eq!(String::from_utf8(out.stdout).unwrap(), format!("{}\n{SCRIPT}", t.to_json()));
    }

    /// O nosso Neovim antes do que está no PATH, e a configuração da pessoa antes da nossa.
    #[cfg(unix)]
    #[test]
    fn acha_o_editor_ou_diz_o_que_falta() {
        let tmp = std::env::temp_dir().join(format!("devtator-editor-{}", std::process::id()));
        let (data, own) = (tmp.join("data"), tmp.join("nvim"));
        let find = |path| find_in(&data, &own, path);
        let touch = |file: &str| config::write(&tmp.join(file), "").unwrap();
        assert_eq!(find(false), Err(vec!["o Neovim", "o LazyVim"]));
        assert_eq!(find(true), Err(vec!["o LazyVim"]));
        touch("data/devtator-nvim/init.lua"); // instalação pela metade
        assert_eq!(find(true), Err(vec!["o LazyVim"]));
        touch("data/devtator-nvim/pronto");
        assert_eq!(find(false), Err(vec!["o Neovim"]));
        assert_eq!(find(true), Ok(Found { program: "nvim".into(), ours: true }));
        touch("data/devtator/nvim/bin/nvim");
        let program = data.join("devtator/nvim/bin/nvim").display().to_string();
        assert_eq!(find(true), Ok(Found { program: program.clone(), ours: true }));
        touch("nvim/init.vim");
        assert_eq!(find(true), Ok(Found { program, ours: false }));
        std::fs::remove_dir_all(&tmp).unwrap();
    }
}
