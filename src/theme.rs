//! Identidade visual: o tema carregado de arquivo e as peças visuais.
//! Nenhuma tela usa cor fixa: toda cor sai daqui.
//!
//! Um tema define 10 cores por versão, escura e clara. As outras são calculadas, com um contraste
//! mínimo. Ver docs/specs/14-temas.md

use std::borrow::Cow;
use std::fs;
use std::path::PathBuf;
use std::sync::OnceLock;

use ratatui::Frame;
use ratatui::buffer::{Buffer, Cell};
use ratatui::layout::Rect;
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, BorderType, Clear};

use crate::ask;
use crate::config::{self, Light};

/// Temas que vêm com o devtator. O primeiro é o padrão e a reserva das cores que faltarem.
const BUILTIN: [(&str, &str); 5] = [
    ("devtator", include_str!("../themes/devtator.toml")),
    ("brasa", include_str!("../themes/brasa.toml")),
    ("floresta", include_str!("../themes/floresta.toml")),
    ("oceano", include_str!("../themes/oceano.toml")),
    ("meia-noite", include_str!("../themes/meia-noite.toml")),
];
/// Devolve ao cursor a cor que o terminal usa.
pub const CURSOR_BACK: &str = "\x1b]112\x07";
/// O tema que usa as cores do terminal, e o fundo dele. Não tem arquivo.
pub const TERMINAL: &str = "terminal";
/// Temas que saíram, com o que ficou no lugar.
const OLD: [(&str, &str, Light); 3] =
    [("devtator-claro", "oceano", Light::Light), ("papel", "brasa", Light::Light), ("ciano", "oceano", Light::Dark)];
pub const DEFAULT: &str = BUILTIN[0].0;
/// Quantas cores diferentes um projeto pode ter no header.
pub const PROJECT_COLORS: usize = 8;
/// Onde o `.deb` instala os temas, para você copiar e editar.
#[cfg(unix)]
const SYSTEM_DIR: &str = "/usr/share/devtator/themes";

/// As 16 cores básicas dos terminais, na tabela padrão do xterm.
const XTERM: [[u8; 3]; 16] = [
    [0, 0, 0], [205, 0, 0], [0, 205, 0], [205, 205, 0], [0, 0, 238], [205, 0, 205], [0, 205, 205], [229, 229, 229],
    [127, 127, 127], [255, 0, 0], [0, 255, 0], [255, 255, 0], [92, 92, 255], [255, 0, 255], [0, 255, 255], [255, 255, 255],
];

/// As 10 cores que um tema define.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Base {
    bg: Color,
    fg: Color,
    accent: Color,
    red: Color,
    green: Color,
    yellow: Color,
    blue: Color,
    purple: Color,
    cyan: Color,
    orange: Color,
}

