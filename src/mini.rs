//! A miniatura do devtator na tela de opções: um exemplo da parte onde a opção age, nas cores do tema.
//!
//! É só um desenho, com texto fixo: nenhum programa roda e nenhuma pasta é lida. Mostra o mínimo para a
//! mudança aparecer.

use ratatui::buffer::Buffer;
use ratatui::layout::{Position, Rect};
use ratatui::style::Style;
use ratatui::text::Span;
use ratatui::widgets::Widget;

use crate::config::{self, Config, HARNESSES};
use crate::diff::Sample;
use crate::letters::put_in as put;
use crate::search::harness_name;
use crate::theme::{Theme, truncate};

/// A parte do devtator que aparece.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Part {
    Search,
    Harness,
    /// Harness e diff juntos.
    Session,
    Diff,
    /// A conversa com o gerente de sessões.
    Manager,
}

/// Menos que isso, o harness não cabe ao lado do diff.
const MIN_BOTH: u16 = 48;

/// A linha `y` de `area`, se ela existe.
fn row(area: Rect, y: u16) -> Rect {
    Rect { y: area.y + y, height: 1, ..area }.intersection(area)
}

/// Dentro da moldura.
fn inside(area: Rect) -> Rect {
    Rect { x: area.x + 1, y: area.y + 1, width: area.width.saturating_sub(2), height: area.height.saturating_sub(2) }
}

/// Onde ficam o harness e o diff, embaixo do header.
fn panes(part: Part, area: Rect) -> (Option<Rect>, Option<Rect>) {
    let area = inside(area);
    let body = Rect { y: area.y + 1, height: area.height.saturating_sub(1), ..area };
    match part {
        Part::Search => (None, None),
        Part::Harness | Part::Manager => (Some(body), None),
        Part::Session if body.width >= MIN_BOTH => {
            let width = body.width * 2 / 5;
            let x = body.x + width + 1;
            (Some(Rect { width, ..body }), Some(Rect { x, width: body.right() - x, ..body }))
        }
        Part::Session | Part::Diff => (None, Some(body)),
    }
}

/// A parte em que o clique caiu, para ir às opções dela.
pub fn part_at(part: Part, area: Rect, at: Position) -> Option<Part> {
    if part == Part::Manager {
        return None; // a conversa dele não é o harness do projeto
    }
    let (harness, diff) = panes(part, area);
    let hit = |pane: Option<Rect>| pane.is_some_and(|r| r.contains(at));
    if hit(harness) { Some(Part::Harness) } else { hit(diff).then_some(Part::Diff) }
}

pub fn draw(buf: &mut Buffer, t: &Theme, cfg: &Config, part: Part, sample: &Sample, area: Rect) {
    t.panel(t.line).render(area, buf);
    if part == Part::Search {
        return search(buf, t, cfg, inside(area));
    }
    let (left, right) = panes(part, area);
    header(buf, t, inside(area), if part == Part::Manager { "gerente" } else { "loja" }, cfg.editor, right.is_some());
    if let Some(area) = left {
        match part {
            Part::Manager => manager(buf, t, cfg, area),
            _ => harness(buf, t, cfg, area, part == Part::Harness),
        }
    }
    if let Some(area) = right {
        put(buf, area, 1, 1, t.bold(Sample::NAME));
        let code = Rect { y: area.y + 3, height: area.height.saturating_sub(3), ..area };
        sample.draw(buf, t, cfg, part == Part::Diff, code);
    }
    if let (Some(left), Some(_)) = (left, right) {
        for y in left.y..left.bottom() {
            buf[(left.right(), y)].set_symbol("│").set_fg(t.line);
        }
    }
}

