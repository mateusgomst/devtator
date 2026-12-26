//! A pergunta das cores ao terminal de verdade. Ver docs/specs/14-temas.md
//!
//! Ela é feita uma vez, na hora em que um tema precisa. O que a pessoa digitar durante a espera não se
//! perde, e uma resposta que chega depois do prazo não vira texto na busca.

use std::collections::VecDeque;
use std::io;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use ratatui::crossterm::event::{self, Event, KeyCode, KeyEvent, KeyModifiers};

use crate::sys;

/// Quanto esperar pelas respostas.
const WAIT: Duration = Duration::from_millis(100);
/// Até quando uma resposta atrasada ainda pode chegar.
const LATE: Duration = Duration::from_secs(5);

/// Há um terminal de verdade para responder. Nos testes e no `--uso`, não.
static READY: AtomicBool = AtomicBool::new(false);
static STATE: Mutex<State> = Mutex::new(State { late: None, inside: false, typed: VecDeque::new() });

struct State {
    /// Quando a espera acabou sem todas as respostas.
    late: Option<Instant>,
    /// O que chega agora é o meio de uma resposta.
    inside: bool,
    /// O que a pessoa digitou durante a espera.
    typed: VecDeque<KeyEvent>,
}

fn state() -> MutexGuard<'static, State> {
    STATE.lock().unwrap_or_else(PoisonError::into_inner)
}

pub fn ready() {
    READY.store(true, Ordering::Relaxed);
}

/// Faz as perguntas e devolve o que o terminal respondeu.
pub fn terminal(questions: &str) -> Vec<u8> {
    if !READY.load(Ordering::Relaxed) {
        return Vec::new();
    }
    let mut end = Instant::now() + WAIT;
    let (mut heard, mut parts) = (Vec::new(), Heard::default());
    sys::with_replies(|| {
        // a última pergunta todo terminal responde: depois dela não há mais o que esperar
        if sys::write_out(format!("{questions}\x1b[c").as_bytes()).is_err() {
            return;
        }
        while let Some(left) = end.checked_duration_since(Instant::now()) {
            let Some(bytes) = sys::read_within(left) else { break };
            heard.extend(bytes);
            parts = split(&heard);
            if parts.done && (parts.background || sys::REPLY_GAP.is_zero()) {
                break;
            } else if parts.done {
                end = end.min(Instant::now() + sys::REPLY_GAP);
            }
        }
    });
    let missing = !parts.done || !parts.background && !sys::REPLY_GAP.is_zero();
    let mut state = state();
    state.late = missing.then(Instant::now);
    state.inside = parts.cut;
    state.typed.extend(parts.typed);
    heard
}

/// O próximo evento para as telas do devtator. None se nada chegou em `wait`, ou se o que chegou era só
/// uma resposta atrasada.
pub fn event(wait: Duration) -> io::Result<Option<Event>> {
    if let Some(key) = state().typed.pop_front() {
        return Ok(Some(Event::Key(key)));
    }
    if !event::poll(wait)? {
        return Ok(None);
    }
    let event = sys::read_event()?;
    Ok((!state().eats(&event)).then_some(event))
}

/// Uma resposta de cor ainda pode chegar?
pub fn is_late() -> bool {
    state().late.is_some_and(|when| when.elapsed() < LATE)
}

/// A resposta de uma pergunta de cor.
pub fn is_color(reply: &[u8]) -> bool {
    [&b"\x1b]4;"[..], b"\x1b]10;", b"\x1b]11;"].iter().any(|start| reply.starts_with(start))
}

impl State {
    /// Este evento é um pedaço de uma resposta atrasada? O crossterm entrega ela como teclas: Alt+`]`, o
    /// texto, e Alt+`\` ou Ctrl+G no fim.
    fn eats(&mut self, event: &Event) -> bool {
        let Event::Key(key) = event else { return false };
        if self.late.is_none_or(|when| when.elapsed() >= LATE) {
            (self.late, self.inside) = (None, false);
            return false;
        }
        let starts = key.code == KeyCode::Char(']') && key.modifiers.contains(KeyModifiers::ALT);
        if !self.inside && !starts {
            return false;
        }
        let ctrl_g = key.code == KeyCode::Char('g') && key.modifiers.contains(KeyModifiers::CONTROL);
        self.inside = !(ctrl_g || key.code == KeyCode::Char('\\'));
        true
    }
}

