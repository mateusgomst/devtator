//! O Neovim que abre no lugar do harness, com as cores do tema e as pastas à vista.
//!
//! O pedido (`editor.lua`) vai no comando que abre ele. A configuração da pessoa, com ou sem o LazyVim,
//! continua como está.

use crate::theme::Theme;

pub const PROGRAM: &str = "nvim";
const SCRIPT: &str = include_str!("editor.lua");

/// O comando que abre o editor com as cores de `t`.
#[cfg(unix)]
pub fn command(t: &Theme) -> String {
    use crate::sys::{exec, quote};
    let (theme, script) = (quote(&t.to_json()), quote(SCRIPT));
    let open = exec(&format!("{PROGRAM} --cmd 'lua load(vim.env.DEVTATOR_EDITOR)()'"));
    format!("export DEVTATOR_THEME={theme} DEVTATOR_EDITOR={script}; {open}")
}

/// No Windows as aspas não passam inteiras, então o pedido vai num arquivo do devtator. Sem ele, o editor
/// abre como a pessoa o deixou.
#[cfg(windows)]
pub fn command(t: &Theme) -> String {
    let file = crate::config::dir().join("editor.lua");
    let text = format!("vim.env.DEVTATOR_THEME = [==[{}]==]\n{SCRIPT}", t.to_json());
    match crate::config::write(&file, &text) {
        Ok(()) => format!("{PROGRAM} --cmd \"luafile {}\"", file.display()),
        Err(_) => PROGRAM.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{config, theme};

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
        let line = command(&t).replace("exec nvim --cmd", "printf '%s\\n%s' \"$DEVTATOR_THEME\" \"$DEVTATOR_EDITOR\"; :");
        let out = std::process::Command::new("sh").arg("-c").arg(line).output().unwrap();
        assert_eq!(String::from_utf8(out.stdout).unwrap(), format!("{}\n{SCRIPT}", t.to_json()));
    }
}
