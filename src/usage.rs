//! O uso do Claude Code: quanto do contexto e dos limites do plano já foi.
//!
//! O Claude só conta isso para a status line dele. Então, ao abrir o Claude, o devtator se põe como a
//! status line daquela sessão (`claude --settings`), e o Claude chama `devtator --uso` a cada resposta.
//! Nada muda em `~/.claude`, e nada do que chega é gravado.

use std::fs;
use std::io::{self, Read, Write};
use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

use ratatui::style::{Color, Modifier};
use ratatui::text::Span;
use serde::Deserialize;
use serde_json::{Value, json};

use crate::theme::{self, Theme};
use crate::{config, sys, talks};

/// O devtator chamado pelo Claude: lê os dados na entrada e escreve a linha.
pub const FLAG: &str = "--uso";
/// De quantos em quantos segundos o Claude chama de novo quando está parado: o tempo que falta anda.
const EVERY: u32 = 60;
/// A partir de quantos por cento a cor avisa.
const HIGH: f64 = 75.0;
const FULL: f64 = 90.0;
/// O recuo que o Claude dá à linha, dos dois lados.
const MARGIN: usize = 4;

// ---- ligar ----

/// O comando que abre o Claude com o uso ligado e com as cores do tema `t`. Os outros comandos voltam como
/// vieram, e também o do Claude com um `--settings` da pessoa. Se ela já tiver uma status line, vão só as
/// cores.
pub fn watch(cmd: &str, dir: &Path, t: &Theme) -> String {
    let taken = ["--settings", "-p", "--print"];
    let exe = std::env::current_exe().ok().and_then(|p| p.into_os_string().into_string().ok());
    match exe {
        Some(exe) if talks::is_claude(cmd) && !talks::has_arg(cmd, &taken) => {
            let own = Own::read(&talks::root(), dir);
            with(cmd, &exe, !own.line, colors(own.theme.as_deref(), t.light))
        }
        _ => cmd.to_string(),
    }
}

/// O tema do Claude que combina com o do devtator. None para não mexer no dele.
fn colors(own: Option<&str>, light: bool) -> Option<&'static str> {
    // `auto`: ele pergunta o fundo, e quem responde é o devtator
    Some(match (own, light) {
        (None | Some("auto" | "dark" | "light"), _) => "auto",
        (Some("dark-daltonized" | "light-daltonized"), true) => "light-daltonized",
        (Some("dark-daltonized" | "light-daltonized"), false) => "dark-daltonized",
        (Some("dark-ansi" | "light-ansi"), true) => "light-ansi",
        (Some("dark-ansi" | "light-ansi"), false) => "dark-ansi",
        _ => return None, // personalizado
    })
}

/// Os ajustes da sessão. `exe` já vem como o shell do Claude precisa.
fn settings(exe: &str, line: bool, colors: Option<&str>) -> Value {
    let mut out = serde_json::Map::new();
    if line {
        let command = format!("{exe} {FLAG} {}", theme::native_code());
        let line = json!({ "type": "command", "command": command.trim_end(), "refreshInterval": EVERY });
        out.insert("statusLine".into(), line);
    }
    if let Some(colors) = colors {
        out.insert("theme".into(), colors.into());
    }
    out.into()
}

/// Os mesmos ajustes para o gerente, que tem um arquivo só dele.
pub fn for_manager(exe: &str, root: &Path, dir: &Path, t: &Theme) -> Value {
    let own = Own::read(root, dir);
    settings(&for_claude(exe), !own.line, colors(own.theme.as_deref(), t.light))
}

#[cfg(unix)]
fn with(cmd: &str, exe: &str, line: bool, colors: Option<&str>) -> String {
    let settings = settings(&for_claude(exe), line, colors).to_string();
    sys::exec(&format!("{} --settings {}", cmd.trim_end(), sys::quote(&settings)))
}

#[cfg(unix)]
fn for_claude(exe: &str) -> String {
    sys::quote(exe)
}

/// No Windows as aspas do JSON não passam inteiras por um `claude.cmd`, então ele vai num arquivo.
#[cfg(windows)]
fn with(cmd: &str, exe: &str, line: bool, colors: Option<&str>) -> String {
    with_file(cmd, &settings(&for_claude(exe), line, colors).to_string(), &config::dir().join("uso.json"))
}

