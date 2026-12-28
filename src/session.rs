//! O harness aberto dentro do devtator.
//!
//! O harness roda num pseudo-terminal e desenha num emulador na memória. O devtator monta a tela:
//! o header em cima, o harness ou o editor embaixo e, se você pedir, o git diff e um terminal ao lado. Só o que
//! mudou de um quadro para o outro vai para o terminal de verdade.
//!
//! A janela pode ter várias salas: uma por aba, e a do gerente. Uma está à vista, e as outras continuam
//! trabalhando.

use std::io::{self, BufWriter, Stdout, Write};
use std::path::{Path, PathBuf};
use std::process::ExitStatus;
use std::time::{Duration, Instant};

use ratatui::{Terminal, TerminalOptions, Viewport};
use ratatui::buffer::Buffer;
use ratatui::Frame;
use ratatui::crossterm::event::{Event, KeyCode, KeyEventKind, MouseButton, MouseEventKind};
use ratatui::crossterm::terminal;
use ratatui::layout::{Position, Rect};
use ratatui::prelude::CrosstermBackend;
use ratatui::style::{Color, Style};
use ratatui::text::Span;

use crate::diff::{Diff, Look, SIDE};
use crate::diff_path::{self, DiffPath};
use crate::filter::set_mode;
use crate::letters::{self, put};
use crate::manager::{self, Ask, Owner, Row, Wish};
use crate::menu::{Answer, Menu};
use crate::panel::{self, Key, Panel};
use crate::panes::{Cut, Id, Place, Shells};
use crate::search::Search;
use crate::shell_menu::{self, Item, ShellMenu};
use crate::sys::Keyboard;
use crate::tabs::{Hit, Strip, names, split_label};
use crate::term::Term;
use crate::theme::{CURSOR_BACK, Theme, cut, wrap};
use crate::{ask, Action, App, BLINK, Target, clipboard, config, editor, projects, sys, talks, usage};

/// As teclas do devtator nos terminais comuns, no console do Linux e no protocolo novo de teclado.
const F2: [&[u8]; 4] = [b"\x1bOQ", b"\x1b[12~", b"\x1b[[B", b"\x1b[Q"];
const F3: [&[u8]; 3] = [b"\x1bOR", b"\x1b[13~", b"\x1b[[C"];
const F4: [&[u8]; 4] = [b"\x1bOS", b"\x1b[14~", b"\x1b[[D", b"\x1b[S"];
const F5: [&[u8]; 2] = [b"\x1b[15~", b"\x1b[[E"];
const F6: [&[u8]; 1] = [b"\x1b[17~"];
const F7: [&[u8]; 1] = [b"\x1b[18~"];
const F8: [&[u8]; 1] = [b"\x1b[19~"];
const SHIFT_F3: [&[u8]; 2] = [b"\x1b[1;2R", b"\x1b[13;2~"];
const SHIFT_F5: [&[u8]; 1] = [b"\x1b[15;2~"];
const CTRL_C: u8 = 0x03;
const CTRL_Z: u8 = 0x1a;
/// O que o emulador manda no Ctrl+Backspace. Para o shell e o Claude é o mesmo que apagar uma letra.
const CTRL_BACKSPACE: u8 = 0x08;
/// Alt+Backspace: no Claude, apaga a palavra. No shell, é o `sys::shell_erase_word`.
const ERASE_WORD: &[u8] = b"\x1b\x7f";
/// O terminal de verdade ganhou e perdeu o foco.
const FOCUS_IN: &[u8] = b"\x1b[I";
const FOCUS_OUT: &[u8] = b"\x1b[O";
/// Guarda o título da janela e devolve ele ao sair.
pub const TITLE_SAVE: &str = "\x1b[22;2t";
pub const TITLE_BACK: &str = "\x1b[23;2t";
/// Mouse inteiro para o devtator, que repassa aos programas o que é deles.
const MOUSE_ON: &str = "\x1b[?1000h\x1b[?1002h\x1b[?1003h\x1b[?1006h";
const MOUSE_OFF: &str = "\x1b[?1006l\x1b[?1003l\x1b[?1002l\x1b[?1000l";

/// Abaixo disso o header some, para sobrar tela para o harness.
const MIN_ROWS: u16 = 8;
/// Terminal mais estreito que isso não divide: o que estiver aberto ocupa a tela toda.
const MIN_SPLIT: u16 = 76;
/// Com menos colunas, o botão do gerente some: o espaço é do nome do projeto, ou do dele.
const MIN_MANAGER: u16 = 50;
/// Com menos colunas, o botão do editor também some.
const MIN_EDITOR: u16 = 60;
/// Colunas mínimas de cada lado da divisão.
const MIN_HARNESS: u16 = 38;
const MIN_SIDE: u16 = 32;
/// Linhas mínimas do diff e do terminal quando os dois dividem o lado.
const MIN_DIFF_ROWS: u16 = 8;
const MIN_SHELL_ROWS: u16 = 3;
/// O lado abre na metade da tela, e a barra na metade do lado.
const HALF: f32 = 0.5;
/// A parte da largura que fica com a conversa do gerente.
const TALK: f32 = 0.6;
/// Metade do comprimento do puxador da barra.
const GRIP: u16 = 5;
/// Largura de um aviso.
const NOTE: u16 = 56;

/// Intervalo mínimo entre dois quadros.
const FRAME: Duration = Duration::from_millis(8);
/// Quanto esperar por um quadro que um programa começou e não terminou.
const SYNC_WAIT: Duration = Duration::from_millis(100);
/// Arrastando a divisão, os programas são avisados do tamanho novo só de vez em quando: eles
/// redesenham tudo.
const RESIZE: Duration = Duration::from_millis(60);
/// Dois cliques dentro deste tempo: numa divisão voltam à metade, num terminal selecionam a palavra.
const DOUBLE: Duration = Duration::from_millis(400);
/// Quanto esperar o harness ou um terminal fechar sozinho.
const QUIT_WAIT: Duration = Duration::from_secs(3);
/// Quanto esperar o outro terminal entregar o gerente, e de quanto em quanto tempo olhar.
pub const BRING_WAIT: Duration = Duration::from_secs(10);
const BRING_EVERY: Duration = Duration::from_millis(200);
const BRINGING: &str = "Trazendo o gerente para cá...";
/// Depois que algo escreve, quanto esperar para reler a branch.
const INFO_WAIT: Duration = Duration::from_secs(1);
/// Até quando uma resposta do terminal ainda é da última pergunta.
const REPLY_WAIT: Duration = Duration::from_secs(2);

/// Título da janela: `projeto · devtator`.
fn title(label: &str) -> String {
    format!("\x1b]2;{} · devtator\x07", split_label(label).1)
}

// ---- onde fica cada parte ----

/// Quem pode receber o teclado.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Pane {
    Harness,
    /// No lugar do harness.
    Editor,
    Shell(Id),
}

/// O que está aberto e como a tela está dividida.
#[derive(Clone, Copy)]
struct Open {
    /// Colunas de que o diff precisa, se está aberto.
    diff: Option<u16>,
    shell: bool,
    /// O teclado está no terminal.
    typing: bool,
    /// O terminal foi o último a ser aberto: sem espaço para os dois, é ele que aparece.
    shell_last: bool,
    /// Que parte da largura é do harness, e que parte da altura do lado é do diff. A barra em 0 ou
    /// em 1 está encostada na ponta.
    split: f32,
    bar: f32,
}

#[derive(Clone, Copy, PartialEq, Debug)]
struct Layout {
    header: bool,
    /// O lado esquerdo, de quem estiver nele: o harness ou o editor.
    harness: Rect,
    /// Coluna da divisão.
    split: Option<u16>,
    diff: Option<Rect>,
    /// Linha entre o diff e o terminal.
    bar: Option<Rect>,
    shell: Option<Rect>,
}

impl Layout {
    /// Algo cobre o harness?
    fn covered(&self) -> bool {
        self.split.is_none() && (self.diff.is_some() || self.shell.is_some())
    }

    fn shows_diff(&self) -> bool {
        self.diff.is_some_and(|r| r.height > 0)
    }

    fn shows_shell(&self) -> bool {
        self.shell.is_some_and(|r| r.height > 0)
    }
}

/// Se o lado não couber junto com o harness, uma coisa por vez ocupa a tela toda.
fn layout((cols, rows): (u16, u16), open: Open) -> Layout {
    let header = rows >= MIN_ROWS;
    let top = header as u16;
    let body = Rect::new(0, top, cols, rows.saturating_sub(top));
    let mut at = Layout { header, harness: body, split: None, diff: None, bar: None, shell: None };
    if open.diff.is_none() && !open.shell {
        return at;
    }
    let min = open.diff.unwrap_or(MIN_SIDE);
    if cols < MIN_SPLIT.max(MIN_HARNESS + 1 + min) {
        match open.shell && open.typing {
            true => at.shell = Some(body),
            false => at.diff = open.diff.map(|_| body),
        }
        return at;
    }
    let w = ((cols as f32 * open.split).round() as u16).clamp(MIN_HARNESS, cols - 1 - min);
    let side = Rect { x: w + 1, width: cols - w - 1, ..body };
    at.harness.width = w;
    at.split = Some(w);
    if open.diff.is_none() {
        at.shell = Some(side);
    } else if !open.shell {
        at.diff = Some(side);
    } else if side.height < MIN_DIFF_ROWS + 1 + MIN_SHELL_ROWS {
        match open.typing || open.shell_last {
            true => at.shell = Some(side),
            false => at.diff = Some(side),
        }
    } else {
        let last = side.height - 1;
        let y = match open.bar {
            bar if bar <= 0.0 => 0,
            bar if bar >= 1.0 => last,
            bar => ((last as f32 * bar).round() as u16).clamp(MIN_DIFF_ROWS, last - MIN_SHELL_ROWS),
        };
        at.diff = Some(Rect { height: y, ..side });
        at.bar = Some(Rect { y: side.y + y, height: 1, ..side });
        at.shell = Some(Rect { y: side.y + y + 1, height: last - y, ..side });
    }
    at
}

