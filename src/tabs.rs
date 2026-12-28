//! As abas das sessões, no canto de cima à esquerda: onde fica cada uma e como ela aparece.
//!
//! O desenho e o clique usam a mesma conta.

use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::{Color, Style};
use ratatui::text::Span;

use crate::letters::put;
use crate::theme::{Theme, cut, mix};

/// Letras do nome de uma aba encurtada.
const MIN_NAME: usize = 6;
/// Com menos colunas, o nome fica sem a pasta de cima, e o gerente à vista aparece sozinho.
const MIN_PARENT: u16 = 60;
/// Com menos colunas, aparece só uma aba, com a conta das outras.
const MIN_MANY: u16 = 76;
const PLUS: &str = " + ";
const MANAGER: &str = " gerente ";

/// Onde o ponteiro está.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Hit {
    /// A aba do gerente.
    Manager,
    /// Uma aba que não está à vista, pelo número da sala.
    Tab(usize),
    /// A que está à vista.
    Here,
    Close,
    /// A conta das escondidas: leva à mais próxima deste lado.
    More(usize),
    New,
}

struct Tab {
    id: usize,
    name: String,
    x: u16,
    w: u16,
}

/// O que cabe na linha. Quem está à vista tem o `×`.
#[derive(Default)]
pub struct Strip {
    /// Onde ela começa.
    left: u16,
    /// O gerente é a primeira aba, depois de aberto: se está à vista.
    manager: Option<bool>,
    tabs: Vec<Tab>,
    /// A aba à vista. None com o gerente na frente.
    here: Option<usize>,
    /// As contas: a sala aonde levam, a coluna e o texto.
    more: Vec<(usize, u16, String)>,
    plus: Option<u16>,
    /// A primeira coluna livre.
    pub end: u16,
}

fn width(text: &str) -> u16 {
    Span::raw(text).width() as u16
}

/// O último pedaço de `label`: o nome do projeto, sem a pasta de cima.
pub fn split_label(label: &str) -> (&str, &str) {
    label.split_at(label.rfind('/').map_or(0, |i| i + 1))
}

/// O nome de cada sessão: o da pasta, com a de cima se outra pasta tem o mesmo nome. A segunda sessão da
/// mesma pasta ganha um número.
pub fn names(labels: &[&str]) -> Vec<String> {
    let name = |i: usize| -> String {
        let (label, short) = (labels[i], split_label(labels[i]).1);
        let twin = labels.iter().any(|other| *other != label && split_label(other).1 == short);
        let base = if twin { label } else { short };
        match labels[..i].iter().filter(|other| **other == label).count() {
            0 => base.into(),
            n => format!("{base} {}", n + 1),
        }
    };
    (0..labels.len()).map(name).collect()
}