#[cfg(windows)]
fn with_file(cmd: &str, settings: &str, file: &Path) -> String {
    let same = fs::read_to_string(file).is_ok_and(|text| text == settings);
    if same || config::write(file, settings).is_ok() {
        format!("{} --settings \"{}\"", cmd.trim_end(), file.display())
    } else {
        cmd.to_string()
    }
}

/// O caminho como o Claude do Windows precisa: ele usa o Git Bash ou, sem ele, o PowerShell. Os dois
/// entendem um caminho com `/` e sem aspas. Com espaços, vale o caminho curto.
#[cfg(windows)]
fn for_claude(exe: &str) -> String {
    let plain = |path: &String| path.chars().all(|c| c.is_alphanumeric() || r"\/:._-~".contains(c));
    match Some(exe.to_string()).filter(plain).or_else(|| sys::short(exe).filter(plain)) {
        Some(path) => path.replace('\\', "/"),
        None => format!("'{}'", exe.replace('\\', "/").replace('\'', r"'\''")), // só no Git Bash
    }
}

/// O que a pessoa já escolheu no Claude, para ela ou para o projeto. O `--settings` tomaria o lugar.
#[derive(Default, PartialEq, Debug)]
struct Own {
    line: bool,
    theme: Option<String>,
}

impl Own {
    fn read(root: &Path, dir: &Path) -> Self {
        #[derive(Deserialize)]
        struct Theme {
            theme: Option<String>,
        }
        let mut own = Self::default();
        // o último é o que vale mais
        for file in [root.join("settings.json"), dir.join(".claude/settings.json"), dir.join(".claude/settings.local.json")] {
            let Ok(text) = fs::read_to_string(file) else { continue };
            own.line |= text.contains("\"statusLine\"");
            own.theme = serde_json::from_str::<Theme>(&text).ok().and_then(|t| t.theme).or(own.theme);
        }
        own
    }
}

// ---- a linha ----

/// O que interessa do que o Claude manda. Qualquer parte pode faltar.
#[derive(Deserialize, Default)]
struct Report {
    /// Só vem depois da primeira pergunta nesta sessão.
    prompt_id: Option<String>,
    context_window: Option<Used>,
    rate_limits: Option<Limits>,
}

#[derive(Deserialize)]
struct Limits {
    five_hour: Option<Used>,
    seven_day: Option<Used>,
}

#[derive(Deserialize)]
struct Used {
    used_percentage: Option<f64>,
    /// Quando zera, em segundos desde 1970.
    resets_at: Option<f64>,
}

/// Lê os dados, escreve a linha e termina. `native`: as cores do terminal, que daqui não dá para perguntar.
pub fn print(native: &str) -> io::Result<()> {
    let mut text = Vec::new();
    io::stdin().read_to_end(&mut text)?;
    let report = serde_json::from_slice(&text).unwrap_or_default();
    let now = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0.0, |t| t.as_secs_f64());
    let cols = std::env::var("COLUMNS").ok().and_then(|c| c.parse().ok()).unwrap_or(usize::MAX);
    let config = config::load().ok().flatten().unwrap_or_default();
    theme::set_native_code(native);
    let mut t = theme::for_config(&config).0;
    if t.paints {
        // a sessão troca as cores básicas pelas do tema, então a linha acompanha até quando ele muda
        (t.fg, t.usage_low) = (Color::Reset, Color::Indexed(2));
        (t.usage_high, t.usage_full) = (Color::Indexed(3), Color::Indexed(1));
    }
    let spans = line(&report, now, cols.saturating_sub(MARGIN), &t);
    writeln!(io::stdout(), "{}", ansi(&spans))
}