impl Base {
    /// Nome no arquivo de cada cor.
    fn slots(&mut self) -> [(&'static str, &mut Color); 10] {
        [
            ("bg", &mut self.bg),
            ("fg", &mut self.fg),
            ("accent", &mut self.accent),
            ("red", &mut self.red),
            ("green", &mut self.green),
            ("yellow", &mut self.yellow),
            ("blue", &mut self.blue),
            ("purple", &mut self.purple),
            ("cyan", &mut self.cyan),
            ("orange", &mut self.orange),
        ]
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Theme {
    /// O fundo que é pintado: a cor do terminal no tema `terminal`, senão o mesmo que `paper`.
    pub bg: Color,
    pub fg: Color,
    pub muted: Color,
    /// Mais fraco que o apagado: número de linha, sugestão e o que não dá para usar.
    pub faint: Color,
    pub line: Color,
    /// O que está escolhido, aberto ou com o teclado.
    pub accent: Color,
    /// Fundo da linha escolhida e do header.
    pub select: Color,
    /// Fundo das caixas: help e o menu do terminal.
    pub raised: Color,
    /// Fundo do texto selecionado com o mouse.
    pub marked: Color,
    pub ok: Color,
    pub warn: Color,
    pub error: Color,
    /// Linhas novas e removidas no diff.
    pub added: Color,
    pub removed: Color,
    /// Fundo das linhas novas e removidas, e do trecho exato que mudou nelas.
    pub added_line: Color,
    pub added_text: Color,
    pub removed_line: Color,
    pub removed_text: Color,
    /// Uso do Claude: tranquilo, perto do limite e quase nele.
    pub usage_low: Color,
    pub usage_high: Color,
    pub usage_full: Color,
    /// Cores do código no diff.
    pub keyword: Color,
    pub control: Color,
    pub function: Color,
    pub string: Color,
    pub number: Color,
    pub comment: Color,
    pub kind: Color,
    pub variable: Color,
    /// Cores dos projetos no header.
    pub projects: [Color; PROJECT_COLORS],
    /// As 16 cores básicas dos programas da sessão.
    ansi: [Color; 16],
    /// A cor de verdade do fundo, mesmo no tema `terminal`. As misturas usam esta, e é ela que o texto
    /// em cima de uma cor usa.
    pub paper: Color,
    /// O tema pinta a tela inteira, também a dos programas da sessão. Só o `terminal` não pinta.
    pub paints: bool,
    pub light: bool,
}

impl Theme {
    /// Calcula todas as cores a partir das 10 do tema.
    fn derive(b: Base) -> Self {
        let bg = b.bg;
        let light = is_light(bg);
        let raised = mix(bg, b.fg, 0.045);
        let select = mix(bg, b.fg, if light { 0.08 } else { 0.1 });
        let marked = mix(bg, b.blue, 0.35);
        let (added_line, added_text) = (mix(bg, b.green, 0.15), mix(bg, b.green, 0.32));
        let (removed_line, removed_text) = (mix(bg, b.red, 0.15), mix(bg, b.red, 0.32));

        let fg = reach(b.fg, &[bg, select, added_text, removed_text], TEXT);
        let screen = [bg, raised, select, added_line, removed_line];
        let ui = |c| reach(c, &screen, READABLE);
        // em cima do trecho exato, o diff mistura estas com a do texto
        let code = |c| reach(c, &[bg, added_line, removed_line], READABLE);
        let muted = ui(mix(b.fg, bg, 0.4));
        let (red, green, yellow, blue, purple, cyan) =
            (ui(b.red), ui(b.green), ui(b.yellow), ui(b.blue), ui(b.purple), ui(b.cyan));
        let strong = mix(fg, ink(bg), 0.5);
        let bright = |c| mix(c, ink(bg), 0.2);
        Self {
            bg,
            fg,
            muted,
            faint: reach(mix(bg, b.fg, 0.4), &[bg, raised], FAINT),
            line: reach(mix(bg, b.fg, 0.3), &[bg], if light { 1.6 } else { 1.9 }),
            accent: ui(b.accent),
            select,
            raised,
            marked,
            ok: green,
            warn: yellow,
            error: red,
            added: green,
            removed: red,
            added_line,
            added_text,
            removed_line,
            removed_text,
            usage_low: green,
            usage_high: yellow,
            usage_full: red,
            keyword: code(b.blue),
            control: code(b.purple),
            function: code(b.yellow),
            string: code(b.orange),
            number: code(mix(b.green, b.cyan, 0.4)),
            comment: code(mix(mix(b.fg, bg, 0.45), b.green, 0.5)),
            kind: code(b.cyan),
            variable: code(mix(b.blue, b.fg, 0.5)),
            projects: [
                b.blue,
                b.yellow,
                b.purple,
                b.green,
                b.orange,
                b.cyan,
                mix(b.red, b.purple, 0.5),
                mix(b.fg, bg, 0.3),
            ]
            .map(|c| reach(c, &[bg, select], READABLE)),
            ansi: [
                muted, red, green, yellow, blue, purple, cyan, fg,
                muted, bright(red), bright(green), bright(yellow), bright(blue), bright(purple), bright(cyan), strong,
            ],
            paper: bg,
            paints: true,
            light,
        }
    }

    /// Cores calculadas que um tema pode trocar, com o nome no arquivo. É também o que os temas do
    /// formato antigo, com 35 cores, definiam.
    fn slots(&mut self) -> [(&'static str, &mut Color); 21 + PROJECT_COLORS] {
        let [p1, p2, p3, p4, p5, p6, p7, p8] = &mut self.projects;
        [
            ("muted", &mut self.muted),
            ("line", &mut self.line),
            ("select", &mut self.select),
            ("marked", &mut self.marked),
            ("ok", &mut self.ok),
            ("warn", &mut self.warn),
            ("error", &mut self.error),
            ("added", &mut self.added),
            ("removed", &mut self.removed),
            ("added_line", &mut self.added_line),
            ("added_text", &mut self.added_text),
            ("removed_line", &mut self.removed_line),
            ("removed_text", &mut self.removed_text),
            ("keyword", &mut self.keyword),
            ("control", &mut self.control),
            ("function", &mut self.function),
            ("string", &mut self.string),
            ("number", &mut self.number),
            ("comment", &mut self.comment),
            ("type", &mut self.kind),
            ("variable", &mut self.variable),
            ("project_1", p1),
            ("project_2", p2),
            ("project_3", p3),
            ("project_4", p4),
            ("project_5", p5),
            ("project_6", p6),
            ("project_7", p7),
            ("project_8", p8),
        ]
    }

    // ---- os programas da sessão ----

    /// As cores que o editor usa, com `NONE` no lugar da cor do terminal, como o Neovim espera.
    pub fn to_json(&self) -> String {
        let hex = |c| rgb(c).map_or("NONE".to_string(), |[r, g, b]| format!("#{r:02x}{g:02x}{b:02x}"));
        let colors = [
            ("bg", self.bg),
            ("fg", self.fg),
            ("paper", self.paper),
            ("muted", self.muted),
            ("faint", self.faint),
            ("line", self.line),
            ("accent", self.accent),
            ("select", self.select),
            ("marked", self.marked),
            ("added", self.added),
            ("removed", self.removed),
            ("added_line", self.added_line),
            ("added_text", self.added_text),
            ("removed_line", self.removed_line),
            ("usage_high", self.usage_high),
            ("keyword", self.keyword),
            ("control", self.control),
            ("function", self.function),
            ("string", self.string),
            ("number", self.number),
            ("comment", self.comment),
            ("type", self.kind),
            ("variable", self.variable),
        ];
        let mut map: serde_json::Map<_, _> = colors.into_iter().map(|(name, c)| (name.into(), hex(c).into())).collect();
        map.insert("light".into(), self.light.into());
        serde_json::Value::Object(map).to_string()
    }

    /// O texto e o fundo de uma letra de um programa, nas cores do tema.
    ///
    /// Os cinzas e o preto e branco da tabela básica ficam sempre legíveis: como fundo viram um tom
    /// perto do fundo do tema, e em cima de uma cor o texto usa a do fundo.
    pub fn program(&self, fg: Color, bg: Color) -> (Color, Color) {
        if !self.paints {
            return (fg, bg);
        }
        let gray = |i: u8| matches!(i, 0 | 7 | 8 | 15);
        let back = match bg {
            Color::Reset => self.bg,
            Color::Indexed(i @ 0..16) => if gray(i) { self.select } else { self.ansi[i as usize] },
            exact => exact,
        };
        let text = match (fg, bg) {
            (Color::Reset | Color::Indexed(0 | 7 | 8 | 15), Color::Indexed(i @ 0..16)) if !gray(i) => self.paper,
            (Color::Reset, _) => self.fg,
            // em cima de uma cor exata o programa conta com o preto e o branco de verdade
            (Color::Indexed(i @ 0..16), Color::Rgb(..) | Color::Indexed(16..)) if gray(i) => {
                let [r, g, b] = XTERM[i as usize];
                Color::Rgb(r, g, b)
            }
            (Color::Indexed(i @ 0..16), _) => self.ansi[i as usize],
            (exact, _) => exact,
        };
        (text, back)
    }

    /// A resposta para um programa que pergunta uma cor (`OSC 4`, `10`, `11` e `12`) ou se o terminal é
    /// claro (`ESC [ ? 996 n`). None se é outra pergunta, ou se quem responde é o terminal de verdade: no
    /// tema `terminal`, enquanto a resposta dele pode chegar no programa (`live`).
    pub fn answer(&self, question: &[u8], live: bool) -> Option<Vec<u8>> {
        let own = if self.paints { None } else { native() };
        if own.is_some() && live {
            return None;
        }
        let (bg, fg, ansi) = own.map_or((self.paper, self.fg, &self.ansi), |n| (n.bg, n.fg, &n.ansi));
        if question == b"\x1b[?996n" {
            return Some(self.scheme().to_vec());
        }
        let (body, end) = match question.strip_suffix(b"\x07") {
            Some(body) => (body, "\x07"),
            None => (question.strip_suffix(b"\x1b\\")?, "\x1b\\"),
        };
        let body = std::str::from_utf8(body.strip_prefix(b"\x1b]")?).ok()?;
        let mut parts = body.split(';');
        let number = parts.next()?;
        let mut out = String::new();
        let mut tell = |name: &str, color: Color| {
            if let Some([r, g, b]) = rgb(color) {
                out += &format!("\x1b]{name};rgb:{r:02x}{r:02x}/{g:02x}{g:02x}/{b:02x}{b:02x}{end}");
            }
        };
        if number == "4" {
            // pares: o número da cor e a pergunta
            while let (Some(i), Some(ask)) = (parts.next(), parts.next()) {
                if let (Ok(n), "?") = (i.parse::<u8>(), ask) {
                    tell(&format!("4;{n}"), ansi.get(n as usize).copied().unwrap_or(Color::Indexed(n)));
                }
            }
        } else {
            // `10;?;?` pergunta a 10 e a 11
            for (n, _) in (number.parse::<u8>().ok()?..=12).zip(parts).filter(|(_, ask)| *ask == "?") {
                tell(&n.to_string(), if n == 11 { bg } else { fg });
            }
        }
        Some(out.into_bytes())
    }

    /// A cor do cursor do terminal: sem isso, o de um terminal escuro some num tema claro.
    pub fn cursor(&self) -> String {
        match rgb(self.fg).filter(|_| self.paints) {
            Some([r, g, b]) => format!("\x1b]12;#{r:02x}{g:02x}{b:02x}\x07"),
            None => CURSOR_BACK.to_string(),
        }
    }

    /// O aviso de que o terminal ficou escuro ou claro. Quem pediu para saber pergunta o fundo de novo.
    pub fn scheme(&self) -> &'static [u8] {
        if self.light { b"\x1b[?997;2n" } else { b"\x1b[?997;1n" }
    }

    // ---- peças visuais ----

    /// O texto selecionado com o mouse: uma cor só, sem as do código nem as do programa.
    pub fn mark(&self, cell: &mut Cell) {
        cell.modifier.remove(Modifier::REVERSED | Modifier::DIM);
        (cell.fg, cell.bg) = (self.fg, self.marked);
    }

    pub fn base(&self) -> Style {
        Style::new().fg(self.fg).bg(self.bg)
    }

    /// Limpa a área e pinta com o fundo e o texto do tema.
    pub fn fill(&self, f: &mut Frame, area: Rect) {
        f.render_widget(Clear, area);
        f.render_widget(Block::new().style(self.base()), area);
    }

    /// O mesmo, com o fundo das caixas.
    pub fn fill_box(&self, f: &mut Frame, area: Rect) {
        self.fill(f, area);
        f.buffer_mut().set_style(area, Style::new().bg(self.raised));
    }

    /// Uma célula em branco, com as cores do tema.
    pub fn clear(&self, cell: &mut Cell) {
        cell.reset();
        (cell.fg, cell.bg) = (self.fg, self.bg);
    }

    /// A linha escolhida, em qualquer tela: o fundo dela e a marca na ponta. Desenhe antes do texto.
    pub fn choose(&self, buf: &mut Buffer, row: Rect) {
        let row = row.intersection(buf.area);
        if let Some(first) = row.positions().next() {
            buf.set_style(row, Style::new().bg(self.select));
            buf[first].set_symbol("▌").set_fg(self.accent);
        }
    }

    pub fn span<'a>(&self, color: Color, s: impl Into<Cow<'a, str>>) -> Span<'a> {
        Span::styled(s, Style::new().fg(color))
    }

    /// Texto em destaque: a cor do texto, em negrito.
    pub fn bold<'a>(&self, s: impl Into<Cow<'a, str>>) -> Span<'a> {
        self.strong(self.fg, s)
    }

    /// Texto em negrito nesta cor.
    pub fn strong<'a>(&self, color: Color, s: impl Into<Cow<'a, str>>) -> Span<'a> {
        Span::styled(s, Style::new().fg(color).add_modifier(Modifier::BOLD))
    }

    /// Caixa com a borda nesta cor.
    pub fn panel<'a>(&self, border: Color) -> Block<'a> {
        Block::bordered()
            .border_type(BorderType::Rounded)
            .border_style(Style::new().fg(border))
    }

    /// Título na borda de cima: `─ texto ` à esquerda.
    pub fn title<'a>(&self, spans: Vec<Span<'a>>) -> Line<'a> {
        let mut out = vec![self.span(self.line, "─ ")];
        out.extend(spans);
        out.push(Span::raw(" "));
        Line::from(out)
    }

    /// O nome de uma caixa, na borda de cima.
    pub fn name<'a>(&self, name: &'a str) -> Line<'a> {
        self.title(vec![self.strong(self.accent, name)])
    }

    /// Dica de teclas, toda apagada: `enter abre   esc volta`.
    pub fn keys(&self, pairs: &[(&str, &str)]) -> Line<'static> {
        let text: Vec<String> = pairs.iter().map(|(key, desc)| format!("{key} {desc}")).collect();
        Line::from(self.span(self.muted, text.join("   ")))
    }

    /// Texto secundário em cima de um fundo colorido: um botão aceso ou a etiqueta do projeto.
    pub fn soft_on(&self, back: Color) -> Color {
        reach(mix(back, self.paper, 0.72), &[back], READABLE)
    }

    /// A letra que casou com a busca.
    fn hit(&self) -> Style {
        Style::new().fg(self.accent).add_modifier(Modifier::BOLD | Modifier::UNDERLINED)
    }

    /// Nome com as letras que casaram com a busca em destaque.
    pub fn highlighted(&self, name: &str, positions: &[usize], base: Style) -> Vec<Span<'static>> {
        let hit = self.hit();
        name.chars()
            .enumerate()
            .map(|(k, c)| Span::styled(c.to_string(), if positions.contains(&k) { hit } else { base }))
            .collect()
    }

    /// Caminho de um resultado em até `max` colunas: pastas de cima apagadas, nome no estilo `name`
    /// e as letras que casaram em destaque.
    /// Se não couber, corta o começo do caminho. Se nem o nome couber, corta o fim dele.
    pub fn path(&self, path: &str, positions: &[usize], name: Style, max: usize) -> Line<'static> {
        let chars: Vec<char> = path.chars().collect();
        let start = chars.iter().rposition(|&c| c == '/').map_or(0, |i| i + 1);
        let room = max.saturating_sub(1); // o `…` ocupa uma coluna
        let (range, before, after) = if chars.len() <= max {
            (0..chars.len(), "", "")
        } else if chars.len() - start <= room {
            (chars.len() - room..chars.len(), "…", "")
        } else {
            (start..start + room, "", "…")
        };
        let mut out = vec![self.span(self.muted, before)];
        out.extend(range.map(|k| {
            let style = match k {
                _ if positions.contains(&k) => self.hit(),
                _ if k < start => Style::new().fg(self.muted),
                _ => name,
            };
            Span::styled(chars[k].to_string(), style)
        }));
        out.push(self.span(self.muted, after));
        Line::from(out)
    }

    /// Cor apagada atrás do menu: vira cinza e se aproxima do fundo.
    fn dim_color(&self, c: Color) -> Color {
        let Some([r, g, b]) = rgb(c) else { return c };
        let y = (0.3 * r as f32 + 0.59 * g as f32 + 0.11 * b as f32) as u8;
        mix(Color::Rgb(y, y, y), self.paper, 0.76)
    }

    /// Apaga tudo o que já está desenhado, para o menu aparecer por cima.
    pub fn dim(&self, buf: &mut Buffer) {
        // células vizinhas quase sempre têm a mesma cor: a conta só é feita quando ela muda
        let mut fg = (Color::Reset, self.dim_color(self.fg));
        let mut bg = (Color::Reset, Color::Reset);
        for cell in &mut buf.content {
            if cell.fg != fg.0 {
                fg = (cell.fg, self.dim_color(if cell.fg == Color::Reset { self.fg } else { cell.fg }));
            }
            if cell.bg != bg.0 {
                bg = (cell.bg, self.dim_color(cell.bg));
            }
            (cell.fg, cell.bg) = (fg.1, bg.1);
        }
    }

    /// Linha de uma caixa: marca `▌` da seleção, conteúdo e uma coluna de folga, como na proposta.
    /// `inner_w` é a largura dentro das bordas.
    pub fn item<'a>(&self, sel: bool, left: Vec<Span<'a>>, right: Vec<Span<'a>>, inner_w: usize) -> Line<'a> {
        let marker = if sel { self.span(self.accent, "▌") } else { Span::raw(" ") };
        let mut spans = vec![marker];
        spans.extend(spread(left, right, inner_w.saturating_sub(2)).spans);
        spans.push(Span::raw(" "));
        let line = Line::from(spans);
        if sel { line.style(Style::new().bg(self.select)) } else { line }
    }

    /// Estilo do nome na linha selecionada (negrito) ou não.
    pub fn name_style(&self, sel: bool) -> Style {
        match sel {
            true => Style::new().fg(self.fg).add_modifier(Modifier::BOLD),
            false => Style::new().fg(self.fg),
        }
    }
}

