//! Fechar o terminal encerra o devtator em qualquer tela. Antes ele ficava órfão, em loop, gastando
//! um núcleo inteiro. Ver `use-dev-tty` no Cargo.toml.
//!
//! O outro jeito de gastar um núcleo era segurar uma divisão com o mouse parado.
//!
//! O terminal da sessão também não pode deixar nada para trás.
//!
//! E mudar o tamanho da janela, a qualquer hora, não pode quebrar nenhuma tela.
//!
//! Com o gerente a janela tem mais de um programa: nenhum deles pode sobrar, nem parar os outros.
//! E a resposta de um terminal lento, que chega depois do prazo, não vira texto na busca.
//!
//! Só no Linux. Os do Windows estão em `tests/windows.rs`.
#![cfg(unix)]

use std::fs::{self, File};
use std::io::{Read, Write};
use std::os::fd::{AsRawFd, FromRawFd, OwnedFd};
use std::os::unix::fs::PermissionsExt;
use std::os::unix::process::{CommandExt, ExitStatusExt};
use std::path::{Path, PathBuf};
use std::process::{Child, Command};
use std::sync::{Mutex, PoisonError};
use std::time::{Duration, Instant};

const OPEN: &[u8] = b"proj\r";
const F2: &[u8] = b"\x1bOQ";
const ESC: &[u8] = b"\x1b";
const HALF_KEY: &[u8] = b"\x1b[";
const F3: &[u8] = b"\x1bOR";
const F4: &[u8] = b"\x1bOS";
const F5: &[u8] = b"\x1b[15~";
const F6: &[u8] = b"\x1b[17~";
const F7: &[u8] = b"\x1b[18~";
const F8: &[u8] = b"\x1b[19~";
const CTRL_D: &[u8] = b"\x04";
const SHIFT_F3: &[u8] = b"\x1b[1;2R";
const SHIFT_F5: &[u8] = b"\x1b[15;2~";
const DOWN: &[u8] = b"\x1b[B";
const UP: &[u8] = b"\x1b[A";
const ENTER: &[u8] = b"\r";

/// Um teste de cada vez abre o terminal e o processo. Senão outro processo, criado no meio, herda uma
/// cópia do terminal, e ele não fecha de verdade quando o teste fecha.
static OPENING: Mutex<()> = Mutex::new(());

fn readable(tty: &File, ms: i32) -> bool {
    let mut fd = libc::pollfd { fd: tty.as_raw_fd(), events: libc::POLLIN, revents: 0 };
    // SAFETY: `fd` é local.
    unsafe { libc::poll(&mut fd, 1, ms) > 0 }
}

/// Espera o devtator desenhar e parar.
fn settle(tty: &mut File) {
    let mut buf = [0; 1 << 16];
    let mut ms = 3000;
    while readable(tty, ms) && tty.read(&mut buf).is_ok() {
        ms = 200;
    }
}

/// Um Claude de mentira: grava o estado e a conversa como o de verdade, diz qual conversa abriu e repete o
/// que recebe.
const CLAUDE: &str = r#"#!/bin/sh
[ -e "$CLAUDE_CONFIG_DIR/teimoso" ] && trap '' TERM
[ -e "$CLAUDE_CONFIG_DIR/surdo" ] && trap '' TERM HUP
how=começou
while [ $# -gt 0 ]; do
  case $1 in
    --session-id) id=$2 ;;
    --resume) id=$2 how=continuou ;;
    --name) name=$2 ;;
  esac
  shift