impl Strip {
    /// `rooms`: o número e a pasta de cada sessão, na ordem das abas. `at`: a que está à vista ou, com o gerente
    /// na frente, a última que esteve. `manager`: se ele está à vista, ou None se não está aberto. `room`: as colunas livres antes dos botões, de `cols`.
    pub fn new(rooms: &[(usize, &str)], at: usize, manager: Option<bool>, room: u16, cols: u16) -> Self {
        let front = manager == Some(true);
        let manager = manager.filter(|front| (*front || cols >= MIN_MANY) && width(MANAGER) <= room);
        let start = manager.map_or(0, |_| width(MANAGER) + 1);
        if front && cols < MIN_PARENT {
            return Self { manager, end: start.saturating_sub(1), ..Self::default() };
        }
        let Some(at) = rooms.iter().position(|(id, _)| *id == at) else {
            // só o gerente está aberto
            let plus = (start + width(PLUS) <= room).then_some(start);
            return Self { manager, plus, end: plus.map_or(start, |x| x + width(PLUS)), ..Self::default() };
        };
        let labels: Vec<_> = rooms.iter().map(|(_, label)| *label).collect();
        let mut names = names(&labels);
        let extra = |i: usize| if i == at && !front { 4 } else { 2 }; // as margens e o ` ×`
        let last = names.len() - 1;
        if last == 0 && cols >= MIN_PARENT && width(labels[0]) + extra(0) + 1 + width(PLUS) <= room.saturating_sub(start) {
            names[0] = labels[0].into();
        }

        let short = |i: usize, cap: usize| if i == at { width(&names[i]) } else { width(&names[i]).min(cap as u16) };
        let count = |n: usize| if n == 0 { 0 } else { n.to_string().len() as u16 + 2 }; // `‹2 `
        let needs = |lo: usize, hi: usize, cap: usize| {
            let tabs: u16 = (lo..=hi).map(|i| short(i, cap) + extra(i) + 1).sum();
            start + tabs + count(lo) + count(last - hi) + width(PLUS)
        };
        let longest = names.iter().map(|name| width(name) as usize).max().unwrap_or(0);
        let narrow = cols < MIN_MANY && last > 0;
        let whole = (MIN_NAME..=longest.max(MIN_NAME)).rev().find(|cap| !narrow && needs(0, last, *cap) <= room);
        let (mut lo, mut hi) = if whole.is_some() { (0, last) } else { (at, at) };
        let cap = whole.unwrap_or(MIN_NAME);
        // não cabem todas: as vizinhas entram, uma de cada lado, até encher
        while !narrow && (lo, hi) != (0, last) {
            let right = hi < last && needs(lo, hi + 1, cap) <= room;
            hi += right as usize;
            let left = lo > 0 && needs(lo - 1, hi, cap) <= room;
            lo -= left as usize;
            if !left && !right {
                break;
            }
        }

        let mut out = Self { manager, here: (!front).then_some(rooms[at].0), ..Self::default() };
        let mut x = start;
        if lo > 0 && !narrow {
            out.count(rooms[lo - 1].0, &mut x, format!("‹{lo}"), room);
        }
        for i in lo..=hi {
            let after = 1 + width(PLUS) + if i == hi && !narrow { count(last - hi) } else { 0 };
            // o nome da que está à vista só é cortado se nem sozinha ela cabe,
            // nem com o `+` de fora
            let free = room.saturating_sub(x + extra(i));
            let free = if lo == hi && free >= width(&names[i]) + after { free - after } else { free };
            let name = cut(&names[i], short(i, cap).min(free) as usize);
            if name.is_empty() {
                break;
            }
            let w = width(&name) + extra(i);
            out.tabs.push(Tab { id: rooms[i].0, name, x, w });
            x += w + 1;
        }
        if narrow {
            out.count(rooms[(at + 1) % rooms.len()].0, &mut x, format!("{}/{}", at + 1, rooms.len()), room);
        } else if hi < last {
            out.count(rooms[hi + 1].0, &mut x, format!("{}›", last - hi), room);
        }
        out.plus = (x + width(PLUS) <= room).then_some(x);
        out.end = out.plus.map_or(x.saturating_sub(1), |x| x + width(PLUS));
        out
    }

    /// A mesma linha, `by` colunas para a direita.
    pub fn moved(mut self, by: u16) -> Self {
        self.left += by;
        self.end += by;
        self.tabs.iter_mut().for_each(|tab| tab.x += by);
        self.more.iter_mut().for_each(|more| more.1 += by);
        self.plus.iter_mut().for_each(|x| *x += by);
        self
    }

    fn count(&mut self, id: usize, x: &mut u16, text: String, room: u16) {
        let w = width(&text);
        if *x + w <= room {
            self.more.push((id, *x, text));
            *x += w + 1;
        }
    }

    /// O que está na coluna `x`.
    pub fn at(&self, x: u16) -> Option<Hit> {
        if self.manager.is_some() && (self.left..self.left + width(MANAGER)).contains(&x) {
            return Some(Hit::Manager);
        }
        if self.plus.is_some_and(|plus| (plus..plus + width(PLUS)).contains(&x)) {
            return Some(Hit::New);
        }
        if let Some((id, ..)) = self.more.iter().find(|(_, from, text)| (*from..from + width(text)).contains(&x)) {
            return Some(Hit::More(*id));
        }
        let tab = self.tabs.iter().find(|tab| (tab.x..tab.x + tab.w).contains(&x))?;
        Some(match self.here == Some(tab.id) {
            false => Hit::Tab(tab.id),
            true if x + 3 >= tab.x + tab.w => Hit::Close, // o × e as duas margens dele
            true => Hit::Here,
        })
    }