/// Linha com `left` à esquerda e `right` encostado à direita em `width` colunas.
/// Se não couber, mostra só a esquerda.
pub fn spread<'a>(left: Vec<Span<'a>>, right: Vec<Span<'a>>, width: usize) -> Line<'a> {
    let lw: usize = left.iter().map(Span::width).sum();
    let rw: usize = right.iter().map(Span::width).sum();
    let mut spans = left;
    if lw + rw < width {
        spans.push(Span::raw(" ".repeat(width - lw - rw)));
        spans.extend(right);
    } else if lw < width {
        spans.push(Span::raw(" ".repeat(width - lw)));
    }
    Line::from(spans)
}

/// Corta o texto em `max` caracteres, com `…` no fim.
pub fn truncate(s: &str, max: usize) -> String {
    if s.chars().count() <= max {
        return s.to_string();
    }
    let mut out: String = s.chars().take(max.saturating_sub(1)).collect();
    out.push('…');
    out
}

/// Corta o texto em `max` colunas, com `…` no fim. Conta certo os emojis e as letras largas.
pub fn cut(s: &str, max: usize) -> String {
    let width = |s: &str| Span::raw(s).width();
    if width(s) <= max {
        return s.to_string();
    }
    let mut out = truncate(s, max);
    while width(&out) > max {
        out.pop();
        if out.pop().is_none() {
            break;
        }
        out.push('…');
    }
    out
}

