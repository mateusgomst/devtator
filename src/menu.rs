//! O menu por cima da tela: logo, options, help e quit. O mesmo na busca e dentro do harness.

use ratatui::Frame;
use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers, MouseButton, MouseEvent, MouseEventKind};
use ratatui::layout::{Position, Rect};
use ratatui::widgets::Block;

use crate::config::Config;
use crate::letters::{self, put};
use crate::options::Options;
use crate::theme::Theme;

/// O que o menu pede a quem o abriu.
pub enum Answer {
    None,
    /// Fecha o menu inteiro, de qualquer tela dele.
    Back,
    Quit,
    /// Uma opção mudou: salva na hora.
    Changed(Config),
}

enum View {
    Items,
    Options(Box<Options>),
    Help,
}

const ITEMS: [&str; 3] = ["options", "help", "quit"];

const HINT: [(&str, &str); 3] = [("↑↓", "escolher"), ("enter", "abrir"), ("esc", "continuar")];
/// Largura da dica, que é a do menu em texto normal.
const HINT_WIDTH: u16 = 41;

/// Linhas do menu com letras grandes: logo, versão, espaço, 3 itens de 4 linhas e a dica.
fn full_height(area: Rect) -> u16 {
    letters::logo_size(area.width).1 + 3 + 12 + 1
}

/// Terminal baixo: os mesmos itens em texto normal.
fn is_small(area: Rect) -> bool {
    area.height < full_height(area) + 1
}

/// Onde o menu começa, de cima para baixo.
fn top(area: Rect) -> u16 {
    area.height.saturating_sub(if is_small(area) { 7 } else { full_height(area) }) / 2
}

/// Onde fica cada item. O desenho e o clique usam a mesma conta.
fn item_rects(area: Rect) -> [Rect; 3] {
    std::array::from_fn(|i| {
        let i = i as u16;
        if is_small(area) {
            return Rect { x: letters::center(area, HINT_WIDTH), y: top(area) + 2 + i, width: HINT_WIDTH, height: 1 };
        }
        let w = letters::big_width(ITEMS[i as usize]);
        let y = top(area) + letters::logo_size(area.width).1 + 3 + i * 4;
        Rect { x: letters::center(area, w).saturating_sub(3), y, width: w + 6, height: 4 }
    })
}

pub struct Menu {
    view: View,
    row: usize,
    /// Aberto no gerente, que tem outra ajuda.
    manager: bool,
    /// O que `quit` avisa antes de sair. Só o Enter seguinte sai.
    warning: Option<String>,
}

impl Menu {
    pub fn new() -> Self {
        Self { view: View::Items, row: 0, manager: false, warning: None }
    }

    pub fn with(self, manager: bool) -> Self {
        Self { manager, ..self }
    }

    /// Já avisou o que acontece ao sair?
    pub fn asked(&self) -> bool {
        self.warning.is_some()
    }

    pub fn ask(&mut self, warning: String) {
        self.warning = Some(warning);
    }

    /// Já em `quit`, para o Ctrl+C: Enter (ou Ctrl+C de novo) sai.
    pub fn quit() -> Self {
        Self { row: 2, ..Self::new() }
    }

    pub fn options(cfg: &Config) -> Self {
        Self { view: View::Options(Box::new(Options::new(cfg))), ..Self::new() }
    }

    /// As opções cobrem a tela inteira, e nada pisca nelas. O que está atrás não precisa ser desenhado.
    pub fn covers(&self) -> bool {
        matches!(self.view, View::Options(_))
    }

    /// Resultado de gravar uma opção.
    pub fn saved(&mut self, result: Result<(), String>) {
        if let View::Options(o) = &mut self.view {
            match result {
                Ok(()) => o.saved(),
                Err(e) => o.fail(e),
            }
        }
    }