fn header(buf: &mut Buffer, t: &Theme, area: Rect, name: &'static str, editor: bool, diff: bool) {
    let bar = row(area, 0);
    buf.set_style(bar, Style::new().bg(t.select));
    let left = if editor { 9 } else { 0 };
    if editor {
        put(buf, area, 1, 0, t.span(t.fg, "editor"));
    }
    put(buf, area, left + 1, 0, t.strong(t.paper, name));
    buf.set_style(Rect { x: area.x + left, width: name.len() as u16 + 2, ..bar }.intersection(bar), Style::new().bg(t.projects[0]));
    if name == "gerente" {
        return; // nele não há diff
    }
    let x = area.width.saturating_sub(7);
    put(buf, area, x, 0, if diff { t.strong(t.paper, " diff ") } else { t.span(t.fg, " diff ") });
    if diff {
        buf.set_style(Rect { x: area.x + x, width: 6, ..bar }.intersection(bar), Style::new().bg(t.accent));
    }
}

/// `alone`: ele é o assunto. Mostra o nome dele e, se a opção é pedir permissão, a pergunta.
fn harness(buf: &mut Buffer, t: &Theme, cfg: &Config, area: Rect, alone: bool) {
    let preset = config::preset(&cfg.harness);
    let asks = alone && preset.is_some_and(|(_, free)| !free);
    let mut lines: Vec<Vec<Span>> = Vec::new();
    if alone {
        let name = preset.map_or_else(|| harness_name(&cfg.harness), |(i, _)| HARNESSES[i].0.to_string());
        lines.extend([vec![t.bold(name)], vec![]]);
    }
    lines.extend([
        vec![t.span(t.muted, "> "), t.span(t.fg, "arruma o frete")],
        vec![],
        vec![t.span(if asks { t.fg } else { t.ok }, "● "), t.span(t.fg, "frete.ts")],
    ]);
    match asks {
        true => lines.extend([
            vec![],
            vec![t.bold("  Posso mudar frete.ts?")],
            vec![t.strong(t.accent, "  › sim")],
            vec![t.span(t.fg, "    não")],
        ]),
        false => lines.push(vec![t.span(t.muted, "  1 linha nova")]),
    }
    talk(buf, t, area, lines);
}

/// O modelo dele e, se a opção é pedir o ok, a pergunta antes de mandar a mensagem.
fn manager(buf: &mut Buffer, t: &Theme, cfg: &Config, area: Rect) {
    let asks = !cfg.manager_skip_permissions;
    let mut lines = vec![
        vec![t.bold(truncate(&cfg.manager_model, area.width.saturating_sub(2) as usize))],
        vec![],
        vec![t.span(t.muted, "> "), t.span(t.fg, "avise a loja da API nova")],
        vec![],
    ];
    match asks {
        true => lines.extend([
            vec![t.span(t.fg, "● "), t.bold("Posso avisar a loja?")],
            vec![t.strong(t.accent, "  › sim")],
            vec![t.span(t.fg, "    não")],
        ]),
        false => lines.push(vec![t.span(t.ok, "● "), t.span(t.fg, "avisei a loja")]),
    }
    talk(buf, t, area, lines);
}

/// A conversa, com a caixa de texto embaixo.
fn talk(buf: &mut Buffer, t: &Theme, area: Rect, lines: Vec<Vec<Span<'static>>>) {
    let bottom = area.height.saturating_sub(2);
    for (y, line) in (1..bottom).zip(lines) {
        put(buf, area, 1, y, line);
    }
    put(buf, area, 0, bottom, t.span(t.line, "─".repeat(area.width as usize)));
    put(buf, area, 1, bottom + 1, t.span(t.fg, "> █"));
}

fn search(buf: &mut Buffer, t: &Theme, cfg: &Config, area: Rect) {
    let base = truncate(&config::display(&config::expand_home(&cfg.base_dir)), area.width.saturating_sub(2) as usize);
    put(buf, area, 1, 1, t.span(t.muted, base));
    put(buf, area, 1, 3, vec![t.span(t.accent, "█"), t.span(t.muted, "digite para buscar")]);
    t.choose(buf, row(area, 5));
    let hidden: &[_] = if cfg.show_hidden { &[".cache", ".config"] } else { &[] };
    for (y, name) in (5..).zip(["api", "blog", "loja", "site"].iter().chain(hidden)) {
        put(buf, area, 1, y, Span::styled(*name, t.name_style(y == 5)));
    }
}