/// Quebra o texto entre as palavras, em até `max` linhas de `w` colunas.
pub fn wrap(text: &str, w: usize, max: usize) -> Vec<String> {
    let width = |text: &str| Span::raw(text).width();
    let mut out: Vec<String> = Vec::new();
    for word in text.split_whitespace() {
        let full = out.len() == max;
        match out.last_mut() {
            Some(line) if width(line) + 1 + width(word) <= w => *line += &format!(" {word}"),
            Some(line) if full => {
                *line += " …";
                break;
            }
            _ => out.push(word.into()),
        }
    }
    out.iter().map(|line| cut(line, w)).collect()
}

// ---- mistura de cores ----

/// Cor em RGB. As 256 cores do terminal usam a tabela padrão do xterm. None = cor do terminal.
fn rgb(c: Color) -> Option<[u8; 3]> {
    match c {
        Color::Rgb(r, g, b) => Some([r, g, b]),
        Color::Indexed(i @ 0..16) => Some(XTERM[i as usize]),
        Color::Indexed(i @ 16..232) => {
            let level = |n: u8| if n == 0 { 0 } else { 55 + n * 40 };
            let i = i - 16;
            Some([level(i / 36), level(i / 6 % 6), level(i % 6)])
        }
        Color::Indexed(i) => Some([8 + (i - 232) * 10; 3]),
        _ => None,
    }
}

/// `k` de 0 (só `a`) a 1 (só `b`). Se uma delas for a cor do terminal, fica `a`.
pub fn mix(a: Color, b: Color, k: f32) -> Color {
    let (Some(x), Some(y)) = (rgb(a), rgb(b)) else { return a };
    let m = |i: usize| (x[i] as f32 + (y[i] as f32 - x[i] as f32) * k).round() as u8;
    Color::Rgb(m(0), m(1), m(2))
}

// ---- contraste ----

/// Quanto a cor do código anda em direção à do texto em cima do trecho exato que mudou.
pub const EXACT: f32 = 0.45;
/// Contraste mínimo do texto, do que é apagado, colorido ou código, e do que é fraco de propósito.
const TEXT: f32 = 7.0;
const READABLE: f32 = 4.5;
const FAINT: f32 = 3.0;

/// Luminância, de 0 (preto) a 1 (branco), como na WCAG. A cor do terminal conta como preto.
fn luminance(c: Color) -> f32 {
    let line = |v: u8| match v as f32 / 255.0 {
        v if v <= 0.04045 => v / 12.92,
        v => ((v + 0.055) / 1.055).powf(2.4),
    };
    let [r, g, b] = rgb(c).unwrap_or_default();
    0.2126 * line(r) + 0.7152 * line(g) + 0.0722 * line(b)
}