    pub fn key(&mut self, key: KeyEvent, cfg: &Config) -> Answer {
        if key.code == KeyCode::Char('c') && key.modifiers.contains(KeyModifiers::CONTROL) {
            if matches!(self.view, View::Items) && self.row == 2 {
                return Answer::Quit;
            }
            *self = Self::quit().with(self.manager);
            return Answer::None;
        }
        match &mut self.view {
            View::Options(o) => return o.key(key),
            View::Help => {
                if matches!(key.code, KeyCode::Esc | KeyCode::F(2) | KeyCode::Enter) {
                    return Answer::Back;
                }
            }
            View::Items => match key.code {
                KeyCode::Esc | KeyCode::F(2) => return Answer::Back,
                KeyCode::Up => self.select((self.row + ITEMS.len() - 1) % ITEMS.len()),
                KeyCode::Down => self.select((self.row + 1) % ITEMS.len()),
                KeyCode::Enter => return self.open(cfg),
                _ => {}
            },
        }
        Answer::None
    }

    fn select(&mut self, row: usize) {
        if self.row != row {
            (self.row, self.warning) = (row, None);
        }
    }

    /// Abre o item selecionado.
    fn open(&mut self, cfg: &Config) -> Answer {
        match self.row {
            0 => self.view = View::Options(Box::new(Options::new(cfg))),
            1 => self.view = View::Help,
            _ => return Answer::Quit,
        }
        Answer::None
    }

    /// Mouse, com a tela do tamanho de `area`. Passar por cima seleciona, clicar abre.
    pub fn mouse(&mut self, ev: MouseEvent, area: Rect, cfg: &Config) -> Answer {
        let at = Position::new(ev.column, ev.row);
        let click = ev.kind == MouseEventKind::Down(MouseButton::Left);
        match &mut self.view {
            View::Items => {
                if let Some(row) = item_rects(area).iter().position(|r| r.contains(at)) {
                    self.select(row);
                    if click {
                        return self.open(cfg);
                    }
                }
            }
            View::Help if click => return Answer::Back,
            View::Options(o) if click => return o.click(at, area),
            _ => {}
        }
        Answer::None
    }

    /// Desenha por cima do que já está na tela, que deve estar apagado. As opções não precisam de nada atrás.
    pub fn draw(&self, f: &mut Frame, t: &Theme, harness: &str, eye: bool) {
        match &self.view {
            View::Options(o) => o.draw(f),
            View::Help => self.draw_help(f, t, harness),
            View::Items => self.draw_items(f, t, eye),
        }
    }

    fn draw_items(&self, f: &mut Frame, t: &Theme, eye: bool) {
        let buf = f.buffer_mut();
        let area = buf.area;
        let (w, h) = letters::logo_size(area.width);
        let hint = match &self.warning {
            Some(warning) => t.strong(t.warn, format!("! {warning}")).into(),
            None => t.keys(&HINT),
        };
        let rects = item_rects(area);

        if is_small(area) {
            let (x, y) = (rects[0].x, top(area));
            letters::blank(buf, t, Rect { x: x.saturating_sub(2), y, width: HINT_WIDTH + 4, height: 7 });
            put(buf, x, y, t.strong(t.accent, concat!("devtator v", env!("CARGO_PKG_VERSION"))));
            for (i, (item, rect)) in ITEMS.iter().zip(rects).enumerate() {
                let on = i == self.row;
                let text = format!("{} {item}", if on { "›" } else { " " });
                put(buf, x, rect.y, if on { t.strong(t.accent, text) } else { t.span(t.muted, text) });
            }
            put(buf, x, y + 6, hint);
            return;
        }

        let (x, y) = (letters::center(area, w), top(area));
        letters::blank(buf, t, Rect { x: x.saturating_sub(3), y: y.saturating_sub(1), width: w + 6, height: h + 3 });
        letters::logo(buf, t, x, y, eye);
        for (i, (item, rect)) in ITEMS.iter().zip(rects).enumerate() {
            let on = i == self.row;
            letters::blank(buf, t, rect);
            letters::word(buf, t, letters::center(area, letters::big_width(item)), rect.y, item, on);
            if on {
                put(buf, rect.x, rect.y + 1, t.strong(t.accent, "›"));
            }
        }
        let (x, y) = (letters::center(area, HINT_WIDTH), rects[2].bottom());
        letters::blank(buf, t, Rect { x: x.saturating_sub(2), y, width: HINT_WIDTH + 4, height: 1 });
        put(buf, x, y, hint);
    }