/// Uma parte da linha: o nome, a porcentagem e o instante em que zera.
type Part = (&'static str, f64, Option<f64>);

/// Quanto escrever sobre a hora em que zera.
#[derive(Clone, Copy, PartialEq)]
enum Look {
    Full,
    Medium,
    Short,
}

/// `contexto 42%   5h 9% zera em 2h40, às 16:00   7d 39% zera 23/12 às 11:00`.
/// Sem espaço, sai o tempo que falta, depois ficam só os horários, e por fim sai o contexto.
fn line<'a>(report: &Report, now: f64, cols: usize, t: &Theme) -> Vec<Span<'a>> {
    let mut parts: Vec<Part> = Vec::new();
    // ao continuar uma conversa, até a primeira resposta o Claude mede contra a janela inteira, e não até
    // o ponto em que compacta: o número sairia menor do que é
    let context = report.context_window.as_ref().filter(|_| report.prompt_id.is_some());
    let limits = report.rate_limits.as_ref();
    let (five, seven) = (limits.and_then(|l| l.five_hour.as_ref()), limits.and_then(|l| l.seven_day.as_ref()));
    for (name, used) in [("contexto", context), ("5h", five), ("7d", seven)] {
        if let Some((used, percent)) = used.and_then(|u| Some((u, u.used_percentage?))) {
            parts.push((name, percent, used.resets_at.filter(|at| *at > now)));
        }
    }

    for look in [Look::Full, Look::Medium, Look::Short] {
        let spans = spans(&parts, now, look, t);
        if spans.iter().map(Span::width).sum::<usize>() <= cols {
            return spans;
        }
    }
    if parts.len() > 1 {
        parts.retain(|part| part.0 != "contexto");
    }
    spans(&parts, now, Look::Short, t)
}

fn spans<'a>(parts: &[Part], now: f64, look: Look, t: &Theme) -> Vec<Span<'a>> {
    let mut out = Vec::new();
    for (name, percent, at) in parts {
        if !out.is_empty() {
            out.push(Span::raw(if look == Look::Short { "  " } else { "   " }));
        }
        let color = match *percent {
            p if p >= FULL => t.usage_full,
            p if p >= HIGH => t.usage_high,
            _ => t.usage_low,
        };
        out.push(t.span(t.fg, format!("{name} ")));
        out.push(t.strong(color, format!("{percent:.0}%")));
        if let Some(at) = at {
            let (day, hour) = clock(*at);
            let text = match (look, *name) {
                (Look::Full, "5h") => format!(" zera em {}, às {hour}", wait(at - now)),
                (Look::Medium, "5h") => format!(" zera às {hour}"),
                (Look::Short, "5h") => format!(" {hour}"),
                (Look::Full | Look::Medium, _) => format!(" zera {day} às {hour}"),
                (Look::Short, _) => format!(" {day} {hour}"),
            };
            out.push(t.span(t.fg, text));
        }
    }
    out
}

/// O dia e a hora locais: `23/12` e `16:00`.
fn clock(at: f64) -> (String, String) {
    let at = sys::local_time(at as i64);
    (format!("{:02}/{:02}", at.day, at.month), format!("{:02}:{:02}", at.hour, at.minute))
}

/// Quanto falta, arredondado para cima: `35min` ou `2h40`.
fn wait(secs: f64) -> String {
    let min = (secs / 60.0).ceil() as u64;
    match (min / 60, min % 60) {
        (0, m) => format!("{m}min"),
        (h, 0) => format!("{h}h"),
        (h, m) => format!("{h}h{m:02}"),
    }
}

/// O texto com as cores em códigos do terminal.
fn ansi(spans: &[Span]) -> String {
    let mut out = String::new();
    for span in spans {
        let bold = if span.style.add_modifier.contains(Modifier::BOLD) { ";1" } else { "" };
        match span.style.fg {
            Some(Color::Rgb(r, g, b)) => out += &format!("\x1b[0{bold};38;2;{r};{g};{b}m"),
            Some(Color::Indexed(i @ 0..8)) => out += &format!("\x1b[0{bold};3{i}m"),
            _ => out += &format!("\x1b[0{bold}m"),
        }
        out += &span.content;
    }
    out + "\x1b[0m"
}

#[cfg(test)]
mod tests {
    use super::*;

    const NOW: f64 = 1_797_967_200.0;

    fn text(json: &str, cols: usize) -> String {
        let t = theme::for_config(&config::Config::default()).0;
        line(&serde_json::from_str(json).unwrap(), NOW, cols, &t).iter().map(|s| s.content.as_ref()).collect()
    }

    fn report(context: f64, five: f64, seven: f64) -> String {
        format!(
            r#"{{"prompt_id":"a","session_name":"\"five_hour\":{{\"used_percentage\":1}}","context_window":{{"used_percentage":{context},"current_usage":null}},
            "rate_limits":{{"five_hour":{{"used_percentage":{five},"resets_at":{}}},"seven_day":{{"used_percentage":{seven},"resets_at":{}}}}}}}"#,
            NOW + 9590.0, // 2h39m50
            NOW + 97_200.0
        )
    }

    #[test]
    fn mostra_contexto_e_limites() {
        // o fuso é o de quem roda o teste
        let (hour, (day, seven)) = (clock(NOW + 9590.0).1, clock(NOW + 97_200.0));
        let limits = format!("5h 9% zera em 2h40, às {hour}   7d 39% zera {day} às {seven}");
        assert_eq!(text(&report(42.0, 9.0, 39.0), 100), format!("contexto 42%   {limits}"));
        // antes da primeira resposta, e com chave de API, faltam partes
        assert_eq!(text(&report(3.0, 9.0, 39.0).replace("prompt_id", "x"), 100), limits);
        assert_eq!(text(r#"{"prompt_id":"a","context_window":{"used_percentage":3}}"#, 100), "contexto 3%");
        assert_eq!(text(r#"{"prompt_id":"a","context_window":{"used_percentage":null},"rate_limits":{}}"#, 100), "");
        assert_eq!(text("{}", 100), "");
        // já zerou: sem a hora
        assert_eq!(text(r#"{"rate_limits":{"five_hour":{"used_percentage":9,"resets_at":10}}}"#, 100), "5h 9%");
    }

    #[test]
    fn cabe_em_qualquer_largura() {
        let json = report(42.0, 9.0, 39.0);
        for cols in 31..120 {
            let line = text(&json, cols);
            assert!(Span::raw(&line).width() <= cols, "{cols}: {line}");
        }
        let (hour, (day, seven)) = (clock(NOW + 9590.0).1, clock(NOW + 97_200.0));
        assert!(text(&json, 72).contains("zera em 2h40, às "));
        assert_eq!(text(&json, 71), format!("contexto 42%   5h 9% zera às {hour}   7d 39% zera {day} às {seven}"));
        assert_eq!(text(&json, 62), format!("contexto 42%  5h 9% {hour}  7d 39% {day} {seven}"));
        assert_eq!(text(&json, 34), format!("5h 9% {hour}  7d 39% {day} {seven}"));
        assert_eq!(text(r#"{"prompt_id":"a","context_window":{"used_percentage":3}}"#, 0), "contexto 3%");
    }

    /// Confere com o `date` do sistema, que também usa o fuso daqui.
    #[test]
    fn a_hora_e_a_local() {
        for at in [NOW, NOW + 9590.0, NOW + 15_000_000.0] {
            let out = std::process::Command::new("date").arg("-d").arg(format!("@{at}")).arg("+%d/%m %H:%M").output().unwrap();
            let (day, hour) = clock(at);
            assert_eq!(String::from_utf8(out.stdout).unwrap().trim(), format!("{day} {hour}"));
        }
    }

    #[test]
    fn a_cor_avisa() {
        let t = theme::for_config(&config::Config::default()).0;
        let spans = line(&serde_json::from_str(&report(74.9, 75.0, 90.0)).unwrap(), NOW, 100, &t);
        let numbers: Vec<_> = spans.iter().filter(|s| s.content.ends_with('%')).map(|s| s.style.fg.unwrap()).collect();
        assert_eq!(numbers, [t.usage_low, t.usage_high, t.usage_full]);
        assert_eq!(ansi(&[Span::raw("a"), t.strong(Color::Rgb(1, 2, 3), "b"), t.span(Color::Indexed(2), "c")]),
            "\x1b[0ma\x1b[0;1;38;2;1;2;3mb\x1b[0;32mc\x1b[0m");
    }

    #[test]
    fn quanto_falta() {
        let cases = [(1.0, "1min"), (2100.0, "35min"), (3600.0, "1h"), (3601.0, "1h01"), (9600.0, "2h40")];
        for (secs, want) in cases {
            assert_eq!(wait(secs), want);
        }
    }

    #[test]
    fn liga_so_no_claude() {
        let dir = std::env::temp_dir().join(format!("devtator-uso-{}", std::process::id()));
        fs::create_dir_all(dir.join(".claude")).unwrap();
        let t = theme::for_config(&config::Config::default()).0;
        for cmd in ["codex --yolo", "kiro-cli chat", "cat", "claude --settings x.json", "claude --settings={}", "claude -p oi", "claude | tee log"] {
            assert_eq!(watch(cmd, &dir, &t), cmd);
        }
        // quem já tem a sua fica com ela
        assert_eq!(Own::read(&dir, &dir), Own::default());
        fs::write(dir.join("settings.json"), r#"{"theme":"dark-daltonized"}"#).unwrap();
        fs::write(dir.join(".claude/settings.local.json"), r#"{"statusLine":{"type":"command"}}"#).unwrap();
        assert_eq!(Own::read(&dir.join("nada"), &dir), Own { line: true, theme: None });
        assert_eq!(Own::read(&dir, &dir), Own { line: true, theme: Some("dark-daltonized".into()) });
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn o_claude_fica_na_luz_do_tema() {
        assert_eq!(settings("d", false, colors(Some("dark"), true)), json!({ "theme": "auto" }));
        assert_eq!(settings("d", false, colors(Some("custom:meu"), true)), json!({}));
        assert_eq!((colors(None, true), colors(Some("auto"), false)), (Some("auto"), Some("auto")));
        assert_eq!(colors(Some("dark-daltonized"), true), Some("light-daltonized"));
        assert_eq!(colors(Some("light-ansi"), false), Some("dark-ansi"));
    }

    /// O que o sh entende é o que o Claude tem que receber, mesmo com aspas e espaços no caminho.
    #[cfg(unix)]
    #[test]
    fn o_claude_recebe_os_ajustes() {
        let exe = "/tmp/pasta d'água/devtator";
        let cmd = with("claude --model=opus ", exe, true, Some("auto"));
        assert!(cmd.starts_with("exec claude --model=opus --settings '{"));
        assert!(with("FOO=1 claude", exe, true, None).starts_with("FOO=1 claude --settings '"));
        let args = cmd.strip_prefix("exec claude").unwrap();
        let out = std::process::Command::new("sh").arg("-c").arg(format!("printf '%s\\n' {args}")).output().unwrap();
        let out = String::from_utf8(out.stdout).unwrap();
        let json: serde_json::Value = serde_json::from_str(out.lines().last().unwrap()).unwrap();
        assert_eq!(json["statusLine"]["command"], r"'/tmp/pasta d'\''água/devtator' --uso");
        assert_eq!(json["theme"], "auto");
    }

    #[cfg(windows)]
    #[test]
    fn o_claude_recebe_os_ajustes() {
        let dir = std::env::temp_dir().join(format!("devtator-ajustes-{}", std::process::id()));
        fs::create_dir_all(dir.join("com espaço")).unwrap();
        let (file, exe) = (dir.join("uso.json"), dir.join("com espaço/devtator.exe"));
        fs::write(&exe, "").unwrap();
        let run = |exe: &str| {
            let cmd = with_file("claude --model=opus ", &settings(&for_claude(exe), true, None).to_string(), &file);
            assert_eq!(cmd, format!("claude --model=opus --settings \"{}\"", file.display()));
            let json: serde_json::Value = serde_json::from_str(&fs::read_to_string(&file).unwrap()).unwrap();
            json["statusLine"]["command"].as_str().unwrap().to_string()
        };
        assert_eq!(run(r"C:\bin\devtator.exe"), "C:/bin/devtator.exe --uso");
        // um caminho com espaços vira o curto. Se o disco não tem um, fica entre aspas
        let line = run(exe.to_str().unwrap());
        assert!(!line.contains(' ') || line.starts_with('\'') || line.matches(' ').count() == 1, "{line}");
        assert!(line.ends_with(" --uso") && !line.contains('\\'), "{line}");
        fs::remove_dir_all(&dir).unwrap();
    }
}