/// Contraste entre duas luminâncias, de 1 a 21.
fn ratio(a: f32, b: f32) -> f32 {
    (a.max(b) + 0.05) / (a.min(b) + 0.05)
}

/// Onde o preto e o branco têm o mesmo contraste.
fn is_light(c: Color) -> bool {
    luminance(c) > 0.179
}

/// O extremo que mais aparece neste fundo: preto ou branco.
fn ink(bg: Color) -> Color {
    if is_light(bg) { Color::Rgb(0, 0, 0) } else { Color::Rgb(255, 255, 255) }
}

/// A cor `c`, levada em direção ao preto ou ao branco só o que faltar para ter o contraste `min` em
/// todos os fundos.
fn reach(c: Color, on: &[Color], min: f32) -> Color {
    let backs: Vec<f32> = on.iter().map(|b| luminance(*b)).collect();
    let end = ink(on[0]);
    let good = |c: &Color| {
        let y = luminance(*c);
        backs.iter().all(|b| ratio(y, *b) >= min)
    };
    (0..=33).map(|step| mix(c, end, (step as f32 * 0.03).min(1.0))).find(good).unwrap_or(end)
}

// ---- as cores do terminal ----

/// O que o terminal de verdade respondeu ao abrir: o fundo, o texto e as 16 cores básicas.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Native {
    bg: Color,
    fg: Color,
    ansi: [Color; 16],
}

static NATIVE: OnceLock<Option<Native>> = OnceLock::new();

/// As perguntas que o `Native` precisa: o fundo, o texto e a tabela básica.
fn questions() -> String {
    let table: String = (0..16).map(|i| format!("\x1b]4;{i};?\x1b\\")).collect();
    format!("\x1b]11;?\x1b\\\x1b]10;?\x1b\\{table}")
}

impl Native {
    /// Lê as respostas. None sem a do fundo. O que mais faltar fica com o valor de costume.
    pub fn read(replies: &[u8]) -> Option<Self> {
        let text = String::from_utf8_lossy(replies);
        let mut found = [None; 18];
        for reply in text.split("\x1b]").skip(1) {
            let Some((name, color)) = reply.split_once(";rgb:") else { continue };
            // cada parte tem de 1 a 4 algarismos: os 2 primeiros bastam
            let part = |s: &str| {
                let digits: String = s.chars().take_while(char::is_ascii_hexdigit).take(2).collect();
                u8::from_str_radix(&digits, 16).ok().map(|n| if digits.len() == 1 { n * 17 } else { n })
            };
            let mut parts = color.splitn(3, '/').map(part);
            let (Some(Some(r)), Some(Some(g)), Some(Some(b))) = (parts.next(), parts.next(), parts.next()) else { continue };
            let at = match name.split_once(';') {
                None if name == "11" => 0,
                None if name == "10" => 1,
                Some(("4", n)) => n.parse().map_or(usize::MAX, |n: usize| n.saturating_add(2)),
                _ => continue,
            };
            if let Some(slot) = found.get_mut(at) {
                *slot = Some(Color::Rgb(r, g, b));
            }
        }
        let bg = found[0]?;
        let ansi = std::array::from_fn(|i| found[i + 2].unwrap_or(Color::Indexed(i as u8)));
        Some(Self { bg, fg: found[1].unwrap_or(ink(bg)), ansi })
    }

    /// Em texto, para o `devtator --uso`, que roda dentro do Claude e não tem como perguntar.
    fn code(&self) -> String {
        let colors = [self.bg, self.fg].into_iter().chain(self.ansi);
        colors.map(|c| rgb(c).unwrap_or_default().map(|n| format!("{n:02x}")).concat()).collect()
    }

    fn decode(code: &str) -> Option<Self> {
        let mut colors = (0..18).map(|i| parse_color(&format!("#{}", code.get(i * 6..i * 6 + 6)?)));
        let mut next = || colors.next()?;
        let (bg, fg) = (next()?, next()?);
        let mut ansi = [bg; 16];
        for slot in &mut ansi {
            *slot = next()?;
        }
        Some(Self { bg, fg, ansi })
    }

    fn base(&self) -> Base {
        let c = |i: usize| self.ansi[i];
        Base {
            bg: self.bg,
            fg: self.fg,
            accent: ink(self.bg),
            red: c(1),
            green: c(2),
            yellow: c(3),
            blue: c(4),
            purple: c(5),
            cyan: c(6),
            orange: mix(c(1), c(3), 0.5),
        }
    }
}

/// As cores do terminal. A primeira vez pergunta a ele.
fn native() -> Option<&'static Native> {
    NATIVE.get_or_init(|| Native::read(&ask::terminal(&questions()))).as_ref()
}

/// O que passar ao `devtator --uso`. Vazio se o terminal não respondeu, ou se ninguém perguntou.
pub fn native_code() -> String {
    NATIVE.get().and_then(Option::as_ref).map(Native::code).unwrap_or_default()
}

pub fn set_native_code(code: &str) {
    let _ = NATIVE.set(Native::decode(code));
}

// ---- leitura dos temas ----

/// `"#rrggbb"`.
fn parse_color(s: &str) -> Option<Color> {
    let hex = s.strip_prefix('#')?;
    if hex.len() != 6 || !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    let n = u32::from_str_radix(hex, 16).ok()?;
    Some(Color::Rgb((n >> 16) as u8, (n >> 8) as u8, n as u8))
}

/// O nome da versão no arquivo.
fn section(light: bool) -> &'static str {
    if light { "clara" } else { "escura" }
}

/// Aplica nas cores `slots` as da tabela. Cor inválida fica como estava, e vira um aviso.
fn apply<'a>(
    name: &str,
    table: &toml::Table,
    slots: impl IntoIterator<Item = (&'static str, &'a mut Color)>,
    warnings: &mut Vec<String>,
) {
    for (key, slot) in slots {
        match table.get(key).map(|v| v.as_str()) {
            None | Some(Some("default")) => {} // `default` é do formato antigo: a cor do terminal
            Some(value) => match value.and_then(parse_color) {
                Some(color) => *slot = color,
                None => warnings.push(format!("tema {name}: cor inválida em {key}, usando a padrão")),
            },
        }
    }
}