done
id=${id:-00000000-0000-4000-8000-$(printf %012d $$)}
name=${name:-conversa de ${PWD##*/}}
began=$(cut -d' ' -f22 /proc/$$/stat)
mkdir -p "$CLAUDE_CONFIG_DIR/sessions" "$CLAUDE_CONFIG_DIR/projects/x"
echo '{}' > "$CLAUDE_CONFIG_DIR/projects/x/$id.jsonl"
now=$(date +%s)000
echo "{\"sessionId\":\"$id\",\"cwd\":\"$PWD\",\"procStart\":\"$began\",\"name\":\"$name\",\"status\":\"idle\",\"statusUpdatedAt\":$now}" \
  > "$CLAUDE_CONFIG_DIR/sessions/$$.json"
echo "$how $id"
[ -e "$CLAUDE_CONFIG_DIR/surdo" ] && exec sleep 30
exec cat
"#;

/// Um Neovim de mentira: diz onde abriu e repete o que recebe.
const NVIM: &str = r#"#!/bin/sh
echo $$ > "$XDG_CONFIG_HOME/nvim.pid"
echo "EDITOR em ${PWD##*/}"
exec cat
"#;

/// Uma pasta com a configuração, um projeto, o Neovim e o Claude de mentira, que só aparece se for o `harness`.
fn prepare(name: &str, harness: &str) -> PathBuf {
    let tmp = std::env::temp_dir().join(format!("devtator-fecha-{name}-{}", std::process::id()));
    for dir in ["base/proj", "devtator", "bin", "claude"] {
        fs::create_dir_all(tmp.join(dir)).unwrap();
    }
    let config = format!("base_dir = \"{}\"\nharness = \"{harness}\"\neditor = true\n", tmp.join("base").display());
    fs::write(tmp.join("devtator/config.toml"), config).unwrap();
    // a configuração da pessoa: com ela, só o Neovim precisa existir
    fs::create_dir(tmp.join("nvim")).unwrap();
    fs::write(tmp.join("nvim/init.lua"), "").unwrap();
    for (name, text) in [("bin/claude", CLAUDE), ("bin/nvim", NVIM)] {
        fs::write(tmp.join(name), text).unwrap();
        fs::set_permissions(tmp.join(name), fs::Permissions::from_mode(0o755)).unwrap();
    }
    tmp
}

/// Abre o devtator num terminal novo e manda as teclas.
fn open(name: &str, keys: &[&[u8]], sighup: bool) -> (File, Child, PathBuf) {
    let tmp = prepare(name, "cat");
    let (tty, child) = start(&tmp, keys, sighup);
    (tty, child, tmp)
}

fn start(tmp: &Path, keys: &[&[u8]], sighup: bool) -> (File, Child) {
    let (mut tty, mut child) = spawn(tmp, sighup);
    settle(&mut tty);
    for key in keys {
        tty.write_all(key).unwrap();
        if *key != HALF_KEY {
            settle(&mut tty);
        }
    }
    std::thread::sleep(Duration::from_millis(50));
    assert!(child.try_wait().unwrap().is_none(), "{}: saiu antes da hora", tmp.display());
    (tty, child)
}

fn spawn(tmp: &Path, sighup: bool) -> (File, Child) {
    spawn_with(tmp, &[], sighup)
}

fn spawn_with(tmp: &Path, args: &[&str], sighup: bool) -> (File, Child) {
    let opening = OPENING.lock().unwrap_or_else(PoisonError::into_inner);
    let (mut master, mut slave) = (0, 0);
    let size = libc::winsize { ws_row: 40, ws_col: 140, ws_xpixel: 0, ws_ypixel: 0 };
    // SAFETY: os ponteiros são de variáveis locais e os fds devolvidos são só nossos.
    let (tty, slave) = unsafe {
        assert_eq!(libc::openpty(&mut master, &mut slave, std::ptr::null_mut(), std::ptr::null(), &size), 0);
        libc::fcntl(master, libc::F_SETFD, libc::FD_CLOEXEC);
        (File::from_raw_fd(master), OwnedFd::from_raw_fd(slave))
    };
    let mut command = Command::new(env!("CARGO_BIN_EXE_devtator"));
    command.args(args).env("XDG_CONFIG_HOME", tmp).env("XDG_DATA_HOME", tmp.join("data")).env("SHELL", "/bin/sh").env("TERM", "xterm-256color").current_dir(tmp);
    let path = std::env::var("PATH").unwrap();
    command.env("PATH", format!("{}:{path}", tmp.join("bin").display())).env("CLAUDE_CONFIG_DIR", tmp.join("claude"));
    // sem tela gráfica, copiar vai para o terminal de teste, e não para a sua área de transferência
    command.env_remove("DISPLAY").env_remove("WAYLAND_DISPLAY");
    command.stdin(slave.try_clone().unwrap()).stdout(slave.try_clone().unwrap()).stderr(slave);
    // SAFETY: só chamadas permitidas entre o fork e o exec.
    unsafe {
        command.pre_exec(move || {
            libc::setsid();
            libc::ioctl(0, libc::TIOCSCTTY, 0);
            if !sighup {
                libc::signal(libc::SIGHUP, libc::SIG_IGN);
            }
            Ok(())
        });
    }
    let child = command.spawn().unwrap();
    drop(opening);
    drop(command); // solta a nossa ponta do terminal
    (tty, child)
}

/// Fecha o terminal e confere que o devtator encerrou.
fn closes(name: &str, keys: &[&[u8]], sighup: bool) {
    let (tty, child, tmp) = open(name, keys, sighup);
    drop(tty);
    ends(name, child);
    fs::remove_dir_all(&tmp).unwrap();
}

/// O devtator sai sozinho e sem quebrar.
fn ends(name: &str, mut child: Child) {
    let start = Instant::now();
    while child.try_wait().unwrap().is_none() {
        if start.elapsed() > Duration::from_secs(5) {
            child.kill().unwrap();
            child.wait().unwrap();
            panic!("{name}: continuou rodando com o terminal fechado");
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    // 6 é o abort: ele quebrou em vez de sair, e o sistema grava um relatório de falha
    assert_ne!(child.wait().unwrap().signal(), Some(libc::SIGABRT), "{name}: quebrou ao sair");
}

/// Tempo de processador gasto até agora, em centésimos de segundo.
fn ticks(child: &Child) -> u64 {
    let stat = fs::read_to_string(format!("/proc/{}/stat", child.id())).unwrap();
    let fields: Vec<&str> = stat.rsplit(')').next().unwrap().split_whitespace().collect();
    fields[11].parse::<u64>().unwrap() + fields[12].parse::<u64>().unwrap()
}

/// O botão do mouse fica apertado na divisão, sem arrastar. No segundo caso, o menu abre no meio.
#[test]
fn divisao_segurada_nao_gasta_processador() {
    const PRESS: &[u8] = b"\x1b[<0;71;20M"; // metade das 140 colunas
    const DRAG: &[u8] = b"\x1b[<32;61;20M";
    const BAR: &[u8] = b"\x1b[<0;100;21M"; // metade das 39 linhas embaixo do header
    const BAR_DRAG: &[u8] = b"\x1b[<32;100;30M";
    let cases = [
        ("divisao", &[OPEN, F3, PRESS][..]),
        ("divisao-arrastada", &[OPEN, F3, PRESS, DRAG]),
        ("divisao-menu", &[OPEN, F3, PRESS, F2]),
        ("barra", &[OPEN, F3, F4, BAR]),
        ("barra-arrastada", &[OPEN, F3, F4, BAR, BAR_DRAG]),
        ("terminal-escondido", &[OPEN, F4, b"sleep 60\r", F4]),
        ("selecao-segurada", &[OPEN, F4, b"seq 99\r", b"\x1b[<0;80;9M", b"\x1b[<32;90;4M"]),
        // o shell acaba no meio da seleção
        ("selecao-sem-shell", &[OPEN, F4, b"sleep 1; exit\r", b"\x1b[<0;80;9M", b"\x1b[<32;90;4M"]),
        ("divisao-de-terminais", &[OPEN, F4, F6, ENTER, b"\x1b[<0;106;9M", b"\x1b[<32;99;9M"]),
        ("caminho-do-diff", &[OPEN, F3, b"\x1b[1;2R"]),
        ("editor", &[OPEN, F8]),
        ("editor-escondido", &[OPEN, F8, F8]),
        ("editor-fechado", &[OPEN, F8, CTRL_D]),
        ("editor-sem-harness", &[OPEN, F8, F8, CTRL_D]),
        ("terminal-surdo", &[OPEN, F4, b"exec sleep 60 <&- >&- 2>&-\r"]),
    ];
    let run = |name: &str, keys: &[&[u8]]| {
        let (tty, mut child, tmp) = open(name, keys, true);
        let before = ticks(&child);
        std::thread::sleep(Duration::from_millis(500));
        let spent = ticks(&child) - before;
        drop(tty);
        child.wait().unwrap();
        fs::remove_dir_all(&tmp).unwrap();
        assert!(spent < 15, "{name}: gastou {spent} de 50 centésimos parado");
    };
    std::thread::scope(|s| {
        let all: Vec<_> = cases.iter().map(|(name, keys)| s.spawn(|| run(name, keys))).collect();
        assert_eq!(all.into_iter().filter_map(|t| t.join().err()).count(), 0, "gastaram processador");
    });
}

/// O terminal fecha com o devtator ainda abrindo, em vários momentos.
#[test]
fn enquanto_abre() {
    let tmp = prepare("abrindo", "cat");
    for ms in (0..160).step_by(8) {
        let (tty, child) = spawn(&tmp, false);
        std::thread::sleep(Duration::from_millis(ms));
        drop(tty);
        ends(&format!("aos {ms} ms"), child);
    }
    fs::remove_dir_all(&tmp).unwrap();
}

#[test]
fn na_busca() {
    closes("busca", &[], true);
    closes("busca-sem-sighup", &[], false);
    closes("busca-menu", &[ESC], false);
}

#[test]
fn na_sessao() {
    closes("sessao", &[OPEN], true);
    closes("sessao-sem-sighup", &[OPEN], false);
}

#[test]
fn na_sessao_com_o_menu() {
    closes("menu", &[OPEN, F2], true);
    closes("menu-sem-sighup", &[OPEN, F2], false);
}

/// Nada pisca nas opções. Na sessão, quem acorda o devtator é só o fechamento.
#[test]
fn nas_opcoes() {
    closes("options", &[ESC, ENTER], true);
    closes("options-sem-sighup", &[ESC, ENTER], false);
    closes("sessao-options", &[OPEN, F2, ENTER], true);
    closes("sessao-options-sem-sighup", &[OPEN, F2, ENTER], false);
}

#[test]
fn no_meio_de_uma_tecla() {
    closes("meia-tecla", &[OPEN, F2, HALF_KEY], true);
}

/// Os processos filhos do devtator que ainda não foram recolhidos.
fn children(child: &Child) -> usize {
    let pid = child.id();
    fs::read_to_string(format!("/proc/{pid}/task/{pid}/children")).unwrap().split_whitespace().count()
}

#[test]
fn com_o_terminal_aberto() {
    closes("terminal", &[OPEN, F4], true);
    closes("terminal-sem-sighup", &[OPEN, F4, b"sleep 60\r"], false);
}

/// O que roda no terminal da sessão acaba junto com a janela.
#[test]
fn fechar_nao_deixa_nada_rodando() {
    let (tty, mut child, tmp) = open("orfao", &[OPEN, F4, b"echo $$ > pid; exec sleep 60\r"], true);
    let pid = fs::read_to_string(tmp.join("base/proj/pid")).unwrap();
    let alive = || PathBuf::from(format!("/proc/{}", pid.trim())).exists();
    assert!(alive());
    drop(tty);
    child.wait().unwrap();
    let start = Instant::now();
    while alive() && start.elapsed() < Duration::from_secs(5) {
        std::thread::sleep(Duration::from_millis(10));
    }
    assert!(!alive(), "o sleep continuou rodando");
    fs::remove_dir_all(&tmp).unwrap();
}

/// Cada `exit` fecha o shell, e o próximo F4 abre outro.
#[test]
fn exit_recolhe_o_shell() {
    let (tty, mut child, tmp) = open("exit", &[OPEN, F4, b"exit\r", F4, b"exit\r"], true);
    assert_eq!(children(&child), 1); // só o harness
    drop(tty);
    child.wait().unwrap();
    fs::remove_dir_all(&tmp).unwrap();
}

/// Um terminal de mentira: mostra o que quem usa veria.
struct Seen {
    tty: File,
    screen: vt100::Parser,
    last: Vec<u8>,
}

impl Seen {
    fn new(tty: File) -> Self {
        let mut seen = Self { tty, screen: vt100::Parser::default(), last: Vec::new() };
        // muda duas vezes, para o devtator desenhar a tela inteira
        seen.resize((41, 140));
        seen.text();
        seen.resize((40, 140));
        seen
    }

    /// Manda uma tecla e espera a tela mostrar isto.
    fn press(&mut self, key: &[u8], want: &str) -> String {
        self.press_until(key, want, |text| text.contains(want))
    }

    fn press_until(&mut self, key: &[u8], want: &str, done: impl Fn(&str) -> bool) -> String {
        self.tty.write_all(key).unwrap();
        let start = Instant::now();
        loop {
            let text = self.text();
            if done(&text) {
                return text;
            }
            assert!(start.elapsed() < Duration::from_secs(8), "não apareceu `{want}`:\n{text}");
        }
    }

    /// O clique no começo de `what`, para mandar ao terminal.
    fn click_on(&mut self, what: &str) -> Vec<u8> {
        let text = self.text();
        let (y, line) = text.lines().enumerate().find(|(_, line)| line.contains(what)).unwrap();
        let x = line[..line.find(what).unwrap()].chars().count();
        let at = format!("{};{}", x + 1, y + 1);
        format!("\x1b[<0;{at}M\x1b[<0;{at}m").into_bytes()
    }

    /// Abre o menu e escolhe sair, sem confirmar. Espera a escolha aparecer: se duas teclas chegam juntas e a
    /// máquina está ocupada, o crossterm só entrega a segunda quando vier outra.
    fn choose_quit(&mut self) {
        let row = |text: &str| text.lines().position(|line| line.contains('›'));
        let first = row(&self.press(F2, "enter abrir"));
        self.press_until(UP, "a escolha em sair", |text| row(text) > first);
    }

    /// Espera o devtator sair, lendo a tela como um terminal de verdade: sem isso o último quadro pode encher a
    /// fila, e ele não termina de escrever.
    fn wait_exit(&mut self, child: &mut Child) -> Option<i32> {
        let start = Instant::now();
        while child.try_wait().unwrap().is_none() {
            assert!(start.elapsed() < Duration::from_secs(8), "não saiu");
            self.drain();
            std::thread::sleep(Duration::from_millis(10));
        }
        child.wait().unwrap().code()
    }

    /// Lê o que já chegou, sem esperar.
    fn drain(&mut self) {
        let mut buf = [0; 1 << 16];
        while readable(&self.tty, 0) {
            match self.tty.read(&mut buf) {
                Ok(n) if n > 0 => {
                    self.screen.process(&buf[..n]);
                    self.last = buf[n.saturating_sub(600)..n].to_vec();
                }
                _ => return,
            }
        }
    }

    fn resize(&mut self, (rows, cols): (u16, u16)) {
        let one = |n| std::num::NonZeroU16::new(n).unwrap_or(std::num::NonZeroU16::MIN);
        self.screen.screen_mut().set_size(one(rows), one(cols));
        let size = libc::winsize { ws_row: rows, ws_col: cols, ws_xpixel: 0, ws_ypixel: 0 };
        // SAFETY: `size` é local e o fd está aberto.
        unsafe { libc::ioctl(self.tty.as_raw_fd(), libc::TIOCSWINSZ, &size) };
    }

    /// O que está na tela depois de parar de mudar. O barulho e o `$` que ele empurrou não contam.
    fn text(&mut self) -> String {
        std::thread::sleep(Duration::from_millis(150));
        self.drain();
        self.screen.screen().contents().replace("barulho", "").replace('$', "").lines().map(|l| l.trim_end().to_string() + "\n").collect()
    }
}

/// O terminal dos testes não responde às perguntas de cor: a tela aparece mesmo assim, e o que chega
/// depois só pode ser o que foi digitado.
#[test]
fn resposta_atrasada_nao_suja_a_busca() {
    let (mut tty, mut child, tmp) = open("atrasada", &[], true);
    tty.write_all(b"p\x1b]11;rgb:ffff/ffff/ffff\x1b\\\x1b]4;1;rgb:c0c0/1c1c/2828\x07\x1b[?62;22cro").unwrap();
    let mut seen = Seen { tty, screen: vt100::Parser::default(), last: Vec::new() };
    seen.resize((30, 100)); // redesenha a tela inteira
    let text = seen.text();
    // só o que foi digitado chega ao campo
    assert!(text.lines().any(|l| l.trim() == "pro█"), "{text}");
    assert!(!text.contains("rgb"), "{text}");
    drop(seen);
    child.wait().unwrap();
    fs::remove_dir_all(&tmp).unwrap();
}

/// Maximizar a janela manda vários tamanhos seguidos, e um deles pode chegar no meio de um quadro.
#[test]
fn mudar_de_tamanho_sem_parar() {
    const SIZES: [(u16, u16); 9] = [(49, 168), (24, 80), (60, 210), (5, 20), (40, 140), (1, 1), (30, 77), (12, 100), (0, 0)];
    const NOISE: &[u8] = b"while sleep .002; do echo barulho; done\r";
    let cases: [(&str, &[&[u8]], &[u8]); 11] = [
        ("janela-busca", &[], b""),
        ("janela-menu", &[ESC], b""),
        ("janela-options", &[ESC, b"\r"], b""),
        ("janela-sessao", &[OPEN], b""),
        ("janela-diff", &[OPEN, F3], b""),
        ("janela-terminal", &[OPEN, F4], NOISE),
        ("janela-diff-terminal", &[OPEN, F3, F4], NOISE),
        ("janela-divisoes", &[OPEN, F3, F4, F6, ENTER, F6, DOWN, ENTER], NOISE),
        ("janela-editor", &[OPEN, F3, F8], b""),
        ("janela-sessao-menu", &[OPEN, F3, F4, F2], b""),
        ("janela-sessao-options", &[OPEN, F3, F4, F2, ENTER], b""),
    ];
    let run = |name: &str, keys: &[&[u8]], noise: &[u8]| {
        let (tty, mut child, tmp) = open(name, keys, true);
        let mut seen = Seen::new(tty);
        // com o computador ocupado, a primeira leitura pode pegar um quadro pela metade
        let (mut before, mut again) = (seen.text(), seen.text());
        while before != again {
            (before, again) = (again, seen.text());
        }
        seen.tty.write_all(noise).unwrap();
        for i in 0..1200_u64 {
            seen.resize(SIZES[(i * 7 % 9) as usize]);
            std::thread::sleep(Duration::from_micros(i * 137 % 1500));
            seen.drain();
            if child.try_wait().unwrap().is_some() {
                panic!("{name}: quebrou na mudança {i}\n{:?}", String::from_utf8_lossy(&seen.last));
            }
        }
        // de volta ao tamanho do começo, a tela é a mesma. Tenta mais de uma vez: tem cursor piscando
        seen.resize((40, 140));
        let same = (0..20).any(|_| seen.text() == before);
        assert!(same, "{name}: a tela ficou diferente\n{before}\n---\n{}", seen.text());
        drop(seen);
        child.wait().unwrap();
        fs::remove_dir_all(&tmp).unwrap();
    };
    std::thread::scope(|s| {
        let all: Vec<_> = cases.iter().map(|(name, keys, noise)| s.spawn(|| run(name, keys, noise))).collect();
        let broken = all.into_iter().filter_map(|t| t.join().err()).count();
        assert_eq!(broken, 0, "telas que quebraram");
    });
}

fn alive(pid: &str) -> bool {
    PathBuf::from(format!("/proc/{pid}")).exists()
}

/// Manda uma tecla e espera a tela parar.
fn press(tty: &mut File, key: &[u8]) {
    tty.write_all(key).unwrap();
    let mut buf = [0; 1 << 16];
    let mut ms = 1000;
    while readable(tty, ms) && tty.read(&mut buf).is_ok() {
        ms = 40;
    }
}

/// Manda isto e devolve tudo o que o devtator escreveu, com os códigos do terminal.
fn answer(tty: &mut File, keys: &[u8]) -> String {
    tty.write_all(keys).unwrap();
    let (mut out, mut buf) = (Vec::new(), [0; 1 << 16]);
    while readable(tty, 300) {
        let n = tty.read(&mut buf).unwrap();
        out.extend_from_slice(&buf[..n]);
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// Esconder e mostrar traz os mesmos, e nenhum sobra depois de fechar.
#[test]
fn quinze_terminais() {
    let (mut tty, mut child, tmp) = open("quinze", &[OPEN, F4], true);
    let shells = || -> Vec<String> {
        let pid = child.id();
        let all = fs::read_to_string(format!("/proc/{pid}/task/{pid}/children")).unwrap();
        all.split_whitespace().skip(1).map(String::from).collect() // o primeiro é o harness
    };
    // 5 colunas, e cada uma em 3. O menu começa no primeiro item que dá para usar: sem área de
    // transferência é dividir ao lado e, quando não cabe mais nenhuma coluna, dividir embaixo
    for _ in 0..4 {
        [F6, ENTER].iter().for_each(|key| press(&mut tty, key));
    }
    for _ in 0..5 {
        [SHIFT_F5, F6, ENTER, F6, ENTER].iter().for_each(|key| press(&mut tty, key));
    }
    let all = shells();
    assert_eq!(all.len(), 15);
    // ampliar, voltar, esconder e mostrar
    [F6, DOWN, ENTER, F6, DOWN, ENTER, F4, F4].iter().for_each(|key| press(&mut tty, key));
    assert_eq!(shells(), all);

    let before = ticks(&child);
    std::thread::sleep(Duration::from_millis(500));
    let spent = ticks(&child) - before;
    assert!(spent < 15, "gastou {spent} de 50 centésimos parado");

    // `exit` fecha só um. Pelo menu, com algo rodando, só no segundo Enter
    press(&mut tty, b"exit\r");
    std::thread::sleep(Duration::from_millis(300));
    assert_eq!(shells().len(), 14);
    press(&mut tty, b"sleep 60\r");
    std::thread::sleep(Duration::from_millis(300));
    [F6, UP, ENTER].iter().for_each(|key| press(&mut tty, key));
    std::thread::sleep(Duration::from_millis(300));
    assert_eq!(shells().len(), 14);
    press(&mut tty, ENTER);
    std::thread::sleep(Duration::from_millis(600));
    let left = shells();
    assert_eq!(left.len(), 13);

    drop(tty);
    child.wait().unwrap();
    let start = Instant::now();
    while left.iter().any(|pid| alive(pid)) && start.elapsed() < Duration::from_secs(5) {
        std::thread::sleep(Duration::from_millis(10));
    }
    assert!(!left.iter().any(|pid| alive(pid)), "um shell continuou rodando");
    fs::remove_dir_all(&tmp).unwrap();
}

/// O novo terminal abre na pasta do que foi dividido, e soltar o mouse copia.
#[test]
fn divide_na_mesma_pasta_e_copia() {
    let keys = [OPEN, F4, b"mkdir -p sub && cd sub\r", F6, ENTER, b"pwd > ../aqui; clear; echo sudo apt\r"];
    let (mut tty, mut child, tmp) = open("copia", &keys, true);
    assert!(fs::read_to_string(tmp.join("base/proj/aqui")).unwrap().trim().ends_with("base/proj/sub"));
    // o lado começa na coluna 72, e o segundo terminal na metade dele
    let mut send = |key: &[u8]| answer(&mut tty, key);
    let x = 72 + 34 + 1 + 1;
    send(format!("\x1b[<0;{x};2M").as_bytes());
    send(format!("\x1b[<32;{};2M", x + 7).as_bytes());
    let out = send(format!("\x1b[<0;{};2m", x + 7).as_bytes());
    assert!(out.contains("\x1b]52;c;c3VkbyBhcHQ=\x07"), "não copiou `sudo apt`: {out:?}");
    drop(tty);
    child.wait().unwrap();
    fs::remove_dir_all(&tmp).unwrap();
}

// ---- o gerente ----

fn wait_exit(child: &mut Child) -> Option<i32> {
    let start = Instant::now();
    while child.try_wait().unwrap().is_none() {
        assert!(start.elapsed() < Duration::from_secs(8), "não saiu");
        std::thread::sleep(Duration::from_millis(10));
    }
    child.wait().unwrap().code()
}

/// F7 vai e volta, e cada um continua com o seu programa e o que foi digitado nele.
#[test]
fn projeto_e_gerente_na_mesma_janela() {
    let tmp = prepare("gerente", "claude");
    let (tty, mut child) = start(&tmp, &[OPEN], true);
    let mut seen = Seen::new(tty);
    let project = seen.press(b"no projeto\r", "no projeto");
    assert!(project.starts_with(" editor F8   proj ×   + ") && project.contains(" gerente F7 "), "{project}");

    let manager = seen.press(F7, "1 parada");
    let head = manager.lines().next().unwrap();
    assert!(head.starts_with(" editor F8   gerente   proj   + ") && head.contains("gerente F7") && head.contains("sessões F3"), "{manager}");
    assert!(manager.contains("■ conversa de proj") && !manager.contains("no projeto"), "{manager}");
    seen.press(b"no gerente\r", "no gerente");
    let project = seen.press(F7, "no projeto");
    assert!(project.contains("gerente F7") && !project.contains("no gerente"), "{project}");
    assert_eq!(children(&child), 2);

    // pela lista: escolhe, vê os detalhes e vai até ela
    seen.press(F7, "f5 escolhe");
    seen.press(F5, "aberta nesta janela");
    let log = seen.press(SHIFT_F3, "nenhuma mensagem ainda");
    assert!(!log.contains("conversa de proj"), "{log}");
    seen.press(SHIFT_F3, "1 parada");
    seen.press(DOWN, "enter vai até ela");
    seen.press(ENTER, "no projeto");

    // parado, com os dois abertos
    let before = ticks(&child);
    std::thread::sleep(Duration::from_secs(2));
    let spent = ticks(&child) - before;
    assert!(spent < 20, "gastou {spent} de 200 centésimos parado");

    // fechar um deixa o outro, e sair com os dois abertos pergunta antes
    seen.press(b"\x04", "no gerente");
    assert_eq!(children(&child), 1);
    seen.choose_quit();
    seen.tty.write_all(ENTER).unwrap();
    assert_eq!(seen.wait_exit(&mut child), Some(0));
    fs::remove_dir_all(&tmp).unwrap();
}

#[test]
fn sair_com_mais_de_uma_sessao_pergunta() {
    let tmp = prepare("sair", "claude");
    let (tty, mut child) = start(&tmp, &[OPEN, F7], true);
    let mut seen = Seen::new(tty);
    seen.press(b"", "1 parada");
    seen.choose_quit();
    seen.press(ENTER, "! enter de novo fecha as 2 sessões");
    seen.press(ENTER, "");
    assert_eq!(seen.wait_exit(&mut child), Some(0));
    fs::remove_dir_all(&tmp).unwrap();
}

/// A mesma pasta não tem dois gerentes: a conversa vem para onde foi pedida, e lá ela fecha.
#[test]
fn gerente_vem_de_outro_terminal() {
    let tmp = prepare("traz", "claude");
    let (tty, mut first) = start(&tmp, &[], true);
    let mut there = Seen::new(tty);
    let began = there.press(F7, "começou ");
    let id = began.split("começou ").nth(1).unwrap()[..36].to_string();

    // da busca
    let (tty, mut second) = start(&tmp, &[], true);
    let mut here = Seen::new(tty);
    here.press(b"", "gerente  aberto em outro terminal");
    here.press(F7, &format!("continuou {id}"));
    assert_eq!(wait_exit(&mut first), Some(0));
    there.drain();
    assert!(there.text().contains("o gerente foi para outro terminal"));

    // de dentro de um projeto, que continua aberto
    let (tty, mut third) = start(&tmp, &[OPEN], true);
    let mut project = Seen::new(tty);
    // o aviso quebra a linha conforme o tamanho do caminho, que leva o número do processo
    // por isso o texto procurado é só o fim dele
    project.press(F7, "aberto em outro terminal.");
    project.press(ESC, "terminal F4");
    assert!(second.try_wait().unwrap().is_none()); // desistiu: ele continua lá
    project.press(F7, "enter traz a conversa para cá");
    project.press(ENTER, &format!("continuou {id}"));
    assert_eq!(wait_exit(&mut second), Some(0));
    assert_eq!(children(&third), 2);

    // a janela que morre de repente não segura a pasta
    third.kill().unwrap();
    third.wait().unwrap();
    let (tty, mut last) = start(&tmp, &[], true);
    let mut after = Seen::new(tty);
    after.press(F7, "começou ");
    drop(after);
    wait_exit(&mut last);
    fs::remove_dir_all(&tmp).unwrap();
}

fn signal(child: &Child, signal: i32) {
    // SAFETY: só manda um sinal a um processo que é nosso.
    unsafe { libc::kill(child.id() as i32, signal) };
}

/// O gerente que ninguém mais quer trazer continua onde está.
#[test]
fn desistir_de_trazer_o_gerente() {
    let tmp = prepare("desiste", "claude");
    let (tty, mut second) = start(&tmp, &[], true);
    let mut here = Seen::new(tty);
    here.press(b"", "gerente  acompanha as sessões");
    let (tty, mut first) = start(&tmp, &[F7], true);
    let mut there = Seen::new(tty);
    there.press(b"", "começou ");
    signal(&first, libc::SIGSTOP); // a janela de lá não responde

    // ele abriu lá depois desta busca, e a linha ainda não dizia: o primeiro F7 só avisa
    here.press(F7, "o gerente está aberto em outro terminal. F7 de novo traz para cá");
    // um clique numa pasta não abre outra coisa enquanto ele vem
    here.press(F7, "trazendo para cá...");
    let click = here.click_on("proj");
    here.press(&click, "trazendo para cá...");
    here.press(ESC, "gerente  aberto em outro terminal");
    // com texto a linha dele some, e o primeiro F7 só avisa
    here.press(b"proj", "proj█");
    here.press(F7, "F7 de novo traz para cá");
    let text = here.press(F7, "trazendo o gerente para cá...");
    assert!(text.contains("esc desiste") && !text.contains("entra") && !text.contains("limpa"), "{text}");
    let text = here.press(ESC, "esc limpa");
    assert!(text.contains("proj█") && !text.contains("outro terminal"), "{text}");
    // num projeto, só o Esc desiste
    here.press(ENTER, "terminal F4");
    here.press(F7, "enter traz a conversa para cá");
    here.press(ENTER, "Trazendo o gerente para cá...");
    here.press(ENTER, "Trazendo o gerente para cá...");
    here.press(b"\x1b[<0;9;9M\x1b[<0;9;9m", "Trazendo o gerente para cá...");
    here.press_until(ESC, "sem o aviso", |text| !text.contains("Trazendo"));

    signal(&first, libc::SIGCONT);
    std::thread::sleep(Duration::from_millis(1500));
    assert!(first.try_wait().unwrap().is_none(), "ele fechou lá");
    assert_eq!(children(&second), 1);
    drop((there, here));
    wait_exit(&mut first);
    wait_exit(&mut second);
    fs::remove_dir_all(&tmp).unwrap();
}

/// A janela de lá já está fechando ele. Quem desiste agora deixaria o gerente fechado nas duas.
#[test]
fn desistir_tarde_traz_do_mesmo_jeito() {
    let tmp = prepare("tarde", "claude");
    fs::write(tmp.join("claude/teimoso"), "").unwrap(); // o Claude demora a fechar
    let (tty, mut first) = start(&tmp, &[F7], true);
    let mut there = Seen::new(tty);
    let id = there.press(b"", "começou ").split("começou ").nth(1).unwrap()[..36].to_string();
    let late = Duration::from_millis(1500);

    let (tty, mut second) = start(&tmp, &[], true);
    let mut here = Seen::new(tty);
    here.press(F7, "trazendo para cá...");
    std::thread::sleep(late);
    here.press(ESC, "trazendo para cá...");
    here.press(b"", &format!("continuou {id}"));

    let (tty, mut third) = start(&tmp, &[OPEN], true);
    let mut project = Seen::new(tty);
    project.press(F7, "enter traz a conversa para cá");
    project.press(ENTER, "Trazendo o gerente para cá...");
    std::thread::sleep(late);
    project.press(ESC, "Trazendo o gerente para cá...");
    project.press(b"", &format!("continuou {id}"));
    drop((there, here, project));
    for child in [&mut first, &mut second, &mut third] {
        wait_exit(child);
    }
    fs::remove_dir_all(&tmp).unwrap();
}

/// A pasta com os arquivos do único gerente aberto.
fn desk(tmp: &Path) -> PathBuf {
    let dir = tmp.join("devtator/gerente/abertos");
    fs::read_dir(dir).unwrap().next().unwrap().unwrap().path()
}

/// Pede para abrir uma sessão em `dir`, como a ferramenta do gerente.
fn ask_to_open(tmp: &Path, dir: &str) {
    let ask = format!(r#"{{"number":1,"dir":"{}","text":"arruma o frete"}}"#, tmp.join(dir).display());
    fs::write(desk(tmp).join("abrir.json"), ask).unwrap();
}

/// O comando da pessoa já escolhe a conversa, então a sessão pedida não pode usar ele inteiro. A conta, sim.
#[test]
fn sessao_pedida_abre_na_mesma_conta() {
    let tmp = prepare("conta", "claude");
    let other = tmp.join("conta2");
    let config = fs::read_to_string(tmp.join("devtator/config.toml")).unwrap();
    let harness = format!("CLAUDE_CONFIG_DIR={} claude --continue", other.display());
    fs::write(tmp.join("devtator/config.toml"), config.replace("\"claude\"", &format!("\"{harness}\""))).unwrap();
    let (tty, mut child) = start(&tmp, &[F7], true);
    let mut seen = Seen::new(tty);
    seen.press(b"", "começou ");
    ask_to_open(&tmp, "base/proj");
    let manager = seen.press(b"", "conversa de proj");
    assert!(manager.starts_with(" editor F8   gerente   proj   + "), "ela vira uma aba: {manager}");
    assert_eq!(fs::read_dir(other.join("sessions")).unwrap().count(), 2);
    assert!(!tmp.join("claude/sessions").exists());
    drop(seen);
    wait_exit(&mut child);
    fs::remove_dir_all(&tmp).unwrap();
}

/// O gerente está vindo de outro terminal, e uma sessão desta janela quebra: os dois avisos aparecem.
#[test]
fn quebra_enquanto_o_gerente_vem() {
    let tmp = prepare("quebra", "claude");
    let (tty, mut child) = start(&tmp, &[OPEN, F7], true);
    let mut seen = Seen::new(tty);
    let id = seen.press(b"", "começou ").split("começou ").nth(1).unwrap()[..36].to_string();
    ask_to_open(&tmp, "base/proj");
    seen.press(b"", "2 paradas");
    assert_eq!(children(&child), 3);
    let (tty, mut other) = start(&tmp, &[F7], true);
    let mut there = Seen::new(tty);
    there.press(b"", &format!("continuou {id}"));
    seen.press(b"", "terminal F4");
    assert_eq!(children(&child), 2);

    signal(&other, libc::SIGSTOP);
    seen.press(F7, "enter traz a conversa para cá");
    seen.press(ENTER, "Trazendo o gerente para cá...");
    let pid = child.id();
    let all = fs::read_to_string(format!("/proc/{pid}/task/{pid}/children")).unwrap();
    let harness = all.split_whitespace().next().unwrap().parse().unwrap();
    // SAFETY: só manda um sinal a um processo que é nosso.
    unsafe { libc::kill(harness, libc::SIGKILL) };
    let text = seen.press(b"", "fechou com erro");
    assert!(text.contains("Trazendo o gerente para cá...") && text.contains("esc desiste"), "{text}");
    signal(&other, libc::SIGCONT);
    let text = seen.press(b"", &format!("continuou {id}"));
    assert!(!text.contains("Trazendo"), "{text}");
    drop((seen, there));
    wait_exit(&mut child);
    wait_exit(&mut other);
    fs::remove_dir_all(&tmp).unwrap();
}

/// O pedido que chega com a janela fechando não pode deixar ela aberta.
#[test]
fn nada_abre_durante_a_saida() {
    let tmp = prepare("saindo", "claude");
    fs::write(tmp.join("claude/teimoso"), "").unwrap(); // demora a fechar
    let (tty, mut child) = start(&tmp, &[F7], true);
    let mut seen = Seen::new(tty);
    seen.press(b"", "começou ");
    seen.choose_quit();
    seen.tty.write_all(ENTER).unwrap();
    std::thread::sleep(Duration::from_millis(100));
    ask_to_open(&tmp, "base/proj");
    assert_eq!(seen.wait_exit(&mut child), Some(0));
    fs::remove_dir_all(&tmp).unwrap();
}

/// O segundo clique já leva ao projeto. Ele não vale de novo para o diff que aparece debaixo do mouse.
#[test]
fn duplo_clique_na_lista() {
    let tmp = prepare("clique", "claude");
    let proj = tmp.join("base/proj");
    assert!(Command::new("git").args(["init", "-q"]).current_dir(&proj).status().unwrap().success());
    fs::write(proj.join("a.txt"), format!("{}\n", "palavra".repeat(16)).repeat(50)).unwrap();
    let (tty, mut child) = start(&tmp, &[OPEN], true);
    let mut seen = Seen::new(tty);
    seen.press(F3, "palavra");
    seen.press(F7, "conversa de proj");
    // outra pasta em cima, para a linha dele ficar na altura do texto do diff
    fs::create_dir(tmp.join("base/api")).unwrap();
    ask_to_open(&tmp, "base/api");
    seen.press(b"", "conversa de api");
    let click = seen.click_on("conversa de proj");
    let out = answer(&mut seen.tty, &[&click[..], &click].concat());
    assert!(out.contains("palavra") && !out.contains("\x1b]52;"), "{out:?}");
    drop(seen);
    wait_exit(&mut child);
    fs::remove_dir_all(&tmp).unwrap();
}

/// Fechar o terminal fecha o gerente e o projeto, e nada fica rodando.
#[test]
fn fechar_com_o_gerente_aberto() {
    let tmp = prepare("fecha-gerente", "claude");
    let (tty, mut child) = start(&tmp, &[OPEN, F7], true);
    let pid = child.id();
    let all = fs::read_to_string(format!("/proc/{pid}/task/{pid}/children")).unwrap();
    let all: Vec<_> = all.split_whitespace().collect();
    assert_eq!(all.len(), 2);
    drop(tty);
    wait_exit(&mut child);
    let start = Instant::now();
    while all.iter().any(|pid| alive(pid)) {
        assert!(start.elapsed() < Duration::from_secs(5), "uma sessão continuou rodando");
        std::thread::sleep(Duration::from_millis(10));
    }
    fs::remove_dir_all(&tmp).unwrap();
}

// ---- as abas ----

/// Cada aba tem o seu programa, os seus terminais e o seu diff, e continua trabalhando fora da vista.
#[test]
fn cada_aba_com_o_que_e_dela() {
    let tmp = prepare("abas", "claude");
    for dir in ["api", "site"] {
        fs::create_dir(tmp.join("base").join(dir)).unwrap();
    }
    let (tty, mut child) = start(&tmp, &[OPEN], true);
    let mut seen = Seen::new(tty);
    seen.press(b"no projeto\r", "no projeto");
    seen.press(F4, "terminal F4");
    // continua contando enquanto a outra aba está à vista
    let count = b"i=0; while :; do i=$((i+1)); echo $i > conta; sleep 0.05; done\r";
    seen.press(count, "conta");

    // o + abre a busca, e Esc desiste
    let plus = seen.click_on("+ ");
    let search = seen.press(&plus, "digite para buscar");
    assert!(search.contains("esc cancela") && !search.contains("gerente") && !search.contains("no projeto"), "{search}");
    seen.press(ESC, "no projeto");
    assert_eq!(children(&child), 2);

    seen.press(&plus, "digite para buscar");
    let api = seen.press(b"api\r", " proj   api ×   + ");
    assert!(!api.contains("no projeto"), "{api}");
    let read = || fs::read_to_string(tmp.join("base/proj/conta")).unwrap().trim().parse::<u32>().unwrap_or(0);
    let before = read();
    seen.press(b"na api\r", "na api");
    seen.press(F3, "diff F3");
    assert!(read() > before, "a outra aba parou");

    // a ordem não muda, e o que é de uma não aparece na outra
    let click = seen.click_on("proj ");
    let project = seen.press(&click, "no projeto");
    assert!(project.starts_with(" editor F8   proj ×   api   + ") && project.contains("conta") && !project.contains("na api"), "{project}");
    let plus = seen.click_on("+ ");
    seen.press(&plus, "digite para buscar");
    seen.press(b"site\r", " proj   api   site ×   + ");
    let click = seen.click_on("api ");
    let api = seen.press(&click, "na api");
    assert!(api.starts_with(" editor F8   proj   api ×   site   + "), "{api}");

    // do gerente, a lista leva até a aba. E elas continuam em cima, nenhuma à vista
    let manager = seen.press(F7, "3 paradas");
    assert!(manager.starts_with(" editor F8   gerente   proj   api   site   + "), "{manager}");
    let line = seen.click_on("conversa de proj");
    seen.press(&line, "aberta nesta janela");
    seen.press(ENTER, "no projeto");

    // uma janela menor mostra menos, e nada quebra
    for cols in [90, 70, 50, 36, 20, 5, 1, 140] {
        seen.resize((40, cols));
        seen.text();
    }
    seen.press(b"", " gerente   proj ×   api   site   + ");
    // a aba do gerente também leva até ele
    let click = seen.click_on("gerente ");
    seen.press(&click, "3 paradas");
    drop(seen);
    wait_exit(&mut child);
    fs::remove_dir_all(&tmp).unwrap();
}

/// Fechar uma aba e logo depois o devtator: um harness que ignora o pedido não fica rodando.
#[test]
fn fechar_a_aba_e_logo_sair() {
    let tmp = prepare("fecha-e-sai", "claude");
    fs::create_dir(tmp.join("base/api")).unwrap();
    let (tty, mut child) = start(&tmp, &[OPEN], true);
    let mut seen = Seen::new(tty);
    let plus = seen.click_on("+ ");
    fs::write(tmp.join("claude/surdo"), "").unwrap();
    seen.press(&plus, "digite para buscar");
    seen.press(b"api\r", " proj   api ×   + ");
    let began = |pid: &str| fs::read_to_string(format!("/proc/{pid}/environ")).is_ok_and(|env| env.contains(&*tmp.to_string_lossy()));
    let alive = || {
        let all = fs::read_dir("/proc").unwrap().flatten().map(|entry| entry.file_name().into_string().unwrap_or_default());
        all.filter(|pid| pid.starts_with(|c: char| c.is_ascii_digit()) && began(pid)).count()
    };
    assert!(alive() >= 3);
    for ready in [" proj ×   + ", ""] {
        let close = seen.click_on("×");
        seen.press(&close, "Fechar ");
        match ready {
            "" => seen.tty.write_all(ENTER).unwrap(),
            ready => drop(seen.press(ENTER, ready)),
        }
    }
    assert_eq!(seen.wait_exit(&mut child), Some(0));
    std::thread::sleep(Duration::from_secs(1)); // quem perdeu o terminal agora ainda está saindo
    assert_eq!(alive(), 0, "ficou rodando");
    fs::remove_dir_all(&tmp).unwrap();
}

/// O × pergunta antes, e fecha só a aba à vista. A última leva o devtator junto.
#[test]
fn fechar_uma_aba_pergunta() {
    let tmp = prepare("fecha-aba", "claude");
    fs::create_dir(tmp.join("base/api")).unwrap();
    let (tty, mut child) = start(&tmp, &[OPEN], true);
    let mut seen = Seen::new(tty);
    let plus = seen.click_on("+ ");
    fs::write(tmp.join("claude/teimoso"), "").unwrap(); // o da api ignora o pedido para sair
    seen.press(&plus, "digite para buscar");
    seen.press(b"api\r", " proj   api ×   + ");
    seen.press(F4, "terminal F4");
    seen.press(b"sleep 60\r", "sleep 60");

    let close = seen.click_on("×");
    let ask = seen.press(&close, "Fechar api?");
    assert!(ask.contains("comando rodando") && ask.contains("continuar") && !ask.contains("É a última"), "{ask}");
    // três jeitos de desistir
    let gone = |text: &str| !text.contains("Fechar");
    seen.press_until(ESC, "a pergunta sumir", gone);
    for what in ["cancelar", "começou"] {
        seen.press(&close, "Fechar api?");
        let click = seen.click_on(what);
        seen.press_until(&click, "a pergunta sumir", gone);
    }
    assert_eq!(children(&child), 3);

    seen.press(&close, "Fechar api?");
    let click = seen.click_on("fechar  │");
    let start = Instant::now();
    seen.press_until(&click, "a aba sumir", |text| text.starts_with(" editor F8   proj ×   + "));
    assert!(start.elapsed() < Duration::from_secs(1), "a aba esperou o harness sair");
    std::thread::sleep(Duration::from_millis(300));
    assert_eq!(children(&child), 2); // ele ainda está saindo, fora da vista
    while children(&child) > 1 {
        assert!(start.elapsed() < Duration::from_secs(6), "ficou rodando");
        std::thread::sleep(Duration::from_millis(50));
    }

    let close = seen.click_on("×");
    let ask = seen.press(&close, "É a última");
    assert!(!ask.contains("comando rodando"), "{ask}");
    seen.tty.write_all(ENTER).unwrap();
    assert_eq!(seen.wait_exit(&mut child), Some(0));
    fs::remove_dir_all(&tmp).unwrap();
}

/// Só a aba do Claude promete a conversa em `continuar`, mesmo que o `comando` das opções seja ele.
#[test]
fn fechar_a_aba_de_outro_comando() {
    let tmp = prepare("fecha-outro", "claude");
    fs::create_dir(tmp.join("base/api")).unwrap();
    let dir = tmp.join("base/proj").display().to_string();
    let (mut tty, mut child) = spawn_with(&tmp, &["--abrir", &dir, "--com", "cat"], true);
    settle(&mut tty);
    let mut seen = Seen::new(tty);
    seen.press(b"", " proj ×   + ");
    let close = seen.click_on("×");
    let ask = seen.press(&close, "É a última");
    assert!(!ask.contains("continuar"), "{ask}");
    seen.press_until(ESC, "a pergunta sumir", |text| !text.contains("Fechar"));

    let plus = seen.click_on("+ ");
    seen.press(&plus, "digite para buscar");
    seen.press(b"api\r", " proj   api ×   + ");
    let close = seen.click_on("×");
    let ask = seen.press(&close, "Fechar api?");
    assert!(ask.contains("continuar"), "{ask}");
    child.kill().unwrap();
    child.wait().unwrap();
    fs::remove_dir_all(&tmp).unwrap();
}

/// Uma aba que termina sozinha sai da linha, com a busca aberta por cima ou a pergunta de fechar.
#[test]
fn a_aba_termina_sozinha() {
    let tmp = prepare("sozinha", "claude");
    fs::create_dir(tmp.join("base/api")).unwrap();
    let (tty, mut child) = start(&tmp, &[OPEN], true);
    let mut seen = Seen::new(tty);
    let kill = |child: &Child| {
        let pid = child.id();
        let all = fs::read_to_string(format!("/proc/{pid}/task/{pid}/children")).unwrap();
        let last = all.split_whitespace().last().unwrap().parse().unwrap();
        // SAFETY: é um filho do devtator deste teste.
        unsafe { libc::kill(last, libc::SIGKILL) };
    };
    let plus = seen.click_on("+ ");
    seen.press(&plus, "digite para buscar");
    seen.press(b"api\r", " proj   api ×   + ");
    let close = seen.click_on("×");
    seen.press(&close, "Fechar api?");
    kill(&child);
    let text = seen.press(b"", "fechou com erro");
    assert!(!text.contains("Fechar api?"), "{text}");
    seen.press_until(ESC, "sobrar uma", |text| text.starts_with(" editor F8   proj ×   + ") && !text.contains("erro"));
    drop(seen);
    wait_exit(&mut child);
    fs::remove_dir_all(&tmp).unwrap();
}

/// Cinco abas paradas não gastam processador.
#[test]
fn cinco_abas_paradas() {
    let (tty, mut child, tmp) = open("cinco", &[OPEN], true);
    let mut seen = Seen::new(tty);
    for n in 2..=5 {
        let plus = seen.click_on("+ ");
        seen.press(&plus, "digite para buscar");
        seen.press(OPEN, &format!("proj {n} ×"));
    }
    assert_eq!(children(&child), 5);
    let before = ticks(&child);
    std::thread::sleep(Duration::from_secs(2));
    let spent = ticks(&child) - before;
    assert!(spent < 5, "gastou {spent} de 200 centésimos parado");
    drop(seen);
    wait_exit(&mut child);
    fs::remove_dir_all(&tmp).unwrap();
}

/// F8 vai e volta, e cada lado fica como estava. O F5 devolve o teclado a quem está na esquerda.
#[test]
fn o_editor_no_lugar_do_harness() {
    let tmp = prepare("editor", "cat");
    let (tty, mut child) = start(&tmp, &[OPEN], true);
    let mut seen = Seen::new(tty);
    seen.press(b"no harness", "no harness");
    let editor = seen.press(F8, "EDITOR em proj");
    assert!(!editor.contains("no harness"), "{editor}");
    seen.press(b"no editor", "no editor");
    let harness = seen.press(F8, "no harness");
    assert!(!harness.contains("EDITOR"), "{harness}");
    let button = seen.click_on("editor F8");
    seen.press(&button, "no editor");
    seen.press(F4, "terminal F4");
    seen.tty.write_all(F5).unwrap();
    seen.press(b" de novo", "no editor de novo");

    // sair avisa antes, e Esc desiste
    seen.press(F2, "escolher");
    seen.press(UP, "escolher");
    seen.press(ENTER, "sai sem salvar o editor");
    seen.press(ESC, "no editor de novo");
    let close = seen.click_on("×");
    seen.press(&close, "texto não salvo");
    seen.press(ESC, "no editor de novo");

    // fechar o editor volta ao harness, e o próximo F8 abre um novo
    seen.tty.write_all(ENTER).unwrap();
    seen.press(CTRL_D, "no harness");
    let new = seen.press(F8, "EDITOR em proj");
    assert!(!new.contains("no editor"), "{new}");
    drop(seen);
    wait_exit(&mut child);
    fs::remove_dir_all(&tmp).unwrap();
}

/// Cada aba tem o seu editor. O harness que termina espera ele fechar, e fechar a aba leva os dois.
#[test]
fn um_editor_por_aba() {
    let tmp = prepare("editor-abas", "cat");
    fs::create_dir(tmp.join("base/api")).unwrap();
    let (tty, mut child) = start(&tmp, &[OPEN], true);
    let mut seen = Seen::new(tty);
    seen.press(F8, "EDITOR em proj");
    let plus = seen.click_on("+ ");
    seen.press(&plus, "digite para buscar");
    let api = seen.press(b"api\r", "api ×");
    assert!(!api.contains("EDITOR"), "{api}");
    seen.press(b"na api", "na api");
    // o harness da api termina com o editor dela escondido: ele aparece, e a aba fica
    seen.press(F8, "EDITOR em api");
    // sair avisa do editor e de quantas sessões fecham
    seen.press(F2, "escolher");
    seen.press(UP, "escolher");
    seen.press(ENTER, "! enter de novo fecha as 2 sessões sem salvar o editor");
    seen.press(ESC, "EDITOR em api");
    seen.press(F8, "na api");
    seen.tty.write_all(ENTER).unwrap();
    seen.press(CTRL_D, "EDITOR em api");
    let still = seen.press(F8, "EDITOR em api");
    assert!(still.contains("api ×"), "{still}");
    let proj = seen.press(CTRL_D, "EDITOR em proj");
    assert!(!proj.contains("api"), "{proj}");
    assert_eq!(children(&child), 2);

    let close = seen.click_on("×");
    seen.press(&close, "É a última");
    seen.tty.write_all(ENTER).unwrap();
    assert_eq!(seen.wait_exit(&mut child), Some(0));
    fs::remove_dir_all(&tmp).unwrap();
}

/// Fechar a janela leva o editor, à vista ou escondido.
#[test]
fn com_o_editor_aberto() {
    closes("editor-fecha", &[OPEN, F8], true);
    closes("editor-fecha-sem-sighup", &[OPEN, F8, F4, F8], false);
    let (tty, child, tmp) = open("editor-orfao", &[OPEN, F8, F8], true);
    let pid = fs::read_to_string(tmp.join("nvim.pid")).unwrap();
    assert!(alive(pid.trim()));
    drop(tty);
    ends("editor-orfao", child);
    let start = Instant::now();
    while alive(pid.trim()) {
        assert!(start.elapsed() < Duration::from_secs(5), "o editor continuou rodando");
        std::thread::sleep(Duration::from_millis(10));
    }
    fs::remove_dir_all(&tmp).unwrap();
}

/// Trazer o gerente fecha o editor que está na sala dele. Quem pede confirma antes, na busca e num projeto.
#[test]
fn trazer_o_gerente_avisa_do_editor() {
    let tmp = prepare("traz-editor", "claude");
    let (tty, mut first) = start(&tmp, &[], true);
    let mut there = Seen::new(tty);
    there.press(F7, "começou ");
    there.press(F8, "EDITOR em base");
    let pid = fs::read_to_string(tmp.join("nvim.pid")).unwrap();

    // da busca: nem outra tecla nem Esc fecham ele
    let (tty, mut second) = start(&tmp, &[], true);
    let mut here = Seen::new(tty);
    here.press(F7, "texto não salvo");
    here.press(b"x", "texto não salvo");
    here.press_until(ESC, "sem a caixa", |text| !text.contains("texto não salvo") && !text.contains("x█"));

    // de um projeto
    here.press(b"proj", "proj█");
    here.press(ENTER, "terminal F4");
    here.press(F7, "texto não salvo");
    here.press(ESC, "terminal F4");
    std::thread::sleep(Duration::from_millis(1500)); // mais que uma olhada da thread de lá
    assert!(alive(pid.trim()) && first.try_wait().unwrap().is_none(), "desistir fechou o editor");

    // Enter traz, e aí ele fecha
    here.press(F7, "texto não salvo");
    here.press(ENTER, "continuou ");
    assert_eq!(wait_exit(&mut first), Some(0));
    assert!(!alive(pid.trim()));

    // sem editor lá, a busca traz direto, como antes. O aviso some quando o editor fecha
    here.press(F8, "EDITOR em base");
    here.press(CTRL_D, "continuou ");
    let (tty, mut third) = start(&tmp, &[], true);
    let mut last = Seen::new(tty);
    last.press(b"", "gerente  aberto em outro terminal");
    last.press_until(F7, "o gerente chegar", |text| {
        assert!(!text.contains("texto não salvo"), "{text}");
        text.contains("sessões F3")
    });
    drop((there, here, last));
    wait_exit(&mut second);
    wait_exit(&mut third);
    fs::remove_dir_all(&tmp).unwrap();
}

/// Desligado em options, o editor não aparece, e o F8 é de quem está com o teclado.
#[test]
fn editor_desligado() {
    let tmp = prepare("editor-desligado", "cat -v");
    let file = tmp.join("devtator/config.toml");
    let config = fs::read_to_string(&file).unwrap();
    fs::write(&file, config.replace("editor = true", "editor = false")).unwrap();
    let (tty, mut child) = start(&tmp, &[OPEN], true);
    let mut seen = Seen::new(tty);
    let text = seen.press(b"", " proj ×   + ");
    assert!(text.starts_with(" proj ×   + ") && !text.contains("editor"), "{text}");
    seen.tty.write_all(F8).unwrap();
    seen.press(ENTER, "^[[19~");

    // ligar vale na hora
    seen.press(F2, "escolher");
    seen.press(ENTER, "aparência");
    seen.press(UP, "Um editor de texto");
    seen.press(b"\x1b[C", "ligado");
    seen.press(ESC, " editor F8   proj ×");
    assert!(fs::read_to_string(&file).unwrap().contains("editor = true"));
    seen.press(F8, "EDITOR em proj");
    drop(seen);
    wait_exit(&mut child);
    fs::remove_dir_all(&tmp).unwrap();
}

/// Sem nada em `config.toml`, vale o que a pessoa respondeu ao instalar.
#[test]
fn a_resposta_da_instalacao_liga_o_editor() {
    for (answer, on) in [("true\n", true), ("false\n", false)] {
        let tmp = prepare(&format!("editor-resposta-{on}"), "cat");
        let file = tmp.join("devtator/config.toml");
        let config = fs::read_to_string(&file).unwrap();
        fs::write(&file, config.replace("editor = true\n", "")).unwrap();
        fs::write(tmp.join("devtator/editor"), answer).unwrap();
        let (tty, mut child) = start(&tmp, &[OPEN], true);
        let mut seen = Seen::new(tty);
        let text = seen.press(b"", " proj ×   + ");
        assert_eq!(text.contains("editor F8"), on, "{text}");
        drop(seen);
        wait_exit(&mut child);
        fs::remove_dir_all(&tmp).unwrap();
    }
}

/// Faltando algo, o F8 diz o quê, e o Enter instala num terminal ao lado. O `curl` de mentira para a instalação no
/// primeiro download.
#[test]
fn o_guia_instala_o_editor() {
    let tmp = prepare("editor-guia", "cat");
    fs::remove_file(tmp.join("nvim/init.lua")).unwrap();
    for (name, text) in [("bin/nvim", "#!/bin/sh\necho NVIM v0.9.5\n"), ("bin/curl", "#!/bin/sh\nexit 7\n"), ("bin/sudo", "#!/bin/sh\nexit 1\n")] {
        fs::write(tmp.join(name), text).unwrap();
        fs::set_permissions(tmp.join(name), fs::Permissions::from_mode(0o755)).unwrap();
    }
    let (tty, mut child) = start(&tmp, &[OPEN], true);
    let mut seen = Seen::new(tty);
    let guide = seen.press(F8, "Falta o LazyVim");
    assert!(guide.contains("enter instala") && !guide.contains("o Neovim e"), "{guide}");
    seen.press_until(ESC, "sem a caixa", |text| !text.contains("Falta o LazyVim"));
    assert_eq!(children(&child), 1);
    seen.press(F8, "Falta o LazyVim");
    seen.press(ENTER, "Instalando o editor");
    seen.press(b"", "não consegui baixar");
    // o terminal continua, como um shell comum
    seen.press(b"echo ainda $((40+2))\r", "ainda 42");
    seen.press(F8, "Falta o LazyVim");
    drop(seen);
    wait_exit(&mut child);
    fs::remove_dir_all(&tmp).unwrap();
}