    /// `color`: a cor do projeto de uma sala. Ela é o fundo da aba à vista e o nome das outras. O gerente, que não
    /// é um projeto, fica na de destaque.
    pub fn draw(&self, buf: &mut Buffer, t: &Theme, hover: Option<Hit>, color: &dyn Fn(usize) -> Color) {
        let bar = Rect { height: 1, ..buf.area };
        let back = |on, hit, color| if on { color } else if hover == Some(hit) { t.line } else { t.select };
        if let Some(on) = self.manager {
            put(buf, self.left, 0, if on { t.strong(t.paper, MANAGER) } else { t.span(t.fg, MANAGER) });
            let rect = Rect { x: self.left, width: width(MANAGER), ..bar }.intersection(bar);
            buf.set_style(rect, Style::new().bg(back(on, Hit::Manager, t.accent)));
        }
        for tab in &self.tabs {
            let here = self.here == Some(tab.id);
            let base = color(tab.id);
            let back = back(here, Hit::Tab(tab.id), base);
            let soft = if here { t.soft_on(base) } else { mix(base, back, 0.35) };
            let (parent, name) = split_label(&tab.name);
            put(buf, tab.x + 1, 0, t.span(soft, parent.to_string()));
            let name = if here { t.strong(t.paper, name.to_string()) } else { t.span(base, name.to_string()) };
            put(buf, tab.x + 1 + width(parent), 0, name);
            if here {
                let x = tab.x + tab.w - 2;
                let close = hover == Some(Hit::Close);
                put(buf, x, 0, if close { t.strong(t.paper, "×") } else { t.span(soft, "×") });
            }
            buf.set_style(Rect { x: tab.x, width: tab.w, ..bar }.intersection(bar), Style::new().bg(back));
        }
        for (id, x, text) in &self.more {
            let color = if hover == Some(Hit::More(*id)) { t.fg } else { t.muted };
            put(buf, *x, 0, t.span(color, text.clone()));
        }
        if let Some(x) = self.plus {
            put(buf, x, 0, t.span(t.fg, PLUS));
            if hover == Some(Hit::New) {
                buf.set_style(Rect { x, width: width(PLUS), ..bar }.intersection(bar), Style::new().bg(t.line));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A linha como texto.
    fn text(strip: &Strip, cols: u16) -> String {
        let t = crate::theme::for_config(&crate::config::Config::default()).0;
        let mut buf = Buffer::empty(Rect::new(0, 0, cols, 1));
        strip.draw(&mut buf, &t, None, &|_| t.projects[0]);
        (0..cols).map(|x| buf[(x, 0)].symbol().to_string()).collect::<String>().trim_end().to_string()
    }

    #[test]
    fn nomes_repetidos() {
        assert_eq!(names(&["cliente/loja", "painel"]), ["loja", "painel"]);
        assert_eq!(names(&["loja/api", "site/api", "blog"]), ["loja/api", "site/api", "blog"]);
        assert_eq!(names(&["cliente/loja", "blog", "cliente/loja", "cliente/loja"]), ["loja", "blog", "loja 2", "loja 3"]);
        assert_eq!(names(&["a/api", "b/api", "a/api"]), ["a/api", "b/api", "a/api 2"]);
    }

    #[test]
    fn mostra_as_abas() {
        let four = [(0, "loja"), (1, "devtator"), (2, "api"), (5, "site")];
        let strip = Strip::new(&four, 1, None, 100, 160);
        assert_eq!(text(&strip, 160), " loja   devtator ×   api   site   +");
        assert_eq!([1, 8, 15, 17, 18, 22, 28, 34].map(|x| strip.at(x)), [
            Some(Hit::Tab(0)), Some(Hit::Here), Some(Hit::Here), Some(Hit::Close), Some(Hit::Close),
            Some(Hit::Tab(2)), Some(Hit::Tab(5)), Some(Hit::New),
        ]);
        // com o gerente na frente, nenhuma está à vista
        let strip = Strip::new(&four, 1, Some(true), 100, 160);
        assert_eq!(text(&strip, 160), " gerente   loja   devtator   api   site   +");
        assert_eq!([0, 8, 9, 11, 18].map(|x| strip.at(x)), [Some(Hit::Manager), Some(Hit::Manager), None, Some(Hit::Tab(0)), Some(Hit::Tab(1))]);
        // aberto e fora da vista, ele continua ali
        assert_eq!(text(&Strip::new(&four, 1, Some(false), 100, 160), 160), " gerente   loja   devtator ×   api   site   +");
        assert_eq!(text(&Strip::new(&four, 1, Some(false), 40, 70), 70), " devtator ×  2/4  +");
        assert_eq!(text(&Strip::new(&four, 1, Some(true), 40, 59), 59), " gerente");
        // uma só: com a pasta de cima, se couber
        let one = [(0, "cliente/loja")];
        assert_eq!(text(&Strip::new(&one, 0, None, 50, 100), 100), " cliente/loja ×   +");
        assert_eq!(text(&Strip::new(&one, 0, None, 14, 50), 50), " loja ×   +");
        assert_eq!(text(&Strip::new(&[], 0, Some(true), 50, 100), 100), " gerente   +");
    }

    #[test]
    fn encurta_e_depois_esconde() {
        let five = [(0, "financeiro"), (1, "atendimento"), (2, "relatorios"), (3, "integracao"), (4, "site")];
        assert_eq!(text(&Strip::new(&five, 2, None, 60, 120), 120), " finance…   atendim…   relatorios ×   integra…   site   +");
        let strip = Strip::new(&five, 2, None, 40, 100);
        assert_eq!(text(&strip, 100), "‹2  relatorios ×   integ…   site   +");
        assert_eq!(strip.at(0), Some(Hit::More(1))); // a mais próxima das escondidas
        assert_eq!(text(&Strip::new(&five, 2, None, 24, 100), 100), "‹2  relatorios ×  2›  +");
        // estreito: só a que está à vista, e a conta leva à próxima
        let strip = Strip::new(&five, 4, None, 30, 70);
        assert_eq!((text(&strip, 70).as_str(), strip.at(9)), (" site ×  5/5  +", Some(Hit::More(0))));
    }

    #[test]
    fn cabe_em_qualquer_largura() {
        let labels: Vec<String> = (0..20).map(|i| format!("grupo-{}/projeto-comprido-{i}", i % 3)).collect();
        for n in [1, 2, 5, 20] {
            let rooms: Vec<_> = labels.iter().take(n).enumerate().map(|(i, label)| (i, label.as_str())).collect();
            for (cols, room, at) in (0..=200).flat_map(|cols| [0, n / 2, n - 1].map(|at| (cols, cols * 2 / 3, at))) {
                for manager in [None, Some(false), Some(true)] {
                    let strip = Strip::new(&rooms, at, manager, room, cols);
                    let mut parts: Vec<(u16, u16)> = strip.tabs.iter().map(|tab| (tab.x, tab.w)).collect();
                    parts.extend(strip.more.iter().map(|(_, x, text)| (*x, width(text))));
                    parts.extend(strip.manager.map(|_| (0, width(MANAGER))));
                    parts.extend(strip.plus.map(|x| (x, width(PLUS))));
                    parts.sort_unstable();
                    let what = format!("{n} abas, a {at}, em {room} de {cols}");
                    assert!(parts.iter().all(|(x, w)| x + w <= room), "{what}: {parts:?}");
                    assert!(parts.is_sorted_by(|a, b| a.0 + a.1 <= b.0), "{what}: {parts:?}");
                    let alone = manager == Some(true) && cols < MIN_PARENT;
                    assert!(room < 26 || alone || strip.tabs.iter().any(|tab| tab.id == at), "{what}: sem a aba à vista");
                    text(&strip, cols.max(1));
                }
            }
        }
    }

    /// A que está à vista tem o fundo na cor do projeto. As outras, só o nome.
    #[test]
    fn a_cor_diz_qual_esta_a_vista() {
        let t = crate::theme::for_config(&crate::config::Config::default()).0;
        let rooms = [(0, "loja"), (1, "api")];
        let backs = |rooms: &[(usize, &str)], manager| {
            let mut buf = Buffer::empty(Rect::new(0, 0, 80, 1));
            Strip::new(rooms, 0, manager, 60, 80).draw(&mut buf, &t, None, &|id| t.projects[id]);
            [1, 11, 18].map(|x| (buf[(x, 0)].fg, buf[(x, 0)].bg))
        };
        let (loja, api) = (t.projects[0], t.projects[1]);
        assert_eq!(backs(&rooms, None)[..2], [(t.paper, loja), (api, t.select)]);
        assert_eq!(backs(&rooms[..1], None)[0], (t.paper, loja));
        assert_eq!(backs(&rooms, Some(false))[..2], [(t.fg, t.select), (t.paper, loja)]);
        assert_eq!(backs(&rooms, Some(true)), [(t.paper, t.accent), (loja, t.select), (api, t.select)]);
    }
}