/// O tema do arquivo na versão pedida. Com uma versão só, é ela. Sem nenhuma, o arquivo é do formato
/// antigo, com as cores fora das versões.
fn parse(name: &str, text: &str, light: bool, warnings: &mut Vec<String>) -> Theme {
    let file: toml::Table = match text.parse() {
        Ok(t) => t,
        Err(e) => {
            warnings.push(format!("tema {name}: arquivo inválido ({})", e.message()));
            return Theme::derive(reserve(light));
        }
    };
    let version = |light| file.get(section(light)).and_then(|v| v.as_table());
    let table = version(light).or_else(|| version(!light)).unwrap_or(&file);
    // o que faltar vem do devtator, na versão que combina com o fundo
    let own = table.get("bg").and_then(|v| v.as_str()).and_then(parse_color);
    let mut base = reserve(own.map_or(light, is_light));
    apply(name, table, base.slots(), warnings);
    let mut theme = Theme::derive(base);
    apply(name, table, theme.slots(), warnings);
    theme
}

/// As 10 cores do tema padrão.
fn reserve(light: bool) -> Base {
    let c = Color::Reset;
    let mut base =
        Base { bg: c, fg: c, accent: c, red: c, green: c, yellow: c, blue: c, purple: c, cyan: c, orange: c };
    let file: toml::Table = BUILTIN[0].1.parse().unwrap_or_default();
    if let Some(table) = file.get(section(light)).and_then(|v| v.as_table()) {
        apply(DEFAULT, table, base.slots(), &mut Vec::new());
    }
    base
}

/// Pasta dos temas do usuário.
pub fn user_dir() -> PathBuf {
    config::dir().join("themes")
}

/// Pastas de temas, na ordem de prioridade: os seus primeiro.
fn dirs() -> Vec<PathBuf> {
    vec![
        user_dir(),
        #[cfg(unix)]
        PathBuf::from(SYSTEM_DIR),
    ]
}

/// Texto do tema: arquivo da primeira pasta que tiver, senão o embutido.
fn find_in(dirs: &[PathBuf], name: &str) -> Option<String> {
    if name.is_empty() || name.contains(std::path::is_separator) {
        return None; // é um nome, não um caminho
    }
    let file = |dir: &PathBuf| fs::read_to_string(dir.join(format!("{name}.toml"))).ok();
    let builtin = || BUILTIN.iter().find(|(n, _)| *n == name).map(|(_, t)| t.to_string());
    let (own, installed) = dirs.split_first()?;
    // os instalados podem ser de outra versão do devtator
    file(own).or_else(builtin).or_else(|| installed.iter().find_map(file))
}

/// O tema com as cores do terminal. Se ele não respondeu, o padrão, pintado, para nunca ficar ilegível.
fn terminal() -> Theme {
    match native() {
        Some(native) => Theme { bg: Color::Reset, paints: false, ..Theme::derive(native.base()) },
        None => Theme::derive(reserve(false)),
    }
}

/// Carrega o tema pelo nome. Nunca falha: o que der errado vira aviso e usa o `devtator`.
fn load(name: &str, light: bool) -> (Theme, Vec<String>) {
    let mut warnings = Vec::new();
    let theme = match find_in(&dirs(), name) {
        _ if name == TERMINAL => terminal(),
        Some(text) => parse(name, &text, light, &mut warnings),
        None => {
            warnings.push(format!("tema {name} não encontrado, usando {DEFAULT}"));
            Theme::derive(reserve(light))
        }
    };
    (theme, warnings)
}

/// O tema da config, com a luz escolhida nela.
pub fn for_config(cfg: &config::Config) -> (Theme, Vec<String>) {
    // o tema terminal não tem duas versões
    load(&cfg.theme, cfg.theme != TERMINAL && lit(cfg.theme_light))
}

/// A versão que esta escolha usa é a clara? A automática segue o fundo do terminal.
fn lit(light: Light) -> bool {
    match light {
        Light::Auto => native().is_some_and(|n| is_light(n.bg)),
        light => light == Light::Light,
    }
}

/// Um tema nas opções: o nome e a cor de destaque dele. No `terminal` ela depende do terminal: None.
pub struct Swatch {
    pub name: String,
    pub accent: Option<Color>,
}

/// Todos os temas, na luz escolhida.
pub fn swatches(light: Light) -> Vec<Swatch> {
    let light = lit(light);
    let accent = |name: &str| (name != TERMINAL).then(|| load(name, light).0.accent);
    names().into_iter().map(|name| Swatch { accent: accent(&name), name }).collect()
}

/// Config de antes dos temas com duas versões: o nome que saiu vira o que ficou no lugar.
pub fn update(cfg: &mut config::Config) {
    if cfg.theme_background.take() == Some(false) {
        cfg.theme = TERMINAL.to_string();
    }
    // um tema seu com o mesmo nome continua valendo
    let gone = OLD.iter().find(|(old, ..)| cfg.theme == *old && find_in(&[user_dir()], old).is_none());
    if let Some((_, new, light)) = gone {
        (cfg.theme, cfg.theme_light) = (new.to_string(), *light);
    }
}

/// Nomes de todos os temas disponíveis: os que vêm com o app primeiro, depois os seus.
fn names() -> Vec<String> {
    let mut names: Vec<String> = BUILTIN.iter().map(|(n, _)| *n).chain([TERMINAL]).map(str::to_string).collect();
    let mut extra = Vec::new();
    for dir in dirs() {
        for entry in fs::read_dir(dir).into_iter().flatten().flatten() {
            let path = entry.path();
            if path.extension() == Some("toml".as_ref()) {
                if let Some(stem) = path.file_stem().and_then(|s| s.to_str()) {
                    if !names.iter().any(|n| n == stem) && !extra.iter().any(|n: &String| n == stem) {
                        extra.push(stem.to_string());
                    }
                }
            }
        }
    }
    extra.sort();
    names.extend(extra);
    names
}

#[cfg(test)]
mod tests {
    use super::*;

    const DARK: Native = Native { bg: Color::Rgb(0x17, 0x14, 0x21), fg: Color::Rgb(0xd0, 0xcf, 0xcc), ansi: GNOME };
    const LIGHT: Native = Native { bg: Color::Rgb(255, 255, 255), fg: Color::Rgb(0x17, 0x14, 0x21), ansi: GNOME };
    const GNOME: [Color; 16] = [
        Color::Rgb(0x17, 0x14, 0x21), Color::Rgb(0xc0, 0x1c, 0x28), Color::Rgb(0x26, 0xa2, 0x69), Color::Rgb(0xa2, 0x73, 0x4c),
        Color::Rgb(0x12, 0x48, 0x8b), Color::Rgb(0xa3, 0x47, 0xba), Color::Rgb(0x2a, 0xa1, 0xb3), Color::Rgb(0xd0, 0xcf, 0xcc),
        Color::Rgb(0x5e, 0x5c, 0x64), Color::Rgb(0xf6, 0x61, 0x51), Color::Rgb(0x33, 0xd1, 0x7a), Color::Rgb(0xe9, 0xad, 0x0c),
        Color::Rgb(0x2a, 0x7b, 0xde), Color::Rgb(0xc0, 0x61, 0xcb), Color::Rgb(0x33, 0xc7, 0xde), Color::Rgb(0xff, 0xff, 0xff),
    ];