/// Onde a barra fica quando é arrastada até a linha `y` de `height`: perto da ponta, encosta nela.
fn bar_at(y: u16, height: u16) -> f32 {
    let last = height.saturating_sub(1).max(1);
    match y {
        _ if y < MIN_DIFF_ROWS / 2 => 0.0,
        _ if y + MIN_SHELL_ROWS / 2 >= last => 1.0,
        _ => y as f32 / last as f32,
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Button {
    Editor,
    /// Do projeto para o gerente, e de volta.
    Manager,
    Shell,
    /// O diff ou, com o gerente, a lista de sessões.
    Side,
    Menu,
}

/// O que muda nos botões do header.
#[derive(Clone, Copy, Default)]
struct Buttons {
    /// Ligado em options. Aberto, fica até fechar.
    editor: bool,
    /// O terminal está escondido com algo rodando.
    running: bool,
    /// À vista está o gerente, e não um projeto.
    manager: bool,
    /// O gerente, fora da vista, espera a pessoa.
    asks: bool,
}

/// Os botões do header, da direita para a esquerda: (qual, nome, tecla, coluna, largura).
fn buttons(cols: u16, look: Buttons) -> Vec<(Button, &'static str, &'static str, u16, u16)> {
    let shell = if look.running { "● terminal" } else { "terminal" };
    let side = if look.manager { "sessões" } else { "diff" };
    let manager = if look.asks { "? gerente" } else { "gerente" };
    let all = [(Button::Menu, "menu", "F2"), (Button::Side, side, "F3"), (Button::Shell, shell, "F4"), (Button::Manager, manager, "F7")];
    let mut end = cols.saturating_sub(1);
    let place = |(id, name, key): (Button, &'static str, &'static str)| {
        let key = if cols >= MIN_SPLIT { key } else { "" };
        let w = (name.chars().count() + 2 + if key.is_empty() { 0 } else { key.len() + 1 }) as u16;
        let x = end.saturating_sub(w);
        end = x.saturating_sub(1);
        (id, name, key, x, w)
    };
    all.into_iter().take(3 + (cols >= MIN_MANAGER) as usize).map(place).collect()
}

/// A coluna em que os botões começam.
fn buttons_start(cols: u16, look: Buttons) -> u16 {
    buttons(cols, look).last().map_or(cols, |button| button.3)
}

/// O botão do editor, na ponta esquerda: a tecla e a largura. Zero = desligado, ou não cabe.
fn editor_button(cols: u16, look: Buttons) -> (&'static str, u16) {
    match cols {
        _ if !look.editor => ("", 0),
        MIN_SPLIT.. => ("F8", 11),
        MIN_EDITOR.. => ("", 8),
        _ => ("", 0),
    }
}

/// A coluna em que as abas começam.
fn tabs_start(cols: u16, look: Buttons) -> u16 {
    match editor_button(cols, look).1 {
        0 => 0,
        w => w + 1,
    }
}

// ---- teclado e mouse ----

#[derive(Debug, PartialEq)]
enum Input {
    /// Vai como chegou para quem está com o teclado.
    Keys(Vec<u8>),
    /// Resposta do terminal: vai para quem perguntou.
    Reply(Vec<u8>),
    Menu,
    /// O diff ou, com o gerente, a lista de sessões.
    Side,
    Shell,
    /// Trocar o teclado de lugar, ir para o próximo terminal e abrir o menu dele. A tecla vai junto:
    /// sem terminal aberto, ela é do harness.
    Swap(&'static [u8]),
    Next(&'static [u8]),
    ShellMenu(&'static [u8]),
    /// A pasta do diff ou, com o gerente, o registro das mensagens dele.
    Other,
    Manager,
    /// Com o editor desligado, ela é de quem está com o teclado.
    Editor(&'static [u8]),
    /// Código do botão, coluna e linha a partir de zero, e se soltou.
    Mouse(u16, u16, u16, bool),
}

/// Tamanho da resposta do terminal no começo de `b`. None = não é uma. Zero = chegou pela metade.
fn reply_len(b: &[u8]) -> Option<usize> {
    match b {
        [0x1b, b'[', first, ..] if matches!(first, b'?' | b'>' | b'0'..=b'9') => {
            let end = b[2..].iter().position(|c| (0x40..=0x7e).contains(c)).map(|i| i + 2);
            match (first, end) {
                (b'0'..=b'9', end) => end.filter(|end| b[*end] == b'n').map(|end| end + 1),
                (_, end) => Some(end.map_or(0, |end| end + 1)),
            }
        }
        [0x1b, b']' | b'P', ..] => {
            let end = (2..b.len()).find(|i| b[*i] == 0x07 || b[*i] == b'\\' && b[*i - 1] == 0x1b);
            Some(end.map_or(0, |end| end + 1))
        }
        _ => None,
    }
}

/// Separa o que é do devtator do que é dos programas. O que sobrar chegou pela metade.
/// `replies`: separa também as respostas do terminal, que são de quem está sem o teclado.
fn split_input(bytes: &[u8], replies: bool) -> (Vec<Input>, Vec<u8>) {
    let mut out: Vec<Input> = Vec::new();
    let mut i = 0;
    while i < bytes.len() {
        let rest = &bytes[i..];
        if let Some(args) = rest.strip_prefix(b"\x1b[<") {
            match args.iter().position(|b| !b.is_ascii_digit() && *b != b';') {
                None => return (out, rest.to_vec()),
                Some(end) if matches!(args[end], b'M' | b'm') => {
                    let text = String::from_utf8_lossy(&args[..end]);
                    let n: Vec<u16> = text.split(';').filter_map(|n| n.parse().ok()).collect();
                    if let [button, x, y] = n[..] {
                        out.push(Input::Mouse(button, x.saturating_sub(1), y.saturating_sub(1), args[end] == b'm'));
                    }
                    i += 3 + end + 1;
                    continue;
                }
                Some(_) => {}
            }
        }
        if replies {
            match reply_len(rest) {
                Some(0) => return (out, rest.to_vec()),
                Some(n) => {
                    out.push(Input::Reply(rest[..n].to_vec()));
                    i += n;
                    continue;
                }
                None => {}
            }
        }
        let starts = |keys: &[&'static [u8]]| keys.iter().copied().find(|k| rest.starts_with(k));
        let key = None
            .or_else(|| starts(&F2).map(|k| (Input::Menu, k)))
            .or_else(|| starts(&F3).map(|k| (Input::Side, k)))
            .or_else(|| starts(&F4).map(|k| (Input::Shell, k)))
            .or_else(|| starts(&F5).map(|k| (Input::Swap(k), k)))
            .or_else(|| starts(&F6).map(|k| (Input::ShellMenu(k), k)))
            .or_else(|| starts(&F7).map(|k| (Input::Manager, k)))
            .or_else(|| starts(&F8).map(|k| (Input::Editor(k), k)))
            .or_else(|| starts(&SHIFT_F3).map(|k| (Input::Other, k)))
            .or_else(|| starts(&SHIFT_F5).map(|k| (Input::Next(k), k)));
        if let Some((input, key)) = key {
            out.push(input);
            i += key.len();
        } else {
            match out.last_mut() {
                Some(Input::Keys(keys)) => keys.push(bytes[i]),
                _ => out.push(Input::Keys(vec![bytes[i]])),
            }
            i += 1;
        }
    }
    (out, Vec::new())
}

/// Só Ctrl+C, uma ou mais vezes? No protocolo novo de teclado, que o Claude liga, ele é `ESC [ 99 ; 5 u`.
/// No `modifyOtherKeys`, do xterm e do tmux, é `ESC [ 27 ; 5 ; 99 ~`.
fn is_ctrl_c(mut keys: &[u8]) -> bool {
    /// Caps Lock e Num Lock, que podem vir junto.
    const LOCKS: u16 = 64 | 128;
    while let Some(first) = keys.first() {
        if *first == CTRL_C {
            keys = &keys[1..];
            continue;
        }
        let Some(end) = keys.iter().position(|k| matches!(k, b'u' | b'~')) else { return false };
        let args = keys[..end].strip_prefix(b"\x1b[").and_then(|args| std::str::from_utf8(args).ok());
        let pair = match keys[end] {
            b'u' => args.and_then(|args| args.split_once(';')),
            _ => args.and_then(|args| args.strip_prefix("27;")?.split_once(';')).map(|(held, code)| (code, held)),
        };
        let Some((codes, held)) = pair else { return false };
        // `1089::99`: num teclado russo, a letra e a tecla de sempre
        let held = held.split([':', ';']).next().and_then(|n| n.parse::<u16>().ok()).unwrap_or(1);
        if !codes.split(':').any(|code| code == "99") || held.saturating_sub(1) & !LOCKS != 4 {
            return false;
        }
        keys = &keys[end + 1..];
    }
    true
}

/// O que está embaixo do ponteiro.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Spot {
    None,
    /// Uma aba, o × ou o +.
    Tabs(Hit),
    Button(Button),
    Split,
    Bar,
    Diff,
    /// A pasta de onde o diff vem.
    DiffPath,
    /// A linha entre dois terminais.
    Line(usize),
    Pane(Pane),
}

/// Quem recebe o mouse enquanto o botão está apertado.
#[derive(Clone, Copy, PartialEq)]
enum Grab {
    None,
    Pane(Pane),
    /// Selecionando o texto de um terminal.
    Select(Id),
    /// Selecionando o código do diff.
    Code,
    Split,
    Bar,
    Line(usize),
    Scroll,
}

// ---- a sessão ----

type Screen = Terminal<CrosstermBackend<BufWriter<Stdout>>>;

struct OpenMenu {
    menu: Menu,
    eye: bool,
    blink: Instant,
}

/// O que está aberto por cima, junto do que foi clicado. Como no menu, o teclado e o mouse são dele.
enum Pop {
    Shell(ShellMenu),
    DiffPath(DiffPath),
    /// Um aviso sobre o gerente. Com um dono, ele está em outro terminal, e o Enter traz ele para cá.
    Note(String, Option<Owner>),
    /// O que falta para o editor abrir. O Enter instala.
    Editor(String),
    /// A busca, para abrir mais uma sessão.
    New(Box<Search>),
    /// Fechar a sala com este número?
    Close(usize),
}

/// A conversa do gerente vindo de outro terminal.
struct Bring {
    owner: Owner,
    since: Instant,
    /// Quando olhar de novo se ele já saiu de lá.
    next: Instant,
}

/// Um projeto aberto, ou o gerente: o harness, os terminais e o que fica ao lado.
struct Room {
    /// O número dela nesta janela.
    id: usize,
    /// Nome da pasta no header. Ex.: `cliente/loja`.
    label: String,
    dir: PathBuf,
    /// O harness é o Claude? O comando pode não ser o das opções: ver `--com`.
    claude: bool,
    /// O número da conversa, quando foi o devtator que escolheu.
    talk: Option<String>,
    /// A cor do projeto, das 8 do tema.
    color: usize,
    /// No gerente, a pasta de que ele cuida.
    branch: Option<String>,
    /// Quando reler a branch. None enquanto ninguém escreve nada.
    info_at: Option<Instant>,

    harness: Term,
    /// O harness terminou com o editor aberto: a sala espera o editor fechar.
    ended: Option<ExitStatus>,
    /// Só existe depois do primeiro F8. Fora da vista, continua rodando.
    editor: Option<Term>,
    /// O editor está no lugar do harness.
    editor_open: bool,
    /// Quando pedimos ao harness para fechar.
    closing: Option<Instant>,
    /// Só existe depois do primeiro F4. Escondido, continua rodando.
    shells: Option<Shells>,
    shell_open: bool,
    shell_last: bool,
    /// Há um terminal fora da vista com algo rodando. Vale o que foi desenhado por último.
    running: bool,
    /// Quem está com o teclado.
    typing: Pane,
    /// O último clique foi no diff ou na lista: copiar e rolar são deles. Qualquer outra tecla volta para
    /// o `typing`.
    on_side: bool,

    diff: Option<Diff>,
    /// De onde o diff vem. Continua valendo depois de fechar o painel.
    diff_dir: PathBuf,
    /// Só o gerente tem. A lista de sessões dele fica no lugar do diff.
    panel: Option<Panel>,
    panel_open: bool,
    split: f32,
    bar: f32,
}

/// A janela, com a sala que está à vista.
struct Session<'a> {
    app: &'a mut App,
    room: Room,
    /// As outras, com a última que esteve à vista no fim.
    others: Vec<Room>,
    /// O número da última sala aberta.
    last: usize,
    /// Os terminais que saíram da tela e ainda não terminaram.
    ending: Vec<(Term, Instant)>,
    /// Quem fez a última pergunta ao terminal, em que sala, e quando.
    asked: Option<(usize, Pane, Instant)>,
    modes: sys::Modes,
    /// O teclado está com um menu, e os ajustes que o programa pediu estão desfeitos no terminal.
    lent: bool,

    /// Os avisos do sistema: pedido para fechar, programa que terminou, janela que mudou de tamanho.
    events: sys::Events,
    /// Tamanho do terminal de verdade, e se o próximo quadro começa de uma tela limpa, com ele.
    size: (u16, u16),
    stale: bool,
    /// Um aviso de mouse ou uma resposta que chegou pela metade.
    partial: Vec<u8>,

    menu: Option<OpenMenu>,
    pop: Option<Pop>,
    bring: Option<Bring>,
    grab: Grab,
    hover: Spot,
    clicked: (Spot, Instant),
    /// O último clique num texto: onde, quantos seguidos e quando.
    taps: (Position, u8, Instant),

    /// Algo mudou e ainda não foi desenhado.
    dirty: bool,
    /// A mudança veio da pessoa: desenhar já.
    hurry: bool,
    drawn: Instant,
    quitting: bool,
    /// O gerente foi para outro terminal.
    gave: bool,
}

/// Abre um projeto ou o gerente, e volta quando a última sala fecha, com o código de saída dela.
pub fn run(app: &mut App, target: &Target) -> io::Result<u8> {
    let events = sys::Events::new()?;
    let size = terminal::size()?;
    let modes = sys::modes()?;
    let now = Instant::now();
    let long_ago = now.checked_sub(INFO_WAIT).unwrap_or(now);
    let room = match target {
        Target::Project(dir, cmd) => Room::project(app, dir, cmd, size, &modes)?,
        Target::Manager(scope, talk) => Room::manager(app, scope, talk.as_deref(), size, &modes)?
            .ok_or_else(|| io::Error::other("o gerente desta pasta já está aberto em outro terminal"))?,
    };
    let mut session = Session {
        room,
        others: Vec::new(),
        last: 0,
        ending: Vec::new(),
        app,
        asked: None,
        modes,
        lent: false,
        events,
        size,
        stale: false,
        partial: Vec::new(),
        menu: None,
        pop: None,
        bring: None,
        grab: Grab::None,
        hover: Spot::None,
        clicked: (Spot::None, long_ago),
        taps: (Position::ORIGIN, 0, long_ago),
        dirty: true,
        hurry: false,
        drawn: long_ago,
        quitting: false,
        gave: false,
    };
    session.enter()?;
    // tamanho fixo: quem muda é o `draw`. Senão o ratatui mediria a janela de novo no meio do quadro,
    // e o que o layout calculou com o tamanho de antes cairia fora da tela
    let viewport = Viewport::Fixed(Rect::new(0, 0, size.0, size.1));
    let backend = CrosstermBackend::new(BufWriter::with_capacity(1 << 16, io::stdout()));
    let result = Terminal::with_options(backend, TerminalOptions { viewport }).and_then(|mut out| {
        let result = session.run(&mut out);
        sys::mute_if_closed(); // antes de soltar o `out`, que ainda escreve
        result
    });
    session.leave()?;
    // o que o harness deixou na tela normal fica no terminal depois de sair, com o histórico.
    // Ex.: a conversa do Codex, ou o erro de um comando que não abriu
    let rest = session.room.harness.rest();
    if !rest.is_empty() {
        sys::write_out(format!("{rest}\x1b[0m\n").as_bytes())?;
    }
    let gave = session.gave && session.room.panel.is_some();
    if gave {
        sys::write_out("o gerente foi para outro terminal\n".as_bytes())?;
    }
    let status = result?;
    if session.quitting || gave {
        return Ok(0); // o harness foi fechado de propósito
    }
    Ok(sys::code(status))
}

impl Room {
    /// Abre o gerente de `scope`. None se outra janela já cuida da pasta. `talk`: a conversa a continuar.
    fn manager(app: &App, scope: &Path, talk: Option<&str>, size: (u16, u16), modes: &sys::Modes) -> io::Result<Option<Self>> {
        let Some((panel, cmd)) = Panel::open(&app.config, &app.theme, scope, talk)? else { return Ok(None) };
        let room = Self::open("gerente".into(), &panel.manager.scope, &cmd, size, modes)?;
        let branch = Some(config::display(&panel.manager.scope));
        // em terminal estreito a lista cobriria a conversa: ela espera o F3
        Ok(Some(Self { branch, panel: Some(panel), panel_open: size.0 >= MIN_SPLIT, split: TALK, ..room }))
    }

    /// Abre um projeto com o comando que a pessoa escolheu.
    fn project(app: &App, dir: &Path, cmd: &str, size: (u16, u16), modes: &sys::Modes) -> io::Result<Self> {
        let room = Self::open(app.label(dir), dir, &usage::watch(cmd, dir, &app.theme), size, modes)?;
        Ok(Self { claude: talks::is_claude(cmd), ..room })
    }

    /// Abre o Claude com o comando `cmd`, já pronto, numa janela do tamanho `size`.
    fn open(label: String, dir: &Path, cmd: &str, (cols, rows): (u16, u16), modes: &sys::Modes) -> io::Result<Self> {
        let rows = rows.saturating_sub((rows >= MIN_ROWS) as u16);
        Ok(Self {
            id: 0,
            label,
            dir: dir.to_path_buf(),
            claude: true,
            talk: None,
            color: projects::color(dir),
            branch: config::git_branch(dir),
            info_at: None,
            harness: Term::open(cmd, dir, (cols, rows), modes)?,
            ended: None,
            editor: None,
            editor_open: false,
            closing: None,
            shells: None,
            shell_open: false,
            shell_last: false,
            running: false,
            typing: Pane::Harness,
            on_side: false,
            diff: None,
            diff_dir: dir.to_path_buf(),
            panel: None,
            panel_open: false,
            split: HALF,
            bar: HALF,
        })
    }

    /// Quem está do lado esquerdo.
    fn left(&self) -> Pane {
        if self.editor_open { Pane::Editor } else { Pane::Harness }
    }

    /// O programa daquele lado. Se ele já fechou, é o harness.
    fn pane(&self, pane: Pane) -> &Term {
        match pane {
            Pane::Shell(id) => self.shells.as_ref().and_then(|s| s.get(id)).unwrap_or(&self.harness),
            Pane::Editor => self.editor.as_ref().unwrap_or(&self.harness),
            Pane::Harness => &self.harness,
        }
    }

    fn pane_mut(&mut self, pane: Pane) -> &mut Term {
        match pane {
            Pane::Shell(id) => self.shells.as_mut().and_then(|s| s.get_mut(id)).unwrap_or(&mut self.harness),
            Pane::Editor => self.editor.as_mut().unwrap_or(&mut self.harness),
            Pane::Harness => &mut self.harness,
        }
    }

    /// Os terminais, à vista ou não.
    fn shells(&self) -> impl Iterator<Item = (Id, &Term)> {
        self.shells.iter().flat_map(Shells::iter)
    }

    fn shell_ids(&self) -> Vec<Id> {
        self.shells().map(|(id, _)| id).collect()
    }

    /// O terminal que está com o teclado, ou o último que esteve.
    fn active(&self) -> Pane {
        self.shells.as_ref().map_or(self.left(), |s| Pane::Shell(s.active))
    }

    /// Onde ficou cada terminal.
    fn place(&self, at: &Layout) -> Place {
        match (&self.shells, at.shell) {
            (Some(shells), Some(area)) => shells.place(area),
            _ => Place::default(),
        }
    }

    /// A área de um programa, se ela está à vista.
    fn area(&self, at: &Layout, pane: Pane) -> Option<Rect> {
        match pane {
            Pane::Shell(id) => self.place(at).pane(id),
            _ => (pane == self.left() && !at.covered()).then_some(at.harness),
        }
    }

    /// Os terminais estão fora da vista com algo rodando?
    fn hidden_busy(&self, at: &Layout) -> bool {
        !at.shows_shell() && self.shells.as_ref().is_some_and(Shells::busy)
    }

    /// O harness, o editor e todos os terminais.
    fn panes(&self) -> Vec<Pane> {
        std::iter::once(Pane::Harness).chain(self.editor.as_ref().map(|_| Pane::Editor)).chain(self.shell_ids().into_iter().map(Pane::Shell)).collect()
    }

    /// Pede ao harness para fechar. Se ele não sair, o `tick` encerra.
    fn close(&mut self) {
        if self.closing.is_none() {
            self.closing = Some(Instant::now());
            if self.ended.is_none() {
                self.harness.signal(sys::SIGTERM);
            }
        }
    }
}

/// A sala à vista e as outras.
fn rooms<'a>(room: &'a Room, others: &'a [Room]) -> impl Iterator<Item = &'a Room> {
    std::iter::once(room).chain(others)
}

/// A sala em que está a sessão `row`: pelo processo, pelo número da conversa ou, quando quem abre o Claude
/// é outro programa, pela pasta, se só uma pode ser.
fn room_of(others: &[Room], row: &Row, rows: &[Row]) -> Option<usize> {
    let by = |test: &dyn Fn(&&Room) -> bool| {
        let mut found = others.iter().filter(|room| room.panel.is_none()).filter(test);
        found.next().filter(|_| found.next().is_none()).map(|room| room.id)
    };
    let alone = rows.iter().filter(|other| other.dir == row.dir).count() == 1;
    by(&|room| room.harness.id() == row.pid)
        .or_else(|| by(&|room| room.talk.as_ref() == Some(&row.id)))
        .or_else(|| by(&|room| room.dir == row.dir).filter(|_| alone))
}

impl Session<'_> {
    // ---- entrar e sair da tela ----

    fn enter(&mut self) -> io::Result<()> {
        terminal::enable_raw_mode()?;
        sys::keyboard(Keyboard::Bytes);
        let look = title(&self.room.label) + &self.app.theme.cursor();
        let mut out = format!("\x1b[?1049h\x1b[2J{MOUSE_ON}{look}").into_bytes();
        out.extend(self.room.pane(self.room.typing).filter.apply());
        sys::write_out(&out)
    }

    /// Deixa o terminal como estava, inclusive o que um programa ligou e não teve tempo de desligar.
    fn leave(&mut self) -> io::Result<()> {
        let mut out = MOUSE_OFF.as_bytes().to_vec();
        if !self.lent {
            out.extend(self.room.pane(self.room.typing).filter.undo());
        }
        out.extend(CURSOR_BACK.as_bytes());
        out.extend(b"\x1b>\x1b[0 q\x1b[0m\x1b[?25h\x1b[?1049l");
        let written = sys::write_out(&out);
        terminal::disable_raw_mode()?;
        written
    }

    // ---- os programas ----

    /// Passa o teclado para quem estiver com ele depois de `change`: desfaz no terminal os ajustes de um e
    /// refaz os do outro.
    fn hand(&mut self, change: impl FnOnce(&mut Self)) {
        let mut out = self.room.pane(self.room.typing).filter.undo();
        self.tell(FOCUS_OUT);
        change(self);
        out.extend(self.room.pane(self.room.typing).filter.apply());
        if !self.lent {
            drop(sys::write_out(&out)); // se o terminal fechou, o loop percebe
        }
        self.tell(FOCUS_IN);
        self.dirty = true;
    }

    /// Avisa quem está com o teclado, se ele quiser saber.
    fn tell(&mut self, event: &[u8]) {
        let term = self.room.pane_mut(self.room.typing);
        if term.filter.wants_focus() {
            term.push(event);
            term.flush();
        }
    }

    /// O tema mudou: o cursor muda junto, e os programas que pediram para saber escolhem as cores de novo.
    fn new_theme(&mut self) {
        for room in std::iter::once(&mut self.room).chain(&mut self.others) {
            for pane in room.panes() {
                let term = room.pane_mut(pane);
                if term.filter.wants_scheme() {
                    term.push(self.app.theme.scheme());
                    term.flush();
                }
            }
        }
    }

    fn focus(&mut self, pane: Pane) {
        self.dirty |= std::mem::take(&mut self.room.on_side);
        if pane == self.room.typing {
            return;
        }
        self.hand(|session| session.room.typing = pane);
        if let (Pane::Shell(id), Some(shells)) = (pane, &mut self.room.shells) {
            shells.active = id;
        }
    }

    fn read(&mut self, id: usize, pane: Pane) -> bool {
        let here = id == self.room.id;
        let shown = here && self.room.area(&self.layout(), pane).is_some();
        let typing = here && self.room.typing == pane && !self.lent;
        // com um menu aberto, quem lê o teclado é ele
        let live = self.menu.is_none() && self.pop.is_none();
        let mut rooms = std::iter::once(&mut self.room).chain(&mut self.others);
        let Some(room) = rooms.find(|room| room.id == id) else { return false };
        let heard = room.pane_mut(pane).read(typing, FRAME, &self.app.theme, live);
        if heard.changed {
            room.info_at.get_or_insert(Instant::now() + INFO_WAIT);
            room.diff.iter_mut().for_each(Diff::touched);
            self.dirty |= shown;
        }
        if heard.asked {
            self.asked = Some((id, pane, Instant::now()));
        }
        // fora da vista, só o ponto do botão pode mudar
        if here && !shown && matches!(pane, Pane::Shell(_)) {
            self.dirty |= self.room.running != self.room.hidden_busy(&self.layout());
        }
        heard.changed
    }

    /// O resto da saída do harness, depois que ele terminou. Se fomos nós que pedimos, espera os processos
    /// dele que ainda estiverem salvando. Com outra sala na janela não espera nada: a tela pararia.
    fn drain(&mut self, id: usize) {
        let (start, last) = (Instant::now(), self.others.is_empty());
        loop {
            let changed = self.read(id, Pane::Harness);
            let Some(room) = self.room_mut(id) else { return };
            let asked = room.closing.is_some_and(|t| t.elapsed() < QUIT_WAIT);
            let wait = last && (asked || start.elapsed() < sys::LATE);
            if room.harness.closed || !changed && !wait {
                return;
            }
            if !changed {
                std::thread::sleep(Duration::from_millis(10));
            }
        }
    }

    // ---- as salas ----

    fn room_mut(&mut self, id: usize) -> Option<&mut Room> {
        std::iter::once(&mut self.room).chain(&mut self.others).find(|room| room.id == id)
    }

    /// Põe mais uma sala na janela, sem mostrar. O F7 volta à última que esteve à vista, e não a ela.
    fn add(&mut self, room: Room) -> usize {
        self.last += 1;
        self.others.insert(0, Room { id: self.last, ..room });
        self.last
    }

    /// Mostra a sala `id`. A que estava à vista continua trabalhando.
    fn go(&mut self, id: usize) {
        let Some(at) = self.others.iter().position(|room| room.id == id) else { return };
        self.let_go();
        self.hand(|session| {
            let next = session.others.remove(at);
            let before = std::mem::replace(&mut session.room, next);
            session.others.push(before);
        });
        self.pop = self.pop.take().filter(|pop| matches!(pop, Pop::Note(..) | Pop::New(_))); // o resto era da outra sala
        self.hover = Spot::None;
        drop(sys::write_out(title(&self.room.label).as_bytes()));
        self.reap(); // enquanto ela esteve fora da vista, ninguém olhou os terminais dela
    }

    /// As abas, na ordem em que as sessões abriram.
    fn strip(&self) -> Strip {
        let projects = || rooms(&self.room, &self.others).filter(|room| room.panel.is_none());
        let mut all: Vec<_> = projects().map(|room| (room.id, room.label.as_str())).collect();
        all.sort_unstable_by_key(|(id, _)| *id);
        let front = self.room.panel.is_some();
        let manager = rooms(&self.room, &self.others).any(|room| room.panel.is_some()).then_some(front);
        let at = if front { self.others.last().map_or(0, |room| room.id) } else { self.room.id };
        let (cols, look) = (self.size.0, self.buttons());
        let left = tabs_start(cols, look);
        Strip::new(&all, at, manager, buttons_start(cols, look).saturating_sub(left + 1), cols).moved(left)
    }

    /// O nome da sala na aba dela.
    fn name(&self, id: usize) -> String {
        let mut all: Vec<_> = rooms(&self.room, &self.others).filter(|room| room.panel.is_none()).collect();
        all.sort_unstable_by_key(|room| room.id);
        let labels: Vec<_> = all.iter().map(|room| room.label.as_str()).collect();
        all.iter().position(|room| room.id == id).map(|at| names(&labels).swap_remove(at)).unwrap_or_default()
    }

    fn click_tab(&mut self, hit: Hit) {
        match hit {
            Hit::Tab(id) | Hit::More(id) => self.go(id),
            // sem o botão na tela, a aba dele também leva de volta
            Hit::Manager if self.room.panel.is_none() || self.size.0 < MIN_MANAGER => self.swap(),
            Hit::Manager | Hit::Here => {}
            Hit::Close => self.open_pop(Pop::Close(self.room.id)),
            Hit::New => match config::resolve_dir(&self.app.config.base_dir) {
                Some(base) => {
                    let search = Search::new(base, &self.app.config.harness, self.app.config.show_hidden);
                    self.open_pop(Pop::New(Box::new(search.inside())));
                }
                None => self.note("A pasta base não existe. Troque em options, no menu.".into()),
            },
        }
    }

    /// Passa o projeto da sala `id` para a próxima cor, em todas as abas dele.
    fn recolor(&mut self, id: usize) {
        let Some(dir) = self.room_mut(id).map(|room| room.dir.clone()) else { return };
        let color = projects::next_color(&dir);
        let all = std::iter::once(&mut self.room).chain(&mut self.others);
        all.filter(|room| room.dir == dir).for_each(|room| room.color = color);
        self.dirty = true;
    }

    /// Abre uma sessão numa aba nova, com o comando `cmd`, e vai até ela.
    fn open_tab(&mut self, dir: &Path, cmd: &str) {
        match Room::project(self.app, dir, cmd, self.size, &self.modes) {
            Ok(room) => {
                let id = self.add(room);
                self.go(id);
            }
            Err(e) => self.note(format!("Não consegui abrir {}: {e}", self.app.label(dir))),
        }
    }

    /// Fecha a sala `id`. A última leva o devtator junto.
    fn close_room(&mut self, id: usize) {
        if self.others.is_empty() {
            self.quit();
        } else if let Some(room) = self.room_mut(id) {
            // a aba some na hora. O harness leva um segundo ou mais para salvar e sair, e termina fora da vista
            room.close();
            self.retire(id);
        }
    }

    /// O que a pessoa precisa saber antes de fechar a sala `id`.
    fn warnings(&self, id: usize) -> Vec<&'static str> {
        let room = rooms(&self.room, &self.others).find(|room| room.id == id);
        let claude = room.is_some_and(|room| room.claude);
        let editor = room.is_some_and(|room| room.editor.is_some());
        let busy = room.is_some_and(|room| room.shells.as_ref().is_some_and(Shells::busy));
        [
            (claude && talks::can_resume(&self.app.config.harness), "A conversa fica salva em \"continuar\"."),
            (editor, "O editor está aberto, e texto não salvo nele se perde."),
            (busy, "Há um comando rodando no terminal, e ele será encerrado."),
            (self.others.is_empty(), "É a última: o devtator fecha junto."),
        ]
        .into_iter()
        .filter_map(|(on, text)| on.then_some(text))
        .collect()
    }

    /// F7: do projeto para o gerente dele, e de volta.
    fn swap(&mut self) {
        if self.room.panel.is_some() {
            return self.others.last().map(|room| room.id).into_iter().for_each(|id| self.go(id));
        }
        match self.others.iter().find(|room| room.panel.is_some()).map(|room| room.id) {
            Some(id) => self.go(id),
            None => self.open_manager(),
        }
    }

    /// Abre o gerente da pasta da busca ou, se este projeto está fora dela, o do próprio projeto.
    fn open_manager(&mut self) {
        let claude = panel::claude(&self.app.config.harness);
        if !config::is_installed(claude) {
            return self.note(format!("{claude} não encontrado no PATH. O gerente é uma sessão do Claude Code."));
        }
        let dir = &self.room.dir;
        let base = config::resolve_dir(&self.app.config.base_dir).filter(|base| dir.starts_with(base));
        let scope = base.unwrap_or_else(|| dir.clone());
        if let Some(owner) = manager::covering(&panel::data(), dir) {
            return self.found(owner);
        }
        match Room::manager(self.app, &scope, None, self.size, &self.modes) {
            Ok(Some(room)) => {
                let id = self.add(room);
                self.go(id);
            }
            Ok(None) => manager::covering(&panel::data(), &scope).into_iter().for_each(|owner| self.found(owner)),
            Err(e) => self.note(format!("não consegui abrir o gerente: {e}")),
        }
    }

    /// O gerente desta pasta já existe, em outro terminal.
    fn found(&mut self, owner: Owner) {
        self.open_pop(Pop::Note(elsewhere(&owner), Some(owner)));
    }

    fn note(&mut self, text: String) {
        let text = if self.bring.is_some() { format!("{BRINGING} {text}") } else { text };
        self.open_pop(Pop::Note(text, None));
    }

    /// Pede a conversa do gerente ao outro terminal. Quem recebe ela é o `tick`.
    fn call(&mut self, owner: Owner) {
        match manager::call(&panel::data(), &owner.scope) {
            Ok(()) => {
                self.pop = Some(Pop::Note(BRINGING.into(), None));
                self.bring = Some(Bring { owner, since: Instant::now(), next: Instant::now() });
            }
            Err(e) => self.note(format!("não consegui chamar o gerente: {e}")),
        }
    }

    /// Olha se o outro terminal já soltou o gerente.
    fn bring(&mut self, mut bring: Bring) {
        let Bring { owner, since, .. } = &bring;
        match Room::manager(self.app, &owner.scope, Some(&owner.talk), self.size, &self.modes) {
            Ok(Some(room)) => {
                self.pop = None;
                let id = self.add(room);
                self.go(id);
            }
            Ok(None) if since.elapsed() < BRING_WAIT => {
                bring.next = Instant::now() + BRING_EVERY;
                self.bring = Some(bring);
            }
            Ok(None) => {
                manager::uncall(&panel::data(), &owner.scope);
                self.note("O outro terminal não respondeu. Feche o gerente por lá.".into());
            }
            Err(e) => self.note(format!("não consegui abrir o gerente: {e}")),
        }
    }

    /// Fecha o aviso. O gerente que estava vindo fica onde está, se a janela de lá ainda não fechou ele.
    fn close_note(&mut self) {
        if self.bring.as_ref().is_none_or(|bring| manager::uncall(&panel::data(), &bring.owner.scope)) {
            (self.pop, self.bring) = (None, None);
        }
    }

    /// Recebe a lista nova e o que o gerente pediu.
    fn hear(&mut self) {
        let here = self.room.panel.is_some();
        let rooms = std::iter::once(&mut self.room).chain(&mut self.others);
        let Some((id, panel)) = rooms.filter_map(|room| Some((room.id, room.panel.as_mut()?))).next() else { return };
        let asked = panel.manager.view.asks;
        let (changed, wishes) = panel.manager.receive();
        self.dirty |= changed && (here || asked != panel.manager.view.asks);
        for wish in wishes {
            match wish {
                Wish::Open(_) if self.quitting => {} // a janela já está fechando
                Wish::Open(ask) => self.open_asked(id, &ask),
                Wish::Leave => {
                    self.gave = true;
                    self.room_mut(id).into_iter().for_each(Room::close);
                }
            }
        }
    }

    /// Abre a sessão que o gerente pediu, sem tirar a conversa dele da frente.
    fn open_asked(&mut self, manager: usize, ask: &Ask) {
        let (talk, harness) = (manager::new_id(), self.app.config.harness.as_str());
        let harness = if talks::can_resume(harness) { harness } else { panel::claude(harness) };
        let harness = usage::watch(harness, &ask.dir, &self.app.theme);
        let cmd = sys::exec(&format!("{harness} --session-id {talk} -- {}", sys::quote(&ask.text)));
        let room = Room::open(self.app.label(&ask.dir), &ask.dir, &cmd, self.size, &self.modes);
        let done = room.map(|room| {
            let pid = room.harness.id();
            self.add(Room { talk: Some(talk.clone()), ..room });
            (talk, pid)
        });
        if let Some(panel) = self.room_mut(manager).and_then(|room| room.panel.as_ref()) {
            panel.manager.opened(ask, done.map_err(|e| e.to_string()));
        }
        self.dirty = true;
    }

    /// Vai até a sessão desta conversa, se ela está aberta nesta janela.
    fn visit(&mut self, talk: &str) {
        let rows = self.room.panel.iter().flat_map(|panel| &panel.manager.view.rows).cloned().collect::<Vec<_>>();
        let row = rows.iter().find(|row| row.id == talk);
        if let Some(id) = row.and_then(|row| room_of(&self.others, row, &rows)) {
            self.go(id);
        }
    }

    /// O harness da sala `id` terminou: ela fecha. Devolve o código dele se era a última.
    fn leave_room(&mut self, id: usize, status: ExitStatus) -> Option<ExitStatus> {
        self.drain(id);
        if self.others.is_empty() {
            return Some(status);
        }
        let room = self.room_mut(id)?;
        // ele quebrou: o que escreveu por último some junto com a sala
        let broke = (room.closing.is_none() && !status.success())
            .then(|| format!("{} fechou com erro. {}", room.label, room.harness.last_line()));
        self.retire(id);
        broke.into_iter().for_each(|text| self.note(text));
        None
    }

    /// Tira a sala `id` da janela, que tem outras. O que ainda roda nela termina em `ending`.
    fn retire(&mut self, id: usize) {
        if let Some(next) = self.others.last().map(|room| room.id).filter(|_| id == self.room.id) {
            self.go(next);
        }
        let Some(at) = self.others.iter().position(|room| room.id == id) else { return };
        let mut room = self.others.remove(at);
        self.pop = self.pop.take().filter(|pop| !matches!(pop, Pop::Close(asked) if *asked == id));
        self.asked = self.asked.filter(|asked| asked.0 != id);
        let shells = room.shells.take().into_iter().flat_map(Shells::into_terms);
        for shell in shells.chain(room.editor.take()) {
            shell.signal(sys::SIGHUP);
            self.ending.push((shell, Instant::now()));
        }
        self.gave &= room.panel.is_none();
        let Room { harness, panel, .. } = room;
        self.ending.push((harness, Instant::now()));
        drop(panel); // o gerente deixa a pasta
        sys::give_back();
        self.dirty = true;
    }

    /// O harness da sala `id` terminou com o editor aberto: o que não foi salvo segura a sala.
    fn hold(&mut self, id: usize, status: ExitStatus) -> bool {
        let here = id == self.room.id;
        let Some(room) = self.room_mut(id).filter(|room| room.editor.is_some() && room.closing.is_none()) else { return false };
        room.ended = Some(status);
        if here {
            self.show_left(Pane::Editor);
        } else {
            room.editor_open = true;
            if room.typing == Pane::Harness {
                room.typing = Pane::Editor;
            }
        }
        self.drain(id);
        true
    }

    /// As salas que só esperavam o editor, e ele fechou.
    fn released(&self) -> Vec<(usize, ExitStatus)> {
        let free = |room: &&Room| room.editor.is_none() || room.closing.is_some();
        rooms(&self.room, &self.others).filter(free).filter_map(|room| Some((room.id, room.ended?))).collect()
    }

    /// Tira da tela os terminais desta sala que terminaram, e o editor.
    fn reap(&mut self) {
        match self.room.editor.as_ref().map(Term::state) {
            Some(sys::State::Ended(_)) => self.end_editor(),
            Some(sys::State::Stopped) => self.room.pane(Pane::Editor).signal(sys::SIGCONT),
            Some(sys::State::Running) | None => {}
        }
        for id in self.room.shell_ids() {
            match self.room.pane(Pane::Shell(id)).state() {
                sys::State::Ended(_) => {
                    drop(self.end_shell(id));
                    sys::give_back(); // o histórico dele pode ter alguns megabytes
                }
                sys::State::Stopped => self.room.pane(Pane::Shell(id)).signal(sys::SIGCONT),
                sys::State::Running => {}
            }
        }
    }

    /// Ctrl+Z: pausa o harness e o devtator, e o shell volta. O `fg` continua daqui.
    fn suspend(&mut self) -> io::Result<()> {
        self.room.harness.signal(sys::SIGSTOP);
        self.leave()?;
        sys::write_out(TITLE_BACK.as_bytes())?;
        sys::pause();

        sys::write_out(TITLE_SAVE.as_bytes())?;
        self.enter()?;
        self.measure()?; // a janela pode ter mudado na pausa
        self.room.harness.signal(sys::SIGCONT);
        Ok(())
    }

    /// Lê o tamanho da janela e pede uma tela limpa.
    fn measure(&mut self) -> io::Result<()> {
        self.events.measuring();
        (self.size, self.stale, self.dirty) = (terminal::size()?, true, true);
        Ok(())
    }

    /// Fecha todas as salas.
    fn quit(&mut self) {
        self.quitting = true;
        self.room.close();
        self.others.iter_mut().for_each(Room::close);
    }

    // ---- o lado: diff e terminal ----

    fn open(&self) -> Open {
        let min = if self.app.config.diff_side_by_side { SIDE } else { MIN_SIDE };
        Open {
            diff: match self.room.panel {
                Some(_) => self.room.panel_open.then_some(MIN_SIDE),
                None => self.room.diff.as_ref().map(|_| min),
            },
            shell: self.room.shell_open,
            typing: matches!(self.room.typing, Pane::Shell(_)),
            shell_last: self.room.shell_last,
            split: self.room.split,
            bar: self.room.bar,
        }
    }

    fn layout(&self) -> Layout {
        layout(self.size, self.open())
    }

    /// Antes de mostrar o diff ou o terminal: a barra encostada numa ponta esconderia um dos dois.
    fn raise(&mut self, shell: bool) {
        self.room.shell_last = shell;
        if self.room.bar <= 0.0 || self.room.bar >= 1.0 {
            self.room.bar = HALF;
        }
        self.dirty = true;
    }

    /// Mostra o diff ou, com o gerente, a lista de sessões. Se já está à vista, fecha.
    fn toggle_side(&mut self) {
        let shown = self.layout().shows_diff();
        if self.room.panel.is_some() {
            (self.room.panel_open, self.room.on_side) = (!shown, false);
            self.raise(false);
            if !shown && !self.layout().shows_diff() {
                self.focus(self.room.left()); // o terminal, com o teclado, cobria a lista
            }
            return;
        }
        match self.room.diff.take() {
            Some(diff) if shown => {
                self.room.diff_dir = diff.dir().to_path_buf();
                diff.close();
                (self.room.on_side, self.dirty) = (false, true);
            }
            open => {
                self.room.diff = open.or_else(|| Diff::new(&self.room.diff_dir).ok());
                self.raise(false);
                if !self.layout().shows_diff() {
                    self.focus(self.room.left()); // o terminal, com o teclado, cobria o diff
                }
            }
        }
    }

    /// Abre o campo que troca a pasta do diff. Com o gerente, troca a lista pelo registro das mensagens.
    fn turn_side(&mut self) {
        if !self.layout().shows_diff() {
            self.toggle_side();
        }
        if let Some(panel) = &mut self.room.panel {
            panel.turn();
            self.dirty = true;
            return;
        }
        if self.layout().shows_diff() {
            self.open_pop(Pop::DiffPath(DiffPath::new(&self.room.dir)));
        }
    }

    fn open_diff(&mut self, dir: &Path) {
        if let Ok(new) = Diff::new(dir) {
            if let Some(old) = self.room.diff.replace(new) {
                old.close();
            }
            (self.room.diff_dir, self.dirty) = (dir.to_path_buf(), true);
        }
    }

    /// Mostra os terminais. Se já estão à vista, esconde, sem fechar.
    fn toggle_shell(&mut self) {
        if !self.layout().shows_shell() {
            return self.show_shell();
        }
        self.focus(self.room.left());
        (self.room.shell_open, self.dirty) = (false, true);
    }

    /// Mostra os terminais e passa o teclado para o último usado. Na primeira vez, abre o shell.
    fn show_shell(&mut self) {
        self.raise(true);
        if self.room.shells.is_none() {
            let at = layout(self.size, Open { shell: true, typing: true, ..self.open() });
            // a mesma margem de uma coluna do `Place`
            let size = at.shell.map_or((1, 1), |r| (r.width.saturating_sub(1), r.height));
            self.room.shells = Term::open(sys::SHELL, &self.room.dir, size, &self.modes).ok().map(Shells::new);
        }
        self.room.shell_open = self.room.shells.is_some();
        if self.room.shell_open {
            self.focus(self.room.active());
        }
    }

    /// Passa o teclado para o próximo terminal.
    fn next_shell(&mut self) {
        let shown = self.layout().shows_shell() && matches!(self.room.typing, Pane::Shell(_));
        match self.room.shells.as_ref().map(Shells::next) {
            Some(id) if shown => self.focus(Pane::Shell(id)),
            _ => self.show_shell(),
        }
    }

    /// Divide o espaço do terminal `id`. O novo abre na pasta em que ele está.
    fn split_shell(&mut self, id: Id, cut: Cut) {
        let old = self.room.pane(Pane::Shell(id));
        let dir = old.dir().unwrap_or_else(|| self.room.dir.clone());
        // o tamanho certo chega logo em seguida, pelo `fit`
        let Ok(term) = Term::open(sys::SHELL, &dir, old.size(), &self.modes) else { return };
        if let Some(shells) = &mut self.room.shells {
            let new = shells.split(id, cut, term);
            self.focus(Pane::Shell(new));
        }
        self.dirty = true;
    }

    /// Tira o terminal da tela. Devolve ele, para quem fecha pelo menu esperar ele terminar.
    fn end_shell(&mut self, id: Id) -> Option<Term> {
        let near = self.room.shells.as_mut()?.leave(id);
        if self.room.typing == Pane::Shell(id) {
            self.focus(near.map_or(self.room.left(), Pane::Shell)); // antes de sair: desfaz os ajustes dele
        }
        let term = self.room.shells.as_mut()?.take(id);
        if near.is_none() {
            (self.room.shells, self.room.shell_open) = (None, false);
        }
        // as linhas mudaram de número, e nada pode ficar apontando para quem saiu
        if matches!(self.grab, Grab::Pane(Pane::Shell(_)) | Grab::Select(_) | Grab::Bar | Grab::Line(_)) {
            self.let_go();
        }
        if matches!(&self.pop, Some(Pop::Shell(menu)) if menu.id == id) {
            self.pop = None;
        }
        let gone = (self.room.id, Pane::Shell(id));
        self.asked = self.asked.filter(|(room, pane, _)| (*room, *pane) != gone);
        (self.hover, self.dirty) = (Spot::None, true);
        term
    }

    fn close_shell(&mut self, id: Id) {
        if let Some(term) = self.end_shell(id) {
            term.signal(sys::SIGHUP);
            self.ending.push((term, Instant::now()));
        }
    }

    // ---- o editor ----

    /// Troca o harness pelo editor, e de volta. Nenhum dos dois fecha. Na primeira vez, abre o editor.
    fn toggle_editor(&mut self) {
        if self.room.area(&self.layout(), Pane::Editor).is_some() {
            if self.room.ended.is_none() {
                self.show_left(Pane::Harness);
            }
            return;
        }
        if self.room.editor.is_none() {
            let found = match editor::find() {
                Ok(found) => found,
                Err(missing) => return self.open_pop(Pop::Editor(editor::guide(&missing))),
            };
            let at = layout(self.size, Open { diff: None, shell: false, ..self.open() }).harness;
            let at = if self.layout().covered() { at } else { self.layout().harness };
            let cmd = editor::command(&self.app.theme, &found);
            match Term::open(&cmd, &self.room.dir, (at.width, at.height), &self.modes) {
                Ok(term) => {
                    self.room.editor = Some(term);
                    self.room.panel.iter().for_each(|panel| panel.manager.mark_editor(true));
                }
                Err(e) => return self.note(format!("Não consegui abrir o editor: {e}")),
            }
        }
        // em janela estreita, o diff ou a lista cobriria este lado
        if layout(self.size, Open { typing: false, ..self.open() }).covered() {
            self.room.panel_open = false;
            if let Some(diff) = self.room.diff.take() {
                self.room.diff_dir = diff.dir().to_path_buf();
                diff.close();
            }
        }
        self.show_left(Pane::Editor);
    }

    /// Instala o editor num terminal novo, com o progresso à vista. No fim ele vira um shell comum.
    fn install_editor(&mut self) {
        let Some(cmd) = editor::install() else { return };
        self.raise(true);
        let size = self.layout().shell.map_or((80, 24), |r| (r.width, r.height)); // o certo vem logo, pelo `fit`
        let term = match Term::open(&cmd, &self.room.dir, size, &self.modes) {
            Ok(term) => term,
            Err(e) => return self.note(format!("Não consegui abrir o terminal: {e}")),
        };
        match &mut self.room.shells {
            Some(shells) => shells.active = shells.split(shells.active, Cut::Below, term),
            None => self.room.shells = Some(Shells::new(term)),
        }
        self.room.shell_open = true;
        self.focus(self.room.active());
    }

    /// Mostra o harness ou o editor do lado esquerdo e passa o teclado para ele.
    fn show_left(&mut self, pane: Pane) {
        if matches!(self.grab, Grab::Pane(Pane::Harness | Pane::Editor)) {
            self.let_go();
        }
        self.room.editor_open = pane == Pane::Editor;
        self.focus(pane);
        self.dirty = true;
    }

    /// O editor terminou.
    fn end_editor(&mut self) {
        if matches!(self.grab, Grab::Pane(Pane::Editor)) {
            self.let_go();
        }
        self.room.editor_open = false;
        if self.room.typing == Pane::Editor {
            self.focus(Pane::Harness); // antes de sair: desfaz os ajustes dele
        }
        self.room.editor = None;
        self.room.panel.iter().for_each(|panel| panel.manager.mark_editor(false));
        let gone = (self.room.id, Pane::Editor);
        self.asked = self.asked.filter(|(room, pane, _)| (*room, *pane) != gone);
        self.dirty = true;
        sys::give_back();
    }

    // ---- desenho ----

    fn draw(&mut self, out: &mut Screen) -> io::Result<()> {
        let at = self.layout();
        if matches!(self.pop, Some(Pop::DiffPath(_))) && !at.shows_diff() {
            self.pop = None; // a janela encolheu e o diff saiu da vista
        }
        self.hurry = false;
        self.room.running = self.room.hidden_busy(&at);
        let place = self.room.place(&at);
        let look = self.buttons();
        let strip = self.strip();
        let closing = match self.pop {
            Some(Pop::Close(id)) => Some((self.name(id), self.warnings(id))),
            _ => None,
        };
        // o terminal mostra o quadro inteiro de uma vez, se souber fazer isso
        out.backend_mut().write_all(set_mode(2026, true).as_bytes())?;
        if std::mem::take(&mut self.stale) {
            out.resize(Rect::new(0, 0, self.size.0, self.size.1))?;
        }
        out.draw(|f| {
            let t = &self.app.theme;
            if let Some(open) = self.menu.as_ref().filter(|m| m.menu.covers()) {
                return open.menu.draw(f, t, "", open.eye);
            }
            if let Some(Pop::New(search)) = &mut self.pop {
                t.fill(f, f.area());
                return search.draw(f.buffer_mut(), t, &self.app.config, None, true);
            }
            let buf = f.buffer_mut();
            if t.paints {
                for cell in &mut buf.content {
                    (cell.fg, cell.bg) = (t.fg, t.bg);
                }
            }
            if let (true, Some(area)) = (at.shows_diff(), at.diff) {
                if let Some(diff) = &mut self.room.diff {
                    diff.draw(buf, t, Look::new(&self.app.config), area, self.hover == Spot::DiffPath);
                }
                if let Some(panel) = &mut self.room.panel {
                    panel.draw(buf, t, area, self.room.on_side, &|row, rows| room_of(&self.others, row, rows).is_some());
                }
            }
            if let Some(x) = at.split {
                draw_split(buf, t, x, at.harness, self.hover == Spot::Split || self.grab == Grab::Split);
            }
            if let Some(bar) = at.bar {
                draw_bar(buf, t, bar, self.hover == Spot::Bar || self.grab == Grab::Bar);
            }
            for (i, line) in place.lines.iter().enumerate() {
                let active = self.hover == Spot::Line(i) || self.grab == Grab::Line(i);
                match line.cut {
                    Cut::Side => draw_split(buf, t, line.rect.x, line.rect, active),
                    Cut::Below => draw_bar(buf, t, line.rect, active),
                }
            }
            for line in &place.lines {
                join(buf, line.rect, line.cut);
            }
            let typing = match self.room.typing {
                _ if self.room.on_side => at.diff,
                Pane::Harness | Pane::Editor => Some(at.harness),
                Pane::Shell(id) => place.panes.iter().find(|p| p.0 == id).map(|p| p.1),
            };
            if let Some(area) = typing {
                edge(buf, t, area);
            }
            let mut cursor = None;
            let shells = self.room.shells().map(|(id, term)| (Pane::Shell(id), term));
            let left = self.room.left();
            for (pane, term) in std::iter::once((left, self.room.pane(left))).chain(shells) {
                let area = match pane {
                    Pane::Shell(id) => place.pane(id),
                    _ => (!at.covered()).then_some(at.harness),
                };
                let Some(area) = area else { continue };
                term.draw(buf, t, area);
                let Some(spot) = cursor_in(term.screen(), area) else { continue };
                if pane == self.room.typing && !self.room.on_side {
                    cursor = Some(spot);
                } else {
                    buf[spot].set_bg(t.line); // apagado: o teclado está no outro
                }
            }
            if at.header {
                let head = Header {
                    strip: &strip,
                    color: &|id| {
                        let room = rooms(&self.room, &self.others).find(|room| room.id == id);
                        t.projects[room.map_or(0, |room| room.color)]
                    },
                    branch: self.room.branch.as_deref(),
                    look,
                    editor: self.room.area(&at, Pane::Editor).is_some(),
                    shell: at.shows_shell(),
                    side: at.shows_diff(),
                    menu: self.menu.is_some(),
                    hover: self.hover,
                };
                head.draw(buf, t);
            }
            if let Some(open) = &self.menu {
                t.dim(buf);
                let name = crate::search::harness_name(&self.app.config.harness);
                open.menu.draw(f, t, &name, open.eye);
            } else if let Some(Pop::Shell(menu)) = &self.pop {
                menu.draw(f, t);
            } else if let (Some(Pop::DiffPath(path)), Some(area)) = (&self.pop, at.diff) {
                path.draw(f, t, area);
            } else if let Some(Pop::Note(text, owner)) = &self.pop {
                match (owner, &self.bring) {
                    (Some(_), _) => draw_note(f, t, "gerente", text, &BRING_KEYS),
                    (_, Some(_)) => draw_note(f, t, "gerente", text, &[("esc", "desiste")]),
                    _ => draw_note(f, t, "aviso", text, &[("esc", "fecha")]),
                }
            } else if let Some(Pop::Editor(text)) = &self.pop {
                let keys: &[_] = if cfg!(unix) { &[("enter", "instala"), ("esc", "agora não")] } else { &[("esc", "fecha")] };
                draw_note(f, t, "editor", text, keys);
            } else if let Some((name, warnings)) = &closing {
                t.dim(f.buffer_mut());
                CloseBox::new(f.area(), warnings).draw(f, t, name);
            } else if let Some(cursor) = cursor {
                f.set_cursor_position(cursor);
            }
        })?;
        out.backend_mut().write_all(set_mode(2026, false).as_bytes())?;
        Write::flush(out.backend_mut())?;
        (self.dirty, self.drawn) = (false, Instant::now());
        Ok(())
    }

    /// O que os botões do header mostram agora.
    fn buttons(&self) -> Buttons {
        let away = self.others.iter().find_map(|room| room.panel.as_ref());
        Buttons {
            editor: self.app.config.editor || self.room.editor.is_some(),
            running: self.room.running,
            manager: self.room.panel.is_some(),
            asks: away.is_some_and(|panel| panel.manager.view.asks),
        }
    }

    /// Quando desenhar: já, ou depois de completar o intervalo entre quadros. None = nada a desenhar.
    fn draw_at(&self) -> Option<Instant> {
        let shell = self.room.shell_open && self.room.shells().any(|(_, term)| term.filter.sync);
        // o que a pessoa acabou de fazer não espera o quadro de um programa ficar pronto
        let wait = if !self.hurry && (self.room.pane(self.room.left()).filter.sync || shell) { SYNC_WAIT } else { FRAME };
        self.dirty.then(|| self.drawn + wait)
    }

    /// O tamanho que cada programa deve ter agora. O que está escondido fica com o que tinha.
    fn wanted(&self, pane: Pane) -> Option<(u16, u16)> {
        let at = self.layout();
        let area = if pane == self.room.left() { Some(at.harness) } else { self.room.area(&at, pane) };
        area.map(|r| (r.width, r.height))
    }

    /// Quando avisar um programa do tamanho novo.
    fn resize_at(&self, pane: Pane) -> Option<Instant> {
        let wait = if matches!(self.grab, Grab::Split | Grab::Bar | Grab::Line(_)) { RESIZE } else { Duration::ZERO };
        self.wanted(pane).and_then(|size| self.room.pane(pane).resize_at(size, wait))
    }

    /// Avisa os programas quando o espaço deles muda.
    fn fit(&mut self) {
        for pane in self.room.panes() {
            if self.resize_at(pane).is_some_and(|t| t <= Instant::now()) {
                if let Some(size) = self.wanted(pane) {
                    // o harness se redesenha sozinho; quem precisa é a saída que já passou no terminal
                    self.room.pane_mut(pane).resize(size, matches!(pane, Pane::Shell(_)));
                    self.dirty = true;
                }
            }
        }
    }

    // ---- o loop ----

    fn run(&mut self, out: &mut Screen) -> io::Result<ExitStatus> {
        loop {
            self.fit();
            if self.draw_at().is_some_and(|t| t <= Instant::now()) {
                self.draw(out)?;
            }
            self.lend(self.menu.is_some() || self.pop.is_some());
            let ready = self.wait()?;
            let waiting = self.dirty;

            for (id, pane) in ready.panes {
                self.read(id, pane);
                let room = rooms(&self.room, &self.others).find(|room| room.id == id);
                if let Some(shell) = room.filter(|_| pane != Pane::Harness).map(|room| room.pane(pane)) {
                    if shell.closed {
                        shell.signal(sys::SIGHUP); // quase sempre já saiu. O aviso de que terminou vem por sinal
                    }
                }
            }
            if ready.bell {
                self.dirty |= self.room.diff.as_mut().is_some_and(Diff::receive);
                self.hear();
            }
            if ready.signal || rooms(&self.room, &self.others).any(|room| room.harness.closed) {
                self.events.clear();
                if self.events.killed() {
                    self.quit();
                }
                // mesmo que o tamanho seja igual: ir e voltar depressa também estraga o que está na tela
                if self.events.resized() {
                    self.measure()?;
                }
                self.reap();
                let states: Vec<_> = rooms(&self.room, &self.others)
                    .filter(|room| room.ended.is_none()) // depois de recolhido, o número já não é dele
                    .map(|room| (room.id, room.harness.closed, room.harness.state()))
                    .collect();
                for (id, closed, state) in states {
                    match state {
                        sys::State::Ended(status) if self.hold(id, status) => {}
                        sys::State::Ended(status) => {
                            if let Some(status) = self.leave_room(id, status) {
                                return Ok(self.last_words(status));
                            }
                        }
                        sys::State::Stopped if id == self.room.id => self.suspend()?,
                        sys::State::Stopped => self.room_mut(id).into_iter().for_each(|room| room.harness.signal(sys::SIGCONT)),
                        sys::State::Running if closed => std::thread::sleep(Duration::from_millis(10)),
                        sys::State::Running => {}
                    }
                }
            }
            for (id, status) in self.released() {
                if let Some(status) = self.leave_room(id, status) {
                    return Ok(self.last_words(status));
                }
            }
            if ready.keys && self.menu.is_none() && self.pop.is_none() {
                self.read_keys()?;
            }
            // também quando o menu acabou de abrir ou a janela mudou: o crossterm guarda o aviso do
            // tamanho e, se uma tecla chega junto com ele, ela só aparece quando vier outra
            if self.menu.is_some() && (ready.keys || ready.signal) {
                self.menu_input()?;
            } else if self.pop.is_some() && (ready.keys || ready.signal) {
                self.pop_input()?;
            }
            // o que a tecla mudou no programa ainda vem; aqui é só o que mudou no devtator
            let ours = self.pop.is_some() || self.menu.is_some() || self.grab != Grab::None;
            self.hurry |= ready.keys && self.dirty && (ours || !waiting);
            self.tick();
        }
    }

    /// Uma aba fechada agora há pouco: depois daqui, ninguém mais encerraria um harness travado.
    fn last_words(&mut self, status: ExitStatus) -> ExitStatus {
        while !self.ending.is_empty() {
            self.end();
            std::thread::sleep(Duration::from_millis(10));
        }
        status
    }

    /// Cuida do que já saiu da tela e ainda está fechando. Quem não sai a tempo é encerrado.
    fn end(&mut self) {
        if self.ending.is_empty() {
            return;
        }
        let t = &self.app.theme;
        self.ending.retain_mut(|(term, since)| {
            term.read(false, FRAME, t, false); // sem ninguém lendo, ele pararia no meio do que escreve
            if since.elapsed() > QUIT_WAIT {
                term.signal(sys::SIGKILL);
            }
            !matches!(term.state(), sys::State::Ended(_))
        });
        if self.ending.is_empty() {
            sys::give_back();
        }
    }

    /// O que acontece com a passagem do tempo.
    fn tick(&mut self) {
        let now = Instant::now();
        if let Some(open) = self.menu.as_mut().filter(|m| !m.menu.covers()) {
            if now >= open.blink + BLINK {
                (open.eye, open.blink, self.dirty) = (!open.eye, now, true);
            }
        }
        if let Some(diff) = &mut self.room.diff {
            if diff.next().is_some_and(|t| t <= now) {
                diff.refresh();
            }
        }
        if self.bring.as_ref().is_some_and(|bring| bring.next <= now) {
            self.bring.take().into_iter().for_each(|bring| self.bring(bring));
        }
        if self.room.info_at.take_if(|t| *t <= now).is_some() && self.room.panel.is_none() {
            let branch = config::git_branch(&self.room.dir);
            self.dirty |= branch != self.room.branch;
            self.room.branch = branch;
        }
        self.end();
        for room in rooms(&self.room, &self.others) {
            if room.ended.is_none() && room.closing.is_some_and(|t| t.elapsed() > QUIT_WAIT) {
                room.harness.signal(sys::SIGKILL);
            }
        }
    }

    /// Espera teclas, saída dos programas, um sinal, o git ou a hora de fazer algo.
    /// Todo prazo daqui tem que sumir ou andar depois de atendido, senão o loop nunca dorme.
    fn wait(&mut self) -> io::Result<Ready> {
        let resize = self.room.panes().into_iter().filter_map(|pane| self.resize_at(pane)).min();
        let all = || rooms(&self.room, &self.others);
        let ending = !self.ending.is_empty() || all().any(|room| room.closing.is_some());
        let next = [
            self.draw_at(),
            resize,
            self.room.info_at,
            self.menu.as_ref().filter(|m| !m.menu.covers()).map(|m| m.blink + BLINK),
            self.room.diff.as_ref().and_then(Diff::next),
            self.bring.as_ref().map(|bring| bring.next),
            ending.then(|| Instant::now() + Duration::from_millis(200)),
        ];
        let wait = next.into_iter().flatten().min().map(|t| t.saturating_duration_since(Instant::now()));
        let panes: Vec<_> = all().flat_map(|room| room.panes().into_iter().map(|pane| (room.id, pane))).collect();
        let programs: Vec<_> = all().flat_map(|room| room.panes().into_iter().map(|pane| room.pane(pane).waits())).collect();
        let managers = all().filter_map(|room| room.panel.as_ref()?.manager.bell());
        let bells: Vec<_> = self.room.diff.iter().filter_map(Diff::bell).chain(managers).collect();
        let woke = self.events.wait(wait, &bells, &programs)?;
        let mut ready = Ready { keys: woke.keys, signal: woke.signal, bell: woke.bell, panes: Vec::new() };
        for ((id, pane), (read, write)) in panes.into_iter().zip(woke.programs) {
            if write {
                self.room_mut(id).into_iter().for_each(|room| room.pane_mut(pane).flush());
            }
            if read {
                ready.panes.push((id, pane));
            }
        }
        Ok(ready)
    }

    // ---- teclado e mouse ----

    fn read_keys(&mut self) -> io::Result<()> {
        let Some(typed) = sys::read_tty() else {
            self.quit(); // o terminal fechou
            return Ok(());
        };
        if self.room.typing == Pane::Harness && typed == [CTRL_Z] && self.room.harness.reads_ctrl_z() {
            return self.suspend();
        }
        let mut bytes = std::mem::take(&mut self.partial);
        bytes.extend(typed);
        // com o teclado em quem perguntou, a resposta já chega no lugar certo
        let typing = (self.room.id, self.room.typing);
        let asker = self.asked.filter(|(id, pane, when)| (*id, *pane) != typing && when.elapsed() < REPLY_WAIT);
        let late = self.app.theme.paints && ask::is_late();
        let (inputs, partial) = split_input(&bytes, asker.is_some() || late);
        self.partial = partial;
        for input in inputs {
            match input {
                Input::Keys(keys) => {
                    let used = self.side_keys(&keys);
                    if used < keys.len() {
                        self.press(&keys[used..]);
                    }
                }
                Input::Reply(bytes) if late && ask::is_color(&bytes) => {} // era do devtator
                Input::Reply(bytes) => {
                    let (id, pane) = asker.map_or(typing, |(id, pane, _)| (id, pane));
                    if let Some(term) = self.room_mut(id).map(|room| room.pane_mut(pane)) {
                        term.push(&bytes);
                        term.flush();
                    }
                }
                Input::Menu => self.open_menu(),
                Input::Side => self.toggle_side(),
                Input::Shell => self.toggle_shell(),
                Input::Manager => self.swap(),
                Input::Editor(_) if self.buttons().editor => self.toggle_editor(),
                Input::Editor(key) => self.press(key),
                // com o gerente são três lugares: a conversa, a lista e o terminal
                Input::Swap(_) if self.room.on_side && self.room.panel.is_some() && self.layout().shows_shell() => {
                    self.focus(self.room.active());
                }
                Input::Swap(_) if self.room.on_side => self.focus(self.room.typing),
                Input::Swap(_) if self.room.panel.is_some() && self.room.typing == self.room.left() && self.layout().shows_diff() => {
                    self.enter_side();
                }
                Input::Swap(key) => match (self.room.typing, &self.room.shells) {
                    (Pane::Shell(_), _) => self.focus(self.room.left()),
                    (_, Some(_)) => self.show_shell(),
                    (_, None) => self.press(key),
                },
                Input::Next(key) if self.room.shells.is_none() => self.press(key),
                Input::Next(_) => self.next_shell(),
                Input::ShellMenu(key) => match self.room.typing {
                    Pane::Shell(id) => self.open_shell_menu(id, None),
                    _ => self.press(key),
                },
                Input::Other => self.turn_side(),
                Input::Mouse(b, x, y, up) => self.mouse(b, x, y, up),
            }
        }
        Ok(())
    }

    /// Leva o teclado para a lista de sessões.
    fn enter_side(&mut self) {
        (self.room.on_side, self.dirty) = (true, true);
        self.room.panel.iter_mut().for_each(Panel::enter);
    }

    /// As teclas do lado, depois de um clique nele. Devolve quantas letras eram dele: o resto é do programa.
    fn side_keys(&mut self, keys: &[u8]) -> usize {
        let mut used = 0;
        while self.room.on_side && used < keys.len() {
            // segurar uma seta manda várias de uma vez, e cada uma começa com o seu ESC
            let rest = &keys[used..];
            let end = rest[1..].iter().position(|b| *b == 0x1b).map_or(rest.len(), |at| at + 1);
            if !self.side_key(&rest[..end]) {
                break;
            }
            used += end;
        }
        used
    }

    /// Uma tecla no diff ou na lista. Devolve false se ela é do programa.
    fn side_key(&mut self, key: &[u8]) -> bool {
        let room = &mut self.room;
        let used = if let Some(panel) = &mut room.panel {
            match panel.key(key) {
                Key::Other => false,
                Key::Used => true,
                Key::Back => {
                    self.focus(self.room.typing);
                    true
                }
                Key::Go(talk) => {
                    self.visit(&talk);
                    true
                }
            }
        } else if let Some(diff) = &mut room.diff {
            // sem nada selecionado o Ctrl+C também fica aqui: interromper o Claude ou um comando sem
            // querer seria pior
            if is_ctrl_c(key) {
                if let Some(text) = diff.selected() {
                    clipboard::copy(&text);
                }
                return true;
            }
            diff.key(key)
        } else {
            false
        };
        if used {
            self.dirty = true;
        } else if key != FOCUS_IN && key != FOCUS_OUT {
            // o aviso de que a janela ganhou ou perdeu o foco não é uma tecla
            (self.room.on_side, self.dirty) = (false, true);
        }
        used
    }

    /// Teclas para quem está com o teclado.
    fn press(&mut self, keys: &[u8]) {
        let shell = matches!(self.room.typing, Pane::Shell(_));
        let term = self.room.pane_mut(self.room.typing);
        // segurar a tecla manda várias de uma vez
        let erase = !keys.is_empty() && keys.iter().all(|k| *k == CTRL_BACKSPACE);
        // num programa aberto pelo shell (vim) a tecla é dele
        if erase && term.edits_line() && !(shell && term.busy()) {
            term.push(&if shell { sys::shell_erase_word() } else { ERASE_WORD }.repeat(keys.len()));
        } else {
            term.push(keys);
        }
        term.flush();
        let changed = term.look_back(0) | term.deselect();
        self.dirty |= changed;
    }

    /// O que está em (x, y). `press`: a divisão aceita uma coluna de erro.
    fn spot(&self, at: &Layout, x: u16, y: u16, press: bool) -> Spot {
        if at.header && y == 0 {
            let (cols, look) = (self.size.0, self.buttons());
            let button = buttons(cols, look).iter().find(|b| (b.3..b.3 + b.4).contains(&x)).map(|b| b.0);
            if x < editor_button(cols, look).1 {
                return Spot::Button(Button::Editor);
            }
            let tab = || self.strip().at(x).map_or(Spot::None, Spot::Tabs);
            return button.map_or_else(tab, Spot::Button);
        }
        let here = Position::new(x, y);
        let inside = |area: Option<Rect>| area.is_some_and(|r| r.contains(here));
        match () {
            _ if at.split.is_some_and(|s| x.abs_diff(s) <= press as u16) => Spot::Split,
            _ if inside(at.bar) => Spot::Bar,
            _ if inside(at.diff) => match &self.room.diff {
                Some(diff) if diff.on_path(x, y) => Spot::DiffPath,
                _ => Spot::Diff,
            },
            _ if inside(at.shell) => {
                let place = self.room.place(at);
                let line = place.line_at(here, press).map(Spot::Line);
                line.or(place.at(here).map(|id| Spot::Pane(Pane::Shell(id)))).unwrap_or(Spot::None)
            }
            _ if inside(self.room.area(at, self.room.left())) => Spot::Pane(self.room.left()),
            _ => Spot::None,
        }
    }

    fn mouse(&mut self, b: u16, x: u16, y: u16, up: bool) {
        let at = self.layout();
        let (moving, wheel) = (b & 32 != 0, b & 64 != 0);
        let press = !moving && !wheel && !up && b & 3 == 0;
        if moving && b & 3 == 3 {
            self.let_go(); // andou sem botão: o aviso de que soltou se perdeu
        }

        match self.grab {
            Grab::Pane(pane) => {
                self.pane_mouse(&at, pane, b, x, y, up);
                if up {
                    self.grab = Grab::None;
                }
                return;
            }
            Grab::Select(id) => {
                if up && !wheel {
                    self.let_go();
                } else if let Some(area) = self.room.area(&at, Pane::Shell(id)) {
                    self.room.pane_mut(Pane::Shell(id)).extend(area, x, y);
                }
                self.dirty = true;
                return;
            }
            Grab::Code => {
                if up && !wheel {
                    self.let_go();
                } else if let Some(diff) = &mut self.room.diff {
                    if wheel {
                        diff.wheel(x, y, b & 1 == 1);
                    }
                    diff.extend(x, y);
                }
                self.dirty = true;
                return;
            }
            Grab::None => {}
            grab => {
                match grab {
                    _ if up => self.grab = Grab::None,
                    Grab::Split => self.room.split = x as f32 / self.size.0.max(1) as f32,
                    Grab::Bar => self.drag_bar(&at, y),
                    Grab::Line(i) => {
                        let line = self.room.place(&at).lines.get(i).copied();
                        if let (Some(line), Some(shells)) = (line, &mut self.room.shells) {
                            shells.drag(i, line.at(x, y));
                        }
                    }
                    _ => {
                        if let Some(diff) = &mut self.room.diff {
                            diff.drag(y);
                        }
                    }
                }
                self.dirty = true;
                return;
            }
        }

        let spot = self.spot(&at, x, y, press);
        // no meio dos programas e do diff nada muda de cor: não vale um quadro novo
        let hover = if matches!(spot, Spot::Pane(_) | Spot::Diff) { Spot::None } else { spot };
        if hover != self.hover {
            (self.hover, self.dirty) = (hover, true);
        }
        if let Spot::Pane(Pane::Shell(id)) = spot {
            let here = Position::new(x, y);
            if !moving && !wheel && !up && b & 3 == 2 {
                self.focus(Pane::Shell(id));
                return self.open_shell_menu(id, Some(here));
            }
            // num programa que usa o mouse, só com o Ctrl
            let ours = !self.room.pane(Pane::Shell(id)).uses_mouse() || b & 16 != 0;
            if let (true, Some(area)) = (press && ours, self.room.area(&at, Pane::Shell(id))) {
                let clicks = self.tap(here);
                self.focus(Pane::Shell(id));
                self.room.pane_mut(Pane::Shell(id)).select(area, x, y, clicks);
                (self.grab, self.dirty) = (Grab::Select(id), true);
                return;
            }
        }
        if let Spot::Pane(pane) = spot {
            if !moving && !wheel && !up {
                self.grab = Grab::Pane(pane);
                self.focus(pane);
            }
            return self.pane_mouse(&at, pane, b, x, y, up);
        }
        if let (Spot::Tabs(hit @ (Hit::Tab(_) | Hit::Here)), true) = (spot, !moving && !wheel && !up && b & 3 == 2) {
            return self.recolor(if let Hit::Tab(id) = hit { id } else { self.room.id });
        }
        if press {
            let double = self.clicked.0 == spot && self.clicked.1.elapsed() < DOUBLE;
            self.clicked = (spot, Instant::now());
            self.dirty = true;
            match spot {
                Spot::Tabs(hit) => self.click_tab(hit),
                Spot::Button(Button::Menu) => self.open_menu(),
                Spot::Button(Button::Side) => self.toggle_side(),
                Spot::Button(Button::Manager) => self.swap(),
                Spot::Button(Button::Editor) => self.toggle_editor(),
                Spot::Button(Button::Shell) => self.toggle_shell(),
                Spot::Split => {
                    self.grab = Grab::Split;
                    if double {
                        self.room.split = if self.room.panel.is_some() { TALK } else { HALF };
                    }
                }
                Spot::Bar => {
                    self.grab = Grab::Bar;
                    if double {
                        self.room.bar = HALF;
                    }
                }
                Spot::Line(i) => {
                    self.grab = Grab::Line(i);
                    if let (true, Some(shells)) = (double, &mut self.room.shells) {
                        shells.halve(i);
                    }
                }
                Spot::DiffPath => self.turn_side(),
                Spot::Diff => {
                    self.room.on_side = true;
                    let clicks = self.tap(Position::new(x, y));
                    let panel = self.room.panel.as_mut();
                    if let Some(talk) = panel.and_then(|panel| panel.click(x, y, clicks)) {
                        return self.visit(&talk); // o clique não vale de novo para o diff que aparece ali
                    }
                    if let Some(diff) = &mut self.room.diff {
                        if diff.click(x, y) {
                            self.grab = Grab::Scroll;
                        } else if diff.select(x, y, clicks) {
                            self.grab = Grab::Code;
                        }
                    }
                }
                Spot::Pane(_) | Spot::None => {}
            }
        } else if wheel && matches!(spot, Spot::Diff | Spot::DiffPath) {
            self.room.diff.iter_mut().for_each(|diff| diff.wheel(x, y, b & 1 == 1));
            self.room.panel.iter_mut().for_each(|panel| panel.wheel(b & 1 == 1));
            self.dirty = true;
        }
    }

    /// Quantos cliques seguidos já foram no mesmo lugar, de 1 a 3.
    fn tap(&mut self, here: Position) -> u8 {
        let again = self.taps.0 == here && self.taps.2.elapsed() < DOUBLE;
        self.taps = (here, if again { self.taps.1 % 3 + 1 } else { 1 }, Instant::now());
        self.taps.1
    }

    /// O botão soltou, ou não importa mais. O que estava selecionado é copiado.
    fn let_go(&mut self) {
        let text = match std::mem::replace(&mut self.grab, Grab::None) {
            Grab::Select(id) => self.room.shells.as_mut().and_then(|s| s.get_mut(id)).and_then(Term::release),
            Grab::Code => self.room.diff.as_ref().and_then(Diff::selected),
            _ => return,
        };
        self.dirty = true;
        if let Some(text) = text {
            clipboard::copy(&text);
        }
    }

    fn pane_mouse(&mut self, at: &Layout, pane: Pane, b: u16, x: u16, y: u16, up: bool) {
        let Some(area) = self.room.area(at, pane) else { return };
        let term = self.room.pane_mut(pane);
        let scrolled = term.mouse(area, b, x, y, up);
        term.flush();
        self.dirty |= scrolled;
    }

    /// Encostada em cima, o terminal ocupa tudo e fica com o teclado. Embaixo, ele some e o teclado
    /// volta para o harness.
    fn drag_bar(&mut self, at: &Layout, y: u16) {
        let Some((diff, shell)) = at.diff.zip(at.shell) else { return };
        self.room.bar = bar_at(y.saturating_sub(diff.y), diff.height + 1 + shell.height);
        if self.room.bar <= 0.0 {
            self.focus(self.room.active());
        } else if self.room.bar >= 1.0 {
            self.focus(self.room.left());
        }
    }

    // ---- o menu ----

    /// Passa o teclado para o menu, que lê as teclas pelo crossterm, ou devolve para o programa.
    fn lend(&mut self, menu: bool) {
        let lent = menu && sys::PLAIN_KEYS;
        if lent != self.lent {
            let filter = &self.room.pane(self.room.typing).filter;
            let out = if lent { filter.undo() } else { filter.apply() };
            drop(sys::write_out(&out)); // se o terminal fechou, o loop percebe
            self.lent = lent;
        }
        sys::keyboard(if menu { Keyboard::Mouse } else { Keyboard::Bytes });
    }

    /// Abre o menu por cima. O harness continua trabalhando atrás dele.
    fn open_menu(&mut self) {
        let menu = Menu::new().with(self.room.panel.is_some());
        self.menu = Some(OpenMenu { menu, eye: true, blink: Instant::now() });
        // com o menu aberto, quem recebe o mouse é ele, inclusive o aviso de que o botão soltou
        self.let_go();
        (self.hover, self.dirty) = (Spot::None, true);
    }

    fn open_pop(&mut self, pop: Pop) {
        self.let_go();
        (self.pop, self.hover, self.dirty) = (Some(pop), Spot::None, true);
    }

    /// Abre o menu do terminal `id` em `at` ou, pelo teclado, junto do cursor dele.
    fn open_shell_menu(&mut self, id: Id, at: Option<Position>) {
        let layout = self.layout();
        let area = self.room.area(&layout, Pane::Shell(id));
        let (Some(shells), Some(whole), Some(area)) = (&self.room.shells, layout.shell, area) else { return };
        let term = self.room.pane(Pane::Shell(id));
        let at = at.or_else(|| cursor_in(term.screen(), area)).unwrap_or(area.as_position());
        let on = |item| match item {
            Item::Copy => term.has_selection(),
            Item::Paste => clipboard::can_read(),
            Item::Split(cut) => shells.can_split(id, cut, whole),
            Item::Zoom => shells.len() > 1,
            Item::Close => true,
        };
        let menu = ShellMenu::new(id, at, on, shells.zoom, term.busy());
        self.open_pop(Pop::Shell(menu));
    }

    fn pick(&mut self, id: Id, item: Item) {
        let term = self.room.pane_mut(Pane::Shell(id));
        match item {
            Item::Copy => {
                if let Some(text) = term.selected() {
                    clipboard::copy(&text);
                }
            }
            Item::Paste => {
                if let Some(text) = clipboard::read() {
                    let bytes = clipboard::as_typed(&text, term.screen().bracketed_paste());
                    self.press(&bytes);
                }
            }
            Item::Split(cut) => self.split_shell(id, cut),
            Item::Zoom => {
                if let Some(shells) = &mut self.room.shells {
                    shells.zoom = !shells.zoom;
                }
            }
            Item::Close => self.close_shell(id),
        }
    }

    /// Teclado e mouse do que está aberto por cima.
    fn pop_input(&mut self) -> io::Result<()> {
        // com zero, o `use-dev-tty` do crossterm nem olha o teclado
        while self.pop.is_some() {
            let Some(event) = ask::event(Duration::from_millis(1))? else { break };
            let diff = self.layout().diff.unwrap_or_default();
            self.dirty = true;
            match (&mut self.pop, event) {
                (Some(Pop::Shell(menu)), event) => {
                    let answer = match event {
                        Event::Key(key) if key.kind == KeyEventKind::Press => menu.key(key),
                        Event::Mouse(ev) => menu.mouse(ev, Rect::new(0, 0, self.size.0, self.size.1)),
                        _ => continue,
                    };
                    let id = menu.id;
                    match answer {
                        shell_menu::Answer::None => {}
                        shell_menu::Answer::Back => self.pop = None,
                        shell_menu::Answer::Pick(item) => {
                            self.pop = None;
                            self.pick(id, item);
                        }
                    }
                }
                (Some(Pop::DiffPath(path)), event) => {
                    let answer = match event {
                        Event::Key(key) if key.kind == KeyEventKind::Press => path.key(key),
                        Event::Mouse(ev) => path.mouse(ev, diff),
                        Event::Paste(text) => {
                            path.paste(&text);
                            continue;
                        }
                        _ => continue,
                    };
                    match answer {
                        diff_path::Answer::None => {}
                        diff_path::Answer::Back => self.pop = None,
                        diff_path::Answer::Open(dir) => {
                            self.pop = None;
                            self.open_diff(&dir);
                        }
                    }
                }
                // um aviso pode aparecer enquanto a pessoa digita: letra nenhuma fecha ele. Com o gerente vindo é só
                // o Esc, para um segundo Enter não desistir dele
                (Some(Pop::Note(_, owner)), event) => {
                    let coming = self.bring.is_some();
                    let enter = match event {
                        Event::Key(key) if key.kind != KeyEventKind::Press => continue,
                        Event::Key(key) if key.code == KeyCode::Esc => false,
                        Event::Key(key) if key.code == KeyCode::Enter && !coming => true,
                        Event::Mouse(ev) if matches!(ev.kind, MouseEventKind::Down(_)) && !coming => false,
                        _ => continue,
                    };
                    let owner = owner.take().filter(|_| enter);
                    self.close_note();
                    owner.into_iter().for_each(|owner| self.call(owner));
                }
                (Some(Pop::Editor(_)), event) => {
                    let install = match event {
                        Event::Key(key) if key.kind != KeyEventKind::Press => continue,
                        Event::Key(key) if key.code == KeyCode::Esc => false,
                        Event::Key(key) if key.code == KeyCode::Enter => true,
                        Event::Mouse(ev) if matches!(ev.kind, MouseEventKind::Down(_)) => false,
                        _ => continue,
                    };
                    self.pop = None;
                    if install {
                        self.install_editor();
                    }
                }
                (Some(Pop::New(search)), event) => {
                    let action = match event {
                        Event::Key(key) if key.kind != KeyEventKind::Press => continue,
                        Event::Key(key) if crate::is_ctrl_c(&key) => Action::Menu,
                        Event::Key(key) => search.key(key, &self.app.config),
                        Event::Mouse(ev) => search.mouse(ev, &self.app.config),
                        _ => continue,
                    };
                    match action {
                        Action::Open(Target::Project(dir, cmd)) => {
                            self.pop = None;
                            self.open_tab(&dir, &cmd);
                        }
                        Action::Menu => self.pop = None, // aqui o Esc desiste
                        _ => {}
                    }
                }
                (Some(Pop::Close(id)), event) => {
                    let id = *id;
                    let sure = match event {
                        Event::Key(key) if key.kind != KeyEventKind::Press => continue,
                        Event::Key(key) if key.code == KeyCode::Esc || crate::is_ctrl_c(&key) => false,
                        Event::Key(key) if key.code == KeyCode::Enter => true,
                        Event::Mouse(ev) if ev.kind == MouseEventKind::Down(MouseButton::Left) => {
                            let area = Rect::new(0, 0, self.size.0, self.size.1);
                            match CloseBox::new(area, &self.warnings(id)).click(Position::new(ev.column, ev.row)) {
                                Some(sure) => sure,
                                None => continue,
                            }
                        }
                        _ => continue,
                    };
                    self.pop = None;
                    if sure {
                        self.close_room(id);
                    }
                }
                (None, _) => {}
            }
        }
        Ok(())
    }

    fn menu_input(&mut self) -> io::Result<()> {
        let unsaved = rooms(&self.room, &self.others).any(|room| room.editor.is_some());
        let menu_button = buttons(self.size.0, self.buttons())[0];
        // com zero, o `use-dev-tty` do crossterm nem olha o teclado
        while let Some(event) = ask::event(Duration::from_millis(1))? {
            let Some(open) = &mut self.menu else { break };
            let answer = match event {
                Event::Key(key) if key.kind == KeyEventKind::Press => open.menu.key(key, &self.app.config),
                // o botão do header também fecha, se ele está à vista
                Event::Mouse(ev)
                    if ev.row == 0
                        && !open.menu.covers()
                        && ev.kind == MouseEventKind::Down(MouseButton::Left)
                        && (menu_button.3..menu_button.3 + menu_button.4).contains(&ev.column) =>
                {
                    Answer::Back
                }
                Event::Mouse(ev) => {
                    open.menu.mouse(ev, Rect::new(0, 0, self.size.0, self.size.1), &self.app.config)
                }
                _ => continue,
            };
            (open.eye, open.blink, self.dirty) = (true, Instant::now(), true);
            match answer {
                Answer::None => {}
                Answer::Back => self.menu = None,
                Answer::Quit if (unsaved || !self.others.is_empty()) && !open.menu.asked() => {
                    let all = self.others.len() + 1;
                    open.menu.ask(match (all, unsaved) {
                        (1, _) => "enter de novo sai sem salvar o editor".into(),
                        (_, false) => format!("enter de novo fecha as {all} sessões"),
                        (_, true) => format!("enter de novo fecha as {all} sessões sem salvar o editor"),
                    });
                }
                Answer::Quit => {
                    self.menu = None;
                    self.quit();
                }
                Answer::Changed(cfg) => {
                    let result = self.app.save(cfg);
                    open.menu.saved(result);
                    self.new_theme();
                }
            }
        }
        Ok(())
    }
}

#[derive(Default)]
struct Ready {
    keys: bool,
    signal: bool,
    /// O git ou a thread do gerente têm algo pronto.
    bell: bool,
    /// Quem escreveu, e em que sala.
    panes: Vec<(usize, Pane)>,
}

// ---- peças da tela ----

/// Onde o cursor do programa aparece, se ele está à vista.
fn cursor_in(screen: &vt100::Screen, area: Rect) -> Option<Position> {
    let (y, x) = screen.cursor_position();
    let spot = Position::new(area.x + x, area.y + y);
    (!screen.hide_cursor() && screen.scrollback() == 0 && area.contains(spot)).then_some(spot)
}

struct Header<'a> {
    strip: &'a Strip,
    /// A cor do projeto de uma sala.
    color: &'a dyn Fn(usize) -> Color,
    branch: Option<&'a str>,
    look: Buttons,
    /// O que está à vista: o botão fica aceso.
    editor: bool,
    shell: bool,
    side: bool,
    menu: bool,
    hover: Spot,
}

impl Header<'_> {
    fn draw(&self, buf: &mut Buffer, t: &Theme) {
        let cols = buf.area.width;
        let bar = Rect { height: 1, ..buf.area };
        for pos in bar.positions() {
            t.clear(&mut buf[pos]);
        }
        buf.set_style(bar, Style::new().bg(t.select));
        let paint = |buf: &mut Buffer, x: u16, width: u16, color: Color| {
            buf.set_style(Rect { x, y: 0, width, height: 1 }.intersection(bar), Style::new().bg(color));
        };

        let hover = if let Spot::Tabs(hit) = self.hover { Some(hit) } else { None };
        self.strip.draw(buf, t, hover, self.color);

        // a branch cabe inteira ou some
        let x = self.strip.end + 1;
        let room = buttons_start(cols, self.look).saturating_sub(x + 1) as usize;
        if let Some(branch) = self.branch.filter(|b| Span::raw(*b).width() <= room) {
            put(buf, x, 0, t.span(t.muted, branch.to_string()));
        }

        let (key, w) = editor_button(cols, self.look);
        let editor = (w > 0).then_some((Button::Editor, "editor", key, 0, w));
        for (id, name, key, x, w) in buttons(cols, self.look).into_iter().chain(editor) {
            let on = match id {
                Button::Editor => self.editor,
                Button::Shell => self.shell,
                Button::Side => self.side,
                Button::Menu => self.menu,
                Button::Manager => self.look.manager,
            };
            let back = match (on, self.hover == Spot::Button(id)) {
                (true, _) => t.accent,
                (false, true) => t.line,
                (false, false) => t.select,
            };
            put(buf, x + 1, 0, if on { t.strong(t.paper, name) } else { t.span(t.fg, name) });
            if name.starts_with('●') {
                put(buf, x + 1, 0, t.span(t.added, "●"));
            } else if name.starts_with('?') {
                put(buf, x + 1, 0, t.strong(t.warn, "?"));
            }
            let color = match (on, back == t.line) {
                (true, _) => t.soft_on(back),
                (_, true) => t.fg,
                _ => t.muted,
            };
            put(buf, (x + w).saturating_sub(1 + key.len() as u16), 0, t.span(color, key));
            paint(buf, x, w, back);
        }
    }
}

/// O que dizer antes de trazer um gerente que está em outro terminal.
pub fn elsewhere(owner: &Owner) -> String {
    let text = format!("O gerente de {} está aberto em outro terminal.", config::display(&owner.scope));
    let editor = if owner.editing(&panel::data()) { " O editor está aberto lá, e texto não salvo nele se perde." } else { "" };
    text + editor
}

/// As teclas do aviso que oferece trazer o gerente.
pub const BRING_KEYS: [(&str, &str); 2] = [("enter", "traz a conversa para cá"), ("esc", "deixa lá")];

/// Um aviso no meio da tela, com as teclas dele embaixo.
pub fn draw_note(f: &mut Frame, t: &Theme, title: &'static str, text: &str, keys: &[(&str, &str)]) {
    let area = f.area();
    let w = NOTE.min(area.width);
    let lines = wrap(text, w.saturating_sub(4) as usize, 6);
    let h = (lines.len() as u16 + 2).min(area.height);
    let rect = Rect { x: letters::center(area, w), y: (area.height - h) / 2, width: w, height: h };
    t.fill_box(f, rect);
    f.render_widget(t.panel(t.line).title_top(t.name(title)), rect);
    let buf = f.buffer_mut();
    for (y, line) in (rect.y + 1..rect.bottom().saturating_sub(1)).zip(lines) {
        put(buf, rect.x + 2, y, t.span(t.fg, line));
    }
    letters::blank(buf, t, Rect { y: rect.bottom(), height: 1, ..rect });
    put(buf, rect.x + 2, rect.bottom(), t.keys(keys));
}

/// A pergunta antes de fechar uma sessão. O desenho e o clique usam a mesma conta.
struct CloseBox {
    rect: Rect,
    lines: Vec<String>,
    cancel: Rect,
    close: Rect,
}

impl CloseBox {
    const CANCEL: &str = " cancelar ";
    const CLOSE: &str = " fechar ";

    fn new(area: Rect, warnings: &[&str]) -> Self {
        let w = NOTE.min(area.width);
        let mut lines: Vec<_> = warnings.iter().flat_map(|text| wrap(text, w.saturating_sub(4) as usize, 3)).collect();
        // em cima a pergunta e um espaço, embaixo um espaço e os botões
        let h = (lines.len() as u16 + 6 - lines.is_empty() as u16).min(area.height);
        lines.truncate(h.saturating_sub(6) as usize);
        let rect = Rect { x: letters::center(area, w), y: (area.height - h) / 2, width: w, height: h };
        let y = rect.bottom().saturating_sub(if h > 2 { 2 } else { 1 });
        let button = |right: u16, text: &str| {
            let width = text.len() as u16;
            Rect { x: right.saturating_sub(width), y, width, height: 1 }.intersection(area)
        };
        let close = button(rect.right().saturating_sub(2), Self::CLOSE);
        Self { rect, lines, cancel: button(close.x.saturating_sub(2), Self::CANCEL), close }
    }

    /// Some(true) fecha, Some(false) desiste. None = um clique no meio da caixa.
    fn click(&self, at: Position) -> Option<bool> {
        if self.close.contains(at) {
            return Some(true);
        }
        (self.cancel.contains(at) || !self.rect.contains(at)).then_some(false)
    }

    fn draw(&self, f: &mut Frame, t: &Theme, name: &str) {
        let rect = self.rect;
        t.fill_box(f, rect);
        f.render_widget(t.panel(t.line).title_top(t.name("fechar sessão")), rect);
        let buf = f.buffer_mut();
        let room = rect.width.saturating_sub(4) as usize;
        if rect.height > 3 {
            put(buf, rect.x + 2, rect.y + 1, t.bold(cut(&format!("Fechar {name}?"), room)));
        }
        for (y, line) in (rect.y + 3..).zip(&self.lines) {
            put(buf, rect.x + 2, y, t.span(t.fg, line.clone()));
        }
        put(buf, self.cancel.x, self.cancel.y, t.span(t.fg, Self::CANCEL));
        buf.set_style(self.cancel, Style::new().bg(t.select));
        put(buf, self.close.x, self.close.y, t.strong(t.paper, Self::CLOSE));
        buf.set_style(self.close, Style::new().bg(t.accent));
        let hint = Rect { y: rect.bottom(), height: 1, ..rect };
        letters::blank(buf, t, hint);
        put(buf, rect.x + 2, hint.y, t.keys(&[("enter", "fecha"), ("esc", "cancela")]));
    }
}

/// Cor de uma divisão: clara com o mouse em cima, e o puxador mais forte que a linha.
fn split_color(t: &Theme, active: bool, grip: bool) -> Color {
    match (active, grip) {
        (true, _) => t.accent,
        (false, true) => t.muted,
        (false, false) => t.line,
    }
}

/// A linha da divisão, com uma parte mais grossa no meio para mostrar que dá para arrastar.
fn draw_split(buf: &mut Buffer, t: &Theme, x: u16, body: Rect, active: bool) {
    let middle = body.y + body.height / 2;
    for y in body.y..body.bottom() {
        let grip = y.abs_diff(middle) <= 2;
        t.clear(&mut buf[(x, y)]);
        put(buf, x, y, t.span(split_color(t, active, grip), if grip { "┃" } else { "│" }));
    }
}

/// A mesma linha, deitada, entre o diff e o terminal.
fn draw_bar(buf: &mut Buffer, t: &Theme, bar: Rect, active: bool) {
    let middle = bar.x + bar.width / 2;
    for x in bar.x..bar.right() {
        let grip = (middle.saturating_sub(GRIP)..middle + GRIP).contains(&x);
        t.clear(&mut buf[(x, bar.y)]);
        put(buf, x, bar.y, t.span(split_color(t, active, grip), if grip { "━" } else { "─" }));
    }
    join(buf, bar, Cut::Below);
}

/// Acende as linhas em volta de quem está com o teclado.
fn edge(buf: &mut Buffer, t: &Theme, area: Rect) {
    let (left, right) = (area.x.wrapping_sub(1), area.right());
    let sides = (area.y..area.bottom()).flat_map(|y| [(left, y), (right, y)]);
    let ends = (area.x..area.right()).chain([left, right]).flat_map(|x| [(x, area.y.wrapping_sub(1)), (x, area.bottom())]);
    for at in sides.chain(ends) {
        let Some(cell) = buf.cell_mut(at) else { continue };
        if "│┃─━├┤┠┨┬┴┯┷┼".contains(cell.symbol()) {
            cell.set_fg(t.accent);
        }
    }
}

/// Emenda as pontas de uma linha com as que ela encosta.
fn join(buf: &mut Buffer, line: Rect, cut: Cut) {
    let (before, after) = match cut {
        Cut::Side => ((line.x, line.y.wrapping_sub(1)), (line.x, line.bottom())),
        Cut::Below => ((line.x.wrapping_sub(1), line.y), (line.right(), line.y)),
    };
    for (at, first) in [(before, true), (after, false)] {
        let Some(cell) = buf.cell_mut(at) else { continue };
        let joint = match (cut, cell.symbol(), first) {
            (Cut::Below, "│", true) => "├",
            (Cut::Below, "┃", true) => "┠",
            (Cut::Below, "│", false) => "┤",
            (Cut::Below, "┃", false) => "┨",
            (Cut::Below, "┤", true) | (Cut::Below, "├", false) => "┼",
            (Cut::Side, "─", true) => "┬",
            (Cut::Side, "━", true) => "┯",
            (Cut::Side, "─", false) => "┴",
            (Cut::Side, "━", false) => "┷",
            (Cut::Side, "┴", true) | (Cut::Side, "┬", false) => "┼",
            _ => continue,
        };
        cell.set_symbol(joint);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const NOTHING: Open = Open { diff: None, shell: false, typing: false, shell_last: false, split: HALF, bar: HALF };
    const DIFF: Open = Open { diff: Some(MIN_SIDE), ..NOTHING };
    const BOTH: Open = Open { shell: true, typing: true, ..DIFF };

    /// No diff ele copia. Se passasse para o Claude, o segundo fecharia a sessão.
    #[test]
    fn ctrl_c_em_todos_os_protocolos() {
        for yes in ["\x03", "\x03\x03", "\x1b[99;5u", "\x1b[99;5u\x1b[99;5u", "\x1b[99;133u", "\x1b[99;5:1u", "\x1b[1089::99;5u"] {
            assert!(is_ctrl_c(yes.as_bytes()), "{yes:?}");
        }
        for yes in ["\x1b[27;5;99~", "\x1b[27;5;99~\x1b[27;5;99~", "\x1b[27;69;99~"] {
            assert!(is_ctrl_c(yes.as_bytes()), "{yes:?}");
        }
        for no in ["\x1b[27;5;118~", "\x1b[27;6;99~", "\x1b[27;5~", "\x1b[5~", "\x1b[15;5~", "\x1b[27;5;99"] {
            assert!(!is_ctrl_c(no.as_bytes()), "{no:?}");
        }
        for no in ["c", "\x03c", "\x1b[99u", "\x1b[99;6u", "\x1b[99;1u", "\x1b[118;5u", "\x1b[A", "\x1b[I", "\x1b[99;5", "u"] {
            assert!(!is_ctrl_c(no.as_bytes()), "{no:?}");
        }
    }

    #[test]
    fn separa_mouse_teclas_e_atalhos() {
        let (out, rest) = split_input(b"ab\x1b[<35;10;4Mc\x1b[A\x1bOR\x1b[<0;1;1m\x1b[12~\x1bOS\x1b[15~\x1b[<0;5", false);
        let keys = |s: &[u8]| Input::Keys(s.to_vec());
        assert_eq!(
            out,
            [
                keys(b"ab"),
                Input::Mouse(35, 9, 3, false),
                keys(b"c\x1b[A"),
                Input::Side,
                Input::Mouse(0, 0, 0, true),
                Input::Menu,
                Input::Shell,
                Input::Swap(b"\x1b[15~"),
            ]
        );
        let new = split_input(b"\x1b[17~\x1b[1;2R\x1b[13;2~\x1b[15;2~\x1b[18~\x1b[19~", true).0;
        let want = [Input::ShellMenu(F6[0]), Input::Other, Input::Other, Input::Next(SHIFT_F5[0]), Input::Manager, Input::Editor(F8[0])];
        assert_eq!(new, want);
        assert_eq!(rest, b"\x1b[<0;5"); // completa na próxima leitura
        assert_eq!(split_input(b"\x1b", false).0, [keys(b"\x1b")]); // Esc sozinho não espera
    }

    #[test]
    fn separa_as_respostas_do_terminal() {
        let reply = |s: &[u8]| Input::Reply(s.to_vec());
        let keys = |s: &[u8]| Input::Keys(s.to_vec());
        let all = b"a\x1b[?64;1c\x1b[>65;1c\x1b[0nb\x1b]11;rgb:1e/1f/22\x1b\\\x1b[A\x1bP1+r54\x1b\\\x1b[?2031;2$y\x1b[3~\x1b[I";
        assert_eq!(
            split_input(all, true).0,
            [
                keys(b"a"),
                reply(b"\x1b[?64;1c"),
                reply(b"\x1b[>65;1c"),
                reply(b"\x1b[0n"),
                keys(b"b"),
                reply(b"\x1b]11;rgb:1e/1f/22\x1b\\"),
                keys(b"\x1b[A"),
                reply(b"\x1bP1+r54\x1b\\"),
                reply(b"\x1b[?2031;2$y"),
                keys(b"\x1b[3~\x1b[I"),
            ]
        );
        assert_eq!(split_input(all, false).0, [keys(all)]); // quem perguntou está com o teclado
        for half in [&b"\x1b[?64"[..], b"\x1b]11;rgb", b"\x1bP1+r\x1b"] {
            assert_eq!(split_input(half, true), (Vec::new(), half.to_vec()));
        }
        assert_eq!(split_input(b"\x1b[1", true).0, [keys(b"\x1b[1")]);
    }

    #[test]
    fn divide_a_tela() {
        let l = layout((100, 30), NOTHING);
        assert_eq!((l.harness, l.diff, l.shell), (Rect::new(0, 1, 100, 29), None, None));
        let l = layout((100, 30), DIFF);
        assert_eq!((l.harness.width, l.split, l.diff), (50, Some(50), Some(Rect::new(51, 1, 49, 29))));
        assert_eq!(layout((100, 30), Open { split: 0.0, ..DIFF }).harness.width, MIN_HARNESS);
        assert_eq!(layout((100, 30), Open { split: 1.0, ..DIFF }).diff.unwrap().width, MIN_SIDE);
        // lado a lado: passa da metade se precisar, e sem espaço cobre o harness
        let side = Open { diff: Some(SIDE), ..NOTHING };
        assert_eq!(layout((180, 30), side).diff.unwrap().width, 89);
        assert_eq!(layout((120, 30), side).diff.unwrap().width, SIDE);
        assert_eq!(layout((108, 30), side).split, None);
        // estreito: o diff cobre, e o harness não muda de tamanho
        let l = layout((60, 30), DIFF);
        assert_eq!((l.harness, l.diff, l.split), (Rect::new(0, 1, 60, 29), Some(Rect::new(0, 1, 60, 29)), None));
        assert!(l.covered() && !layout((60, 5), NOTHING).header);
    }

    #[test]
    fn diff_e_terminal_dividem_o_lado() {
        let area = |y, height| Some(Rect::new(51, y, 49, height));
        // um só usa o lado inteiro
        assert_eq!(layout((100, 30), Open { diff: None, ..BOTH }).shell, area(1, 29));
        let l = layout((100, 30), BOTH);
        assert_eq!((l.harness.width, l.diff, l.bar, l.shell), (50, area(1, 14), area(15, 1), area(16, 14)));
        // nas pontas, a barra continua à vista
        let up = layout((100, 30), Open { bar: 0.0, ..BOTH });
        assert_eq!((up.bar, up.shell, up.shows_diff()), (area(1, 1), area(2, 28), false));
        let down = layout((100, 30), Open { bar: 1.0, ..BOTH });
        assert_eq!((down.bar, down.diff, down.shows_shell()), (area(29, 1), area(1, 28), false));
        // no meio, os dois sempre têm o mínimo
        assert_eq!(layout((100, 30), Open { bar: 0.05, ..BOTH }).diff, area(1, MIN_DIFF_ROWS));
        assert_eq!(layout((100, 30), Open { bar: 0.98, ..BOTH }).shell, area(27, MIN_SHELL_ROWS));

        // baixo: só o último aberto, ou quem está com o teclado
        let low = Open { typing: false, ..BOTH };
        assert_eq!((layout((100, 12), low).diff, layout((100, 12), low).shell), (area(1, 11), None));
        assert_eq!(layout((100, 12), Open { shell_last: true, ..low }).shell, area(1, 11));
        assert_eq!(layout((100, 12), BOTH).shell, area(1, 11));
        // estreito: o teclado escolhe quem aparece
        let narrow = |open| layout((60, 30), open);
        assert!(narrow(BOTH).shows_shell() && !narrow(BOTH).shows_diff());
        assert!(narrow(low).shows_diff() && !narrow(low).shows_shell());
        assert!(!narrow(Open { diff: None, ..low }).covered());
        // nenhum tamanho quebra
        for (cols, rows) in (0..120).flat_map(|c| (0..40).map(move |r| (c, r))) {
            for bar in [0.0, 0.3, 1.0] {
                let l = layout((cols, rows), Open { bar, ..BOTH });
                let areas = [Some(l.harness), l.diff, l.bar, l.shell];
                assert!(areas.iter().flatten().all(|r| r.right() <= cols && r.bottom() <= rows), "{cols}x{rows} {l:?}");
            }
        }
    }

    #[test]
    fn barra_encosta_nas_pontas() {
        assert_eq!((bar_at(0, 29), bar_at(3, 29)), (0.0, 0.0));
        assert_eq!((bar_at(27, 29), bar_at(28, 29), bar_at(99, 29)), (1.0, 1.0, 1.0));
        for y in 4..27 {
            let bar = bar_at(y, 29);
            assert!(bar > 0.0 && bar < 1.0);
            let at = layout((100, 30), Open { bar, ..BOTH }).bar.unwrap().y - 1;
            assert_eq!(at, y.clamp(MIN_DIFF_ROWS, 28 - MIN_SHELL_ROWS)); // a barra fica embaixo do ponteiro
        }
    }

    /// A divisão em pé e a barra ficam acesas só do lado de quem está com o teclado.
    #[test]
    fn as_linhas_mostram_quem_tem_o_teclado() {
        let t = crate::theme::for_config(&config::Config::default()).0;
        let lit = |area: Rect| {
            let mut buf = Buffer::empty(Rect::new(0, 0, 100, 30));
            draw_split(&mut buf, &t, 50, Rect::new(0, 1, 50, 29), false);
            draw_bar(&mut buf, &t, Rect::new(51, 15, 49, 1), false);
            edge(&mut buf, &t, area);
            let on = |x, y| buf[(x, y)].fg == t.accent;
            // a divisão em cima, a divisão embaixo e a barra
            (on(50, 5), on(50, 25), on(80, 15), buf.content.iter().filter(|c| c.fg == t.accent).count())
        };
        assert_eq!(lit(Rect::new(0, 1, 50, 29)), (true, true, false, 29)); // o harness
        assert_eq!(lit(Rect::new(51, 1, 49, 14)), (true, false, true, 64)); // o diff
        assert_eq!(lit(Rect::new(51, 16, 49, 14)), (false, true, true, 64)); // o terminal
        assert_eq!(lit(Rect::new(0, 0, 100, 30)).3, 0); // sozinho não há linha em volta
    }

    #[test]
    fn header_em_qualquer_largura() {
        let t = crate::theme::for_config(&config::Config::default()).0;
        let text = |cols: u16, look: Buttons| -> String {
            let mut buf = Buffer::empty(Rect::new(0, 0, cols, 2));
            let head = Header {
                strip: &Strip::new(&[(0, "cliente/loja")], 0, look.manager.then_some(true), buttons_start(cols, look).saturating_sub(tabs_start(cols, look) + 1), cols)
                    .moved(tabs_start(cols, look)),
                color: &|_| t.projects[0],
                branch: Some("main"),
                look,
                editor: false,
                shell: true,
                side: false,
                menu: false,
                hover: Spot::None,
            };
            head.draw(&mut buf, &t);
            (0..cols).map(|x| buf[(x, 0)].symbol().to_string()).collect()
        };
        let plain = Buttons { editor: true, ..Buttons::default() };
        assert_eq!(
            text(100, plain),
            " editor F8   cliente/loja ×   +  main".to_string() + &" ".repeat(16) + " gerente F7   terminal F4   diff F3   menu F2  "
        );
        assert!(text(100, Buttons { running: true, ..plain }).contains(" ● terminal F4   diff F3 "));
        assert!(text(76, plain).starts_with(" editor F8   loja ×   + "), "{}", text(76, plain));
        assert!(text(50, plain).starts_with(" loja ×   + "), "{}", text(50, plain));
        assert!(text(60, plain).starts_with(" editor   loja ×   + "), "{}", text(60, plain));
        assert!(text(36, plain).starts_with(" loja ") && !text(36, plain).contains("gerente"));
        assert!(text(100, Buttons { asks: true, ..plain }).contains("  ? gerente F7   terminal F4 "));
        let manager = Buttons { manager: true, ..plain };
        assert!(text(100, manager).starts_with(" editor F8   gerente   "), "{}", text(100, manager));
        assert!(text(40, manager).starts_with(" gerente     terminal "), "{}", text(40, manager));
        assert!(text(100, manager).ends_with("  gerente F7   terminal F4   sessões F3   menu F2  "));
        for cols in 0..120 {
            for look in [plain, Buttons { running: true, asks: true, ..plain }, manager] {
                text(cols, look);
                let all = buttons(cols, look);
                assert!(cols < 46 || all[0].3 + all[0].4 < cols && all.is_sorted_by(|a, b| b.3 + b.4 < a.3), "{cols}");
            }
        }
        assert_eq!(title("cliente/loja"), "\x1b]2;loja · devtator\x07");
    }

    #[test]
    fn a_pergunta_antes_de_fechar() {
        let t = crate::theme::for_config(&config::Config::default()).0;
        let warnings = ["A conversa fica salva em \"continuar\".", "Há um comando rodando no terminal, e ele será encerrado."];
        for (w, h) in (0..80).flat_map(|w| (0..24).map(move |h| (w, h))) {
            for warnings in [&warnings[..], &[]] {
                let ask = CloseBox::new(Rect::new(0, 0, w, h), warnings);
                let mut out = Terminal::new(ratatui::backend::TestBackend::new(w, h)).unwrap();
                out.draw(|f| ask.draw(f, &t, "loja")).unwrap();
                if w < 24 || h < 3 {
                    continue; // aí ficam o Enter e o Esc
                }
                // o clique acerta o que está escrito
                let buf = out.backend().buffer();
                for (rect, text, sure) in [(ask.cancel, "cancelar", false), (ask.close, "fechar", true)] {
                    let shown: String = rect.positions().map(|at| buf[at].symbol()).collect();
                    assert_eq!(shown.trim(), text, "{w}x{h}");
                    assert!(rect.positions().all(|at| ask.click(at) == Some(sure)), "{w}x{h}");
                }
                let middle = Position::new(ask.rect.x + 1, ask.rect.y);
                assert_eq!(ask.click(middle), None);
                if ask.rect.x > 0 {
                    assert_eq!(ask.click(Position::new(0, 0)), Some(false));
                }
            }
        }
    }

    /// Quanto custa um quadro. `cargo test --release mede -- --ignored --nocapture`
    #[test]
    #[ignore = "só mede"]
    fn mede_o_quadro() {
        let area = Rect::new(0, 0, 180, 45);
        let (mut a, mut b) = (Buffer::empty(area), Buffer::empty(area));
        let t = crate::theme::for_config(&config::Config::default()).0;
        let time = |what: &str, f: &mut dyn FnMut()| {
            let start = Instant::now();
            (0..2000).for_each(|_| f());
            println!("{what:45} {:9.1} µs", start.elapsed().as_secs_f64() * 1e6 / 2000.0);
        };
        let head = Header {
            strip: &Strip::new(&[(0, "cliente/loja"), (1, "site"), (2, "api")], 0, None, 120, 180),
            color: &|_| t.projects[0],
            branch: Some("main"),
            look: Buttons::default(),
            editor: true,
            shell: true,
            side: true,
            menu: false,
            hover: Spot::None,
        };
        time("header", &mut || head.draw(&mut a, &t));
        time("divisão", &mut || draw_split(&mut a, &t, 90, Rect::new(0, 1, 90, 44), false));
        time("barra", &mut || draw_bar(&mut a, &t, Rect::new(91, 22, 89, 1), false));
        time("comparar com o quadro anterior", &mut || drop(a.diff(&b)));
        time("limpar o quadro", &mut || b.reset());
        time("apagar atrás do menu", &mut || t.dim(&mut b));
    }
}