/// O que chegou durante a espera.
#[derive(Default)]
struct Heard {
    /// A última resposta e a do fundo já chegaram.
    done: bool,
    background: bool,
    /// A última resposta ficou pela metade.
    cut: bool,
    typed: Vec<KeyEvent>,
}

/// Separa as respostas do que a pessoa digitou. Setas e outras teclas que mandam sequências ficam de
/// fora: elas não têm o que fazer antes de a tela aparecer.
fn split(bytes: &[u8]) -> Heard {
    let (mut out, mut text, mut i) = (Heard::default(), Vec::new(), 0);
    while i < bytes.len() {
        let rest = &bytes[i..];
        let len = match rest {
            [0x1b, b'[', ..] => rest[2..].iter().position(|b| (0x40..=0x7e).contains(b)).map(|n| n + 3),
            [0x1b, b']' | b'P', ..] => {
                (2..rest.len()).find(|n| rest[*n] == 0x07 || rest[*n] == b'\\' && rest[n - 1] == 0x1b).map(|n| n + 1)
            }
            [0x1b, ..] => Some(rest.len().min(2)),
            [key, ..] => {
                text.push(*key);
                Some(1)
            }
            [] => break,
        };
        let Some(len) = len else {
            out.cut = rest.starts_with(b"\x1b]");
            break;
        };
        out.done |= rest.starts_with(b"\x1b[?") && rest[len - 1] == b'c';
        out.background |= rest.starts_with(b"\x1b]11;");
        i += len;
    }
    out.typed = String::from_utf8_lossy(&text).chars().filter_map(key).collect();
    out
}

fn key(c: char) -> Option<KeyEvent> {
    Some(match c {
        '\r' => KeyCode::Enter.into(),
        '\t' => KeyCode::Tab.into(),
        '\x7f' => KeyCode::Backspace.into(),
        '\x03' => KeyEvent::new(KeyCode::Char('c'), KeyModifiers::CONTROL),
        c if c.is_control() => return None,
        c => KeyCode::Char(c).into(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const BACK: &str = "\x1b]11;rgb:1e1e/1f1f/2222\x1b\\";

    #[test]
    fn separa_as_respostas_do_que_foi_digitado() {
        let heard = split(format!("lo{BACK}ç\x1b[A\x1b]10;rgb:d4/d6/da\x07j\r\x1b[?62;22c").as_bytes());
        let keys: Vec<KeyCode> = heard.typed.iter().map(|k| k.code).collect();
        assert_eq!(keys, [KeyCode::Char('l'), KeyCode::Char('o'), KeyCode::Char('ç'), KeyCode::Char('j'), KeyCode::Enter]);
        assert!(heard.done && heard.background && !heard.cut);

        // pela metade em qualquer ponto: nada da resposta vira texto
        for n in 1..BACK.len() {
            let heard = split(&BACK.as_bytes()[..n]);
            assert!(heard.typed.is_empty() && !heard.done, "{n}");
        }
        assert!(split(&BACK.as_bytes()[..9]).cut);
        assert!(split(b"\x1b[?62;c").done && !split(b"\x1b[?62;c").background);
    }

    #[test]
    fn resposta_atrasada_nao_vira_texto() {
        let press = |c: char, held: KeyModifiers| Event::Key(KeyEvent::new(KeyCode::Char(c), held));
        // o que o crossterm entrega para `ESC ] 1 1 ; r g b ESC \`
        let reply = || {
            let text = "11;rgb".chars().map(|c| press(c, KeyModifiers::NONE));
            std::iter::once(press(']', KeyModifiers::ALT)).chain(text)
        };
        let mut state = State { late: Some(Instant::now()), inside: false, typed: VecDeque::new() };
        for end in [press('\\', KeyModifiers::ALT), press('g', KeyModifiers::CONTROL)] {
            assert!(!state.eats(&press('a', KeyModifiers::NONE)));
            assert!(reply().all(|event| state.eats(&event)) && state.eats(&end));
        }
        assert!(!state.eats(&press('b', KeyModifiers::NONE)));

        // a espera acabou no meio dela
        state.inside = true;
        assert!(state.eats(&press('2', KeyModifiers::NONE)) && state.eats(&press('\\', KeyModifiers::ALT)));
        assert!(!state.eats(&press('2', KeyModifiers::NONE)));

        // todas chegaram no prazo: nada é engolido
        state.late = None;
        assert!(!reply().any(|event| state.eats(&event)));
    }
}