    fn builtin(i: usize, light: bool) -> Theme {
        let mut warnings = Vec::new();
        let theme = parse(BUILTIN[i].0, BUILTIN[i].1, light, &mut warnings);
        assert!(warnings.is_empty(), "{warnings:?}");
        theme
    }

    /// Todos os temas, nas duas luzes, e as cores de alguns terminais.
    fn every() -> Vec<(String, Theme)> {
        let files = (0..BUILTIN.len()).flat_map(|i| [false, true].map(|light| (i, light)));
        let mut all: Vec<_> =
            files.map(|(i, light)| (format!("{} {}", BUILTIN[i].0, section(light)), builtin(i, light))).collect();
        // a tabela do xterm e um fundo cinza no meio do caminho são os piores casos
        let xterm: [Color; 16] = std::array::from_fn(|i| Color::Indexed(i as u8));
        let gray = Color::Rgb(0x55, 0x55, 0x55);
        for (name, native) in [
            ("terminal escuro", DARK),
            ("terminal claro", LIGHT),
            ("xterm", Native { bg: Color::Rgb(0, 0, 0), fg: XTERM[7].into(), ansi: xterm }),
            ("cinza", Native { bg: gray, fg: gray, ansi: xterm }),
        ] {
            all.push((name.to_string(), Theme::derive(native.base())));
        }
        all
    }

    fn contrast(a: Color, b: Color) -> f32 {
        ratio(luminance(a), luminance(b))
    }

    #[test]
    fn todo_tema_e_legivel() {
        for (name, t) in every() {
            let check = |what: &str, text: &[Color], on: &[Color], min: f32| {
                for (i, a) in text.iter().enumerate() {
                    for (j, b) in on.iter().enumerate() {
                        let got = contrast(*a, *b);
                        assert!(got >= min, "{name}: {what} {i} no fundo {j} com contraste {got:.2}");
                    }
                }
            };
            let screen = [t.bg, t.raised, t.select];
            let lines = [t.added_line, t.removed_line];
            let gray = name == "cinza"; // ali nem o branco chega a 7 em tudo
            check("texto", &[t.fg], &[&screen[..], &lines, &[t.added_text, t.removed_text]].concat(), if gray { 4.0 } else { TEXT });
            if gray {
                continue;
            }
            let ui = [t.muted, t.accent, t.ok, t.warn, t.error, t.added, t.removed];
            check("interface", &ui, &[&screen[..], &lines].concat(), READABLE);
            check("seleção do mouse", &[t.fg], &[t.marked], READABLE);
            check("fraco", &[t.faint], &[t.bg, t.raised], FAINT);
            let code = [t.keyword, t.control, t.function, t.string, t.number, t.comment, t.kind, t.variable];
            check("código", &code, &[t.bg, lines[0], lines[1]], READABLE);
            check("trecho", &code.map(|c| mix(c, t.fg, EXACT)), &[t.added_text, t.removed_text], READABLE);
            // o texto em cima do destaque e da cor de um projeto usa a do fundo
            check("botão e etiqueta", &[t.paper], &[&t.projects[..], &[t.accent]].concat(), READABLE);
            check("nome da aba", &t.projects, &[t.select], READABLE);
            for back in t.projects.iter().chain([&t.accent]) {
                check("tecla do botão", &[t.soft_on(*back)], &[*back], READABLE);
            }
            check("uso", &[t.usage_low, t.usage_high, t.usage_full], &[t.bg], READABLE);
            // as 16 cores dos programas, soltas e uma em cima da outra
            for i in 0..16 {
                let (fg, bg) = t.program(Color::Indexed(i), Color::Reset);
                assert!(contrast(fg, bg) >= READABLE, "{name}: cor {i}");
                for text in [Color::Reset, Color::Indexed(0), Color::Indexed(7), Color::Indexed(15)] {
                    let (fg, bg) = t.program(text, Color::Indexed(i));
                    assert!(contrast(fg, bg) >= READABLE, "{name}: {text:?} em cima da cor {i}");
                }
            }
        }
    }

    /// `cargo test confere_a_previa -- --ignored --nocapture`: as cores de cada tema, para comparar.
    #[test]
    #[ignore = "só mostra"]
    fn confere_a_previa() {
        let hex = |c: Color| rgb(c).unwrap().map(|n| format!("{n:02x}")).concat();
        for (name, t) in every().iter().take(2 * BUILTIN.len()) {
            let all = [
                t.bg, t.fg, t.accent, t.raised, t.select, t.line, t.muted, t.faint, t.error, t.ok, t.warn, t.marked,
                t.added_line, t.added_text, t.removed_line, t.removed_text, t.keyword, t.control, t.function, t.string,
                t.number, t.comment, t.kind, t.variable,
            ];
            println!("{name} {}", all.iter().chain(&t.projects).map(|c| hex(*c)).collect::<Vec<_>>().join(" "));
        }
    }

    #[test]
    fn cores_dos_programas() {
        let t = builtin(0, true);
        assert_eq!(t.program(Color::Reset, Color::Reset), (t.fg, t.bg));
        let exact = (Color::Rgb(1, 2, 3), Color::Indexed(200));
        assert_eq!(t.program(exact.0, exact.1), exact); // cor exata passa como veio
        assert_eq!(t.program(Color::Indexed(15), Color::Indexed(24)).0, Color::Rgb(255, 255, 255));

        let ask = |q: &str| t.answer(q.as_bytes(), true).map(|a| String::from_utf8(a).unwrap());
        assert_eq!(ask("\x1b]11;?\x07").unwrap(), "\x1b]11;rgb:fbfb/fbfb/fcfc\x07");
        assert_eq!(ask("\x1b]10;?;?\x1b\\").unwrap(), "\x1b]10;rgb:2424/2626/2b2b\x1b\\\x1b]11;rgb:fbfb/fbfb/fcfc\x1b\\");
        assert!(ask("\x1b]4;1;?;200;?\x07").unwrap().contains("\x1b]4;200;rgb:ffff/0000/d7d7\x07"));
        assert_eq!(ask("\x1b[?996n").unwrap(), "\x1b[?997;2n");

        assert_eq!(ask("\x1b[c"), None);
        assert_eq!(t.cursor(), "\x1b]12;#24262b\x07");

        // no tema terminal, quem pinta e quem responde é o terminal
        let own = Theme { paints: false, ..t };
        assert_eq!(own.cursor(), CURSOR_BACK);
        assert_eq!(own.program(Color::Reset, Color::Indexed(1)), (Color::Reset, Color::Indexed(1)));
    }