    fn draw_help(&self, f: &mut Frame, t: &Theme, harness: &str) {
        let inside = format!("dentro do {harness}");
        let esc = format!("vai para o {harness}, como sempre");
        let [inside, f3, f4, f5, f7, other] = match self.manager {
            true => [
                "dentro do gerente",
                "mostra a lista de sessões ao lado",
                "mostra o terminal na pasta dele",
                "leva o teclado à lista e ao terminal",
                "volta para o projeto",
                "mostra as mensagens que ele mandou",
            ],
            false => [
                inside.as_str(),
                "mostra o git diff ao lado",
                "mostra o terminal na pasta do projeto",
                "troca o teclado: esquerda ou terminal",
                "vai para o gerente de sessões, e volta",
                "escolhe a pasta do diff",
            ],
        };
        let rows = [
            ("", "na busca"),
            ("digitar", "busca em até 10 níveis de pastas"),
            ("enter", "continua a conversa ou abre a pasta"),
            ("→ ←", "entra e volta"),
            ("f9", "atualiza, quando há versão nova"),
            ("esc", "limpa a busca, ou abre este menu"),
            ("", ""),
            ("", inside),
            ("f2", "abre este menu"),
            ("f3", f3),
            ("f4", f4),
            ("f5", f5),
            ("f7", f7),
            ("f8", "abre o editor, se ligado em options"),
            ("shift+f3", other),
            ("+ e ×", "abrem e fecham uma aba, com o mouse"),
            ("", ""),
            ("", "no terminal"),
            ("f6", "abre o menu dele, como o botão direito"),
            ("shift+f5", "vai para o próximo terminal"),
            ("arrastar", "seleciona e copia, no diff também"),
            ("", ""),
            ("shift", "com o mouse, seleciona o resto da tela"),
            ("esc", esc.as_str()),
        ];
        let area = f.area();
        let (w, h) = (54.min(area.width), (rows.len() as u16 + 2).min(area.height));
        let rect = Rect { x: letters::center(area, w), y: (area.height - h) / 2, width: w, height: h };
        t.fill_box(f, rect);
        let block: Block = t.panel(t.line).title_top(t.name("help"));
        f.render_widget(block, rect);
        let buf = f.buffer_mut();
        for (y, (key, text)) in (rect.y + 1..rect.bottom().saturating_sub(1)).zip(rows) {
            if key.is_empty() {
                put(buf, rect.x + 2, y, t.span(t.muted, text.to_string()));
            } else {
                put(buf, rect.x + 3, y, t.strong(t.accent, key));
                put(buf, rect.x + 14, y, t.span(t.fg, crate::theme::truncate(text, w.saturating_sub(16) as usize)));
            }
        }
        let hint = Rect { y: rect.bottom(), height: 1, ..rect };
        letters::blank(buf, t, hint);
        put(buf, rect.x + 2, hint.y, t.keys(&[("esc", "sai")]));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ratatui::Terminal;
    use ratatui::backend::TestBackend;

    #[test]
    fn a_ajuda_cabe_na_caixa() {
        let t = crate::theme::for_config(&Config::default()).0;
        for manager in [false, true] {
            let help = Menu { view: View::Help, ..Menu::new() }.with(manager);
            let mut term = Terminal::new(TestBackend::new(80, 40)).unwrap();
            term.draw(|f| help.draw(f, &t, "claude", true)).unwrap();
            let text: String = term.backend().buffer().content.iter().map(|cell| cell.symbol()).collect();
            assert!(text.contains("shift+f3") && !text.contains('…'), "{text}");
        }
    }

    #[test]
    fn navega_e_desenha() {
        let cfg = Config::default();
        let t = crate::theme::for_config(&cfg).0;
        let press = |m: &mut Menu, code| m.key(KeyEvent::from(code), &cfg);
        let mut m = Menu::new();
        press(&mut m, KeyCode::Down);
        press(&mut m, KeyCode::Enter);
        assert!(matches!(m.view, View::Help));
        assert!(matches!(press(&mut m, KeyCode::Esc), Answer::Back)); // fecha tudo, sem passar pelo menu
        assert!(matches!(press(&mut Menu::options(&cfg), KeyCode::Esc), Answer::Back));
        let mut m = Menu::new();
        press(&mut m, KeyCode::Up);
        assert!(matches!(press(&mut m, KeyCode::Enter), Answer::Quit));
        assert!(matches!(press(&mut m, KeyCode::Esc), Answer::Back));

        let ctrl_c = KeyEvent::new(KeyCode::Char('c'), KeyModifiers::CONTROL);
        let mut m = Menu::options(&cfg);
        assert!(matches!(m.key(ctrl_c, &cfg), Answer::None)); // vai para quit
        assert!(matches!(m.key(ctrl_c, &cfg), Answer::Quit));

        for (w, h) in [(1, 1), (20, 5), (50, 20), (80, 24), (120, 40)] {
            for m in [Menu::new(), Menu::options(&cfg), Menu { view: View::Help, ..Menu::new() }] {
                let mut term = Terminal::new(TestBackend::new(w, h)).unwrap();
                term.draw(|f| m.draw(f, &t, "claude", true)).unwrap();
            }
        }
    }

    #[test]
    fn clica_nos_itens_e_nas_opcoes() {
        let cfg = Config::default();
        let ev = |kind, x, y| MouseEvent { kind, column: x, row: y, modifiers: KeyModifiers::NONE };
        let click = MouseEventKind::Down(MouseButton::Left);
        assert_eq!(crate::theme::for_config(&cfg).0.keys(&HINT).width(), HINT_WIDTH as usize);

        for (w, h) in [(100, 32), (80, 24), (60, 12)] {
            let area = Rect::new(0, 0, w, h);
            let [options, help, quit] = item_rects(area);
            assert!(quit.bottom() < h, "{w}x{h}");
            let mut m = Menu::new();
            assert!(matches!(m.mouse(ev(MouseEventKind::Moved, help.x, help.y), area, &cfg), Answer::None));
            assert_eq!(m.row, 1); // passar por cima só seleciona
            assert!(matches!(m.view, View::Items));
            m.mouse(ev(click, 0, 0), area, &cfg); // fora dos itens: nada
            assert!(matches!(m.view, View::Items));
            m.mouse(ev(click, help.x, help.y), area, &cfg);
            assert!(matches!(m.view, View::Help));
            assert!(matches!(m.mouse(ev(click, 0, 0), area, &cfg), Answer::Back));
            let mut m = Menu::new();
            assert!(matches!(m.mouse(ev(click, quit.x, quit.y), area, &cfg), Answer::Quit));
            m.mouse(ev(click, options.x, options.y), area, &cfg);
            assert!(matches!(m.view, View::Options(_)));
            m.mouse(ev(click, w - 1, h - 1), area, &cfg); // fora de tudo: nada
            assert!(matches!(m.view, View::Options(_)));
            let mut term = Terminal::new(TestBackend::new(w, h)).unwrap();
            term.draw(|f| m.draw(f, &crate::theme::for_config(&cfg).0, "claude", true)).unwrap();
            let buf = term.backend().buffer();
            let back = area.positions().find(|p| buf[*p].symbol() == "‹").unwrap();
            assert!(matches!(m.mouse(ev(click, back.x, back.y), area, &cfg), Answer::Back)); // no ‹ de cima
        }
    }
}