    #[test]
    fn le_as_cores_do_terminal() {
        let replies = "\x1b]11;rgb:1717/1414/2121\x1b\\\x1b]10;rgb:d/c/b\x07\x1b]4;1;rgb:c0c0/1c1c/2828\x1b\\\x1b]4;99;rgb:1/1/1\x07\x1b[?62;c";
        let native = Native::read(replies.as_bytes()).unwrap();
        assert_eq!((native.bg, native.fg), (DARK.bg, Color::Rgb(0xdd, 0xcc, 0xbb)));
        assert_eq!((native.ansi[1], native.ansi[2]), (GNOME[1], Color::Indexed(2)));
        assert_eq!(Native::read(b"\x1b]10;rgb:d/c/b\x07\x1b[?62;c"), None);
        assert_eq!(Native::decode(&DARK.code()), Some(DARK));
        assert!(Native::decode("").is_none() && Native::decode(&DARK.code()[1..]).is_none());
        assert_eq!(questions().matches('?').count(), 18);
    }

    #[test]
    fn corta_o_caminho_e_mantem_o_nome() {
        let t = builtin(0, false);
        let name = Style::new().fg(t.fg);
        let text = |max| -> String { t.path("grupo/sub/projeto", &[], name, max).iter().map(|s| s.content.as_ref()).collect() };
        assert_eq!(text(17), "grupo/sub/projeto");
        assert_eq!(text(12), "…sub/projeto");
        assert_eq!(text(8), "…projeto");
        assert_eq!(text(5), "proj…"); // nem o nome cabe
        assert_eq!(text(0), "…");
        let line = t.path("grupo/api", &[6], name, 20);
        assert_eq!(line.spans[1].style.fg, Some(t.muted)); // pasta de cima
        assert!(line.spans[7].style.add_modifier.contains(Modifier::UNDERLINED)); // letra que casou
        assert_eq!(line.spans[8].style, name);
    }

    #[test]
    fn apaga_em_direcao_ao_fundo() {
        let t = builtin(0, false);
        assert_eq!(mix(Color::Rgb(0, 0, 0), Color::Rgb(200, 100, 50), 0.5), Color::Rgb(100, 50, 25));
        assert_eq!(mix(Color::Reset, t.bg, 0.5), Color::Reset);
        assert_eq!(t.dim_color(Color::Reset), Color::Reset);
        let Color::Rgb(r, g, b) = t.dim_color(Color::Indexed(196)) else { panic!() };
        assert!(r.abs_diff(g) < 4 && g.abs_diff(b) < 8 && r < 0x40, "{r} {g} {b}"); // cinza escuro
    }

    #[test]
    fn le_temas() {
        assert_eq!(parse_color("#5fd7ff"), Some(Color::Rgb(0x5f, 0xd7, 0xff)));
        assert!(["azul", "#12345", "#gggggg", "default"].iter().all(|c| parse_color(c).is_none()));

        let read = |text: &str, light: bool| {
            let mut warnings = Vec::new();
            (parse("meu", text, light, &mut warnings), warnings.len())
        };
        // o que falta vem do devtator, e uma cor inválida também
        let (t, warnings) = read("[escura]\naccent = \"#ff9999\"\nfg = \"azul\"\n", false);
        assert_eq!((t.accent, t.bg, t.fg, warnings), (Color::Rgb(0xff, 0x99, 0x99), builtin(0, false).bg, builtin(0, false).fg, 1));
        // uma versão só vale nas duas luzes
        assert_eq!(read("[clara]\nbg = \"#ffffff\"\n", false).0.paper, Color::Rgb(255, 255, 255));
        // uma cor calculada pode ser trocada, e fica como está escrita
        assert_eq!(read("[escura]\nkeyword = \"#222222\"\n", false).0.keyword, Color::Rgb(0x22, 0x22, 0x22));

        // o formato antigo: sem versões, e o fundo diz se é claro
        let (t, warnings) = read("bg = \"#f4efe4\"\nfg = \"#2b2620\"\nmuted = \"#6b604f\"\nbase = \"x\"\nok = \"default\"\n", false);
        assert_eq!((t.light, t.paper, t.muted, warnings), (true, Color::Rgb(0xf4, 0xef, 0xe4), Color::Rgb(0x6b, 0x60, 0x4f), 0));
        assert_ne!(t.ok, Color::Reset);

        assert_eq!(read("isso não é toml", true), (builtin(0, true), 1));
    }

    #[test]
    fn config_antiga_vira_o_tema_novo() {
        let new = |theme: &str, background| {
            let mut cfg = config::Config { theme: theme.into(), theme_background: background, ..Default::default() };
            update(&mut cfg);
            assert_eq!(cfg.theme_background, None);
            (cfg.theme, cfg.theme_light)
        };
        assert_eq!(new("nao-existe-xyz", Some(true)), ("nao-existe-xyz".into(), Light::Auto));
        assert_eq!(new("devtator", Some(false)), (TERMINAL.into(), Light::Auto));
        assert_eq!(new("floresta", None), ("floresta".into(), Light::Auto));
        for (old, now, light) in OLD {
            if find_in(&[user_dir()], old).is_none() {
                assert_eq!(new(old, None), (now.to_string(), light));
            }
        }
    }

    #[test]
    fn tema_do_usuario_tem_prioridade() {
        let tmp = std::env::temp_dir().join(format!("devtator-theme-{}", std::process::id()));
        let (user, system) = (tmp.join("user"), tmp.join("system"));
        fs::create_dir_all(&user).unwrap();
        fs::create_dir_all(&system).unwrap();
        fs::write(user.join("devtator.toml"), "accent = \"#010203\"").unwrap();
        fs::write(system.join("devtator.toml"), "accent = \"#ffffff\"").unwrap();
        let dirs = [user.clone(), system.clone()];

        assert_eq!(find_in(&dirs, "devtator").unwrap(), "accent = \"#010203\"");
        assert!(find_in(&dirs, "brasa").unwrap().contains("#f0a24a")); // embutido
        assert_eq!(find_in(&dirs, "nao-existe"), None);
        assert_eq!(find_in(&dirs, "../user/devtator"), None); // só nome, nunca caminho
        fs::remove_dir_all(&tmp).unwrap();
    }
}
