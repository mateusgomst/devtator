//! A tela de opções: as seções em cima, as opções de uma delas e uma miniatura do devtator, que mostra
//! cada mudança na hora. Tudo é salvo na hora, sem passo de salvar. Ver docs/specs/15-tela-de-opcoes.md

use ratatui::Frame;
use ratatui::buffer::Buffer;
use ratatui::crossterm::event::{KeyCode, KeyEvent};
use ratatui::layout::{Position, Rect};

use crate::config::{self, Config, HARNESSES, Light};
use crate::diff::Sample;
use crate::input::{self, TextInput};
use crate::letters::put_in as put;
use crate::menu::Answer;
use crate::mini::{self, Part};
use crate::theme::{self, Swatch, Theme, truncate};

/// Menos colunas que isso: sem a miniatura.
const MIN_MINI: u16 = 80;
/// O conteúdo não passa disso: numa janela enorme, ele fica junto, no centro.
const MAX_WIDTH: u16 = 112;
const MAX_ROWS: u16 = 18;
/// Largura das opções, ao lado da miniatura.
const LIST: u16 = 38;
/// Onde começa o rótulo e onde começa o valor, dentro da lista.
const LABEL: u16 = 2;
const VALUE: u16 = 18;
/// Linhas da ajuda.
const HELP: u16 = 3;
/// Quantas sugestões de pasta dá para escolher, e quantos temas aparecem de uma vez.
const SUGGESTIONS: usize = 5;
const THEMES: usize = 9;

const HARNESS_HELP: &str = "Harness que abre na pasta.";
const PERMISSION_HELP: &str = "Se ele pergunta antes de mudar arquivos e rodar comandos.\nSem pedir, ele faz tudo sozinho. Use só onde você confia.";

/// As seções, cada uma com a parte do devtator que a miniatura mostra.
const SECTIONS: [(&str, Part); 5] = [
    ("busca", Part::Search),
    ("harness", Part::Harness),
    ("aparência", Part::Session),
    ("diff", Part::Diff),
    ("gerente", Part::Manager),
];

/// A seção, o rótulo e o que a linha edita: chave do Config, ou `permission` e `command`, que são partes
/// do harness.
const ITEMS: [(usize, &str, &str); 14] = [
    (0, "pasta base", "base_dir"),
    (0, "pastas ocultas", "show_hidden"),
    (1, "harness", "harness"),
    (1, "permissão", "permission"),
    (1, "comando", "command"),
    (1, "editor", "editor"),
    (2, "tema", "theme"),
    (2, "luz", "theme_light"),
    (3, "modo", "diff_side_by_side"),
    (3, "destaque", "diff_exact"),
    (3, "cores do código", "diff_colors"),
    (4, "modelo", "manager_model"),
    (4, "permissão", "manager_skip_permissions"),
    (4, "outras contas", "claude_dirs"),
];

/// Os apelidos que o Claude aceita para o modelo.
const MODELS: [&str; 4] = ["opus", "sonnet", "haiku", "fable"];

/// Opções editadas como texto (Enter edita) em vez de ←→.
fn is_text(key: &str) -> bool {
    matches!(key, "base_dir" | "command" | "claude_dirs")
}

/// A ajuda de uma opção.
fn desc(key: &str) -> &'static str {
    match key {
        "harness" => HARNESS_HELP,
        "permission" => PERMISSION_HELP,
        "command" => config::desc("harness"),
        k => config::desc(k),
    }
}

fn index_of(key: &str) -> usize {
    ITEMS.iter().position(|i| i.2 == key).unwrap_or(0)
}

fn first_of(section: usize) -> usize {
    ITEMS.iter().position(|i| i.0 == section).unwrap_or(0)
}

/// O que uma opção mostra com esta config.
fn value(c: &Config, key: &str) -> String {
    match key {
        "base_dir" => config::display(&config::expand_home(&c.base_dir)),
        "show_hidden" => if c.show_hidden { "mostra" } else { "não mostra" }.to_string(),
        "harness" => config::preset(&c.harness).map_or("outro", |(i, _)| HARNESSES[i].0).to_string(),
        "permission" => match config::preset(&c.harness) {
            Some((_, false)) => "pede",
            Some((_, true)) => "não pede",
            None => "a do seu comando",
        }
        .to_string(),
        "command" => c.harness.clone(),
        "editor" => if c.editor { "ligado" } else { "desligado" }.to_string(),
        "theme" => c.theme.clone(),
        "theme_light" if c.theme == theme::TERMINAL => "a do terminal".to_string(),
        "theme_light" => Light::ALL.iter().find(|(l, _)| *l == c.theme_light).map_or("", |(_, name)| name).to_string(),
        "diff_side_by_side" => if c.diff_side_by_side { "lateral" } else { "em sequência" }.to_string(),
        "diff_exact" => if c.diff_exact { "linha e trecho" } else { "só a linha" }.to_string(),
        "diff_colors" => if c.diff_colors { "ligadas" } else { "desligadas" }.to_string(),
        "manager_model" => c.manager_model.clone(),
        "manager_skip_permissions" => if c.manager_skip_permissions { "não pede" } else { "pede" }.to_string(),
        "claude_dirs" if c.claude_dirs.is_empty() => "nenhuma".to_string(),
        "claude_dirs" => c.claude_dirs.join(", "),
        _ => String::new(),
    }
}

/// A config com esta opção no padrão. As outras ficam como estão.
fn original(c: &Config, key: &str) -> Config {
    let (mut c, d) = (c.clone(), Config::default());
    let free = config::preset(&c.harness).is_some_and(|(_, free)| free);
    match key {
        "base_dir" => c.base_dir = d.base_dir,
        "show_hidden" => c.show_hidden = d.show_hidden,
        "harness" => c.harness = if free { HARNESSES[0].2 } else { HARNESSES[0].1 }.to_string(),
        "permission" if free => c.harness = config::switch_permission(&c.harness).unwrap_or(c.harness),
        "command" => c.harness = d.harness,
        "editor" => c.editor = d.editor,
        "theme" => c.theme = d.theme,
        "theme_light" if c.theme != theme::TERMINAL => c.theme_light = d.theme_light,
        "diff_side_by_side" => c.diff_side_by_side = d.diff_side_by_side,
        "diff_exact" => c.diff_exact = d.diff_exact,
        "diff_colors" => c.diff_colors = d.diff_colors,
        "manager_model" => c.manager_model = d.manager_model,
        "manager_skip_permissions" => c.manager_skip_permissions = d.manager_skip_permissions,
        "claude_dirs" => c.claude_dirs = d.claude_dirs,
        _ => {}
    }
    c
}

/// Letra minúscula e sem acento, para a procura.
fn plain(text: &str) -> String {
    let bare = |c| match c {
        'á' | 'à' | 'â' | 'ã' => 'a',
        'é' | 'ê' => 'e',
        'í' => 'i',
        'ó' | 'ô' | 'õ' => 'o',
        'ú' => 'u',
        'ç' => 'c',
        c => c,
    };
    text.chars().flat_map(char::to_lowercase).map(bare).collect()
}

/// O texto em linhas de até `width` colunas, sem cortar palavras.
fn wrap(text: &str, width: usize) -> Vec<String> {
    let mut lines: Vec<String> = Vec::new();
    for word in text.split_whitespace() {
        match lines.last_mut() {
            Some(line) if line.chars().count() + 1 + word.chars().count() <= width => {
                line.push(' ');
                line.push_str(word);
            }
            _ => lines.push(word.to_string()),
        }
    }
    lines
}

// ---- onde fica cada parte ----

/// Só depende do tamanho do terminal: nada muda de lugar conforme a opção.
struct Places {
    /// As seções. O `‹` fica na primeira coluna.
    tabs: Rect,
    list: Rect,
    /// Embaixo da lista. Sem altura em terminal baixo.
    help: Rect,
    mini: Option<Rect>,
    keys: Rect,
}

fn places(area: Rect) -> Places {
    let wide = area.width >= MIN_MINI;
    let width = if wide { (area.width - 4).min(MAX_WIDTH) } else { area.width };
    let all = Rect { x: area.x + (area.width - width) / 2, width, ..area };
    // com espaço, uma linha em branco em volta de cada parte
    let gap = (area.height >= 14) as u16;
    let row = |y: u16| Rect { y: area.y + y.min(area.height), height: 1, ..all }.intersection(area);
    let top = 1 + 2 * gap;
    let height = area.height.saturating_sub(top + 1 + 2 * gap).min(MAX_ROWS);
    let body = Rect { y: row(top).y, height, ..all };
    let help = if height >= 7 { HELP } else { 0 };
    let list = Rect { width: if wide { LIST } else { width }, height: height - help, ..body };
    let mini = Rect { x: list.right() + 2, width: width.saturating_sub(LIST + 2), ..body };
    Places {
        tabs: row(gap),
        list,
        help: Rect { y: list.bottom(), height: help, ..list },
        mini: (wide && height >= 8).then_some(mini),
        keys: row(area.height.saturating_sub(1 + gap)),
    }
}

/// Uma linha da lista.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Row {
    Blank,
    Item(usize),
    /// Um ponto para cada tema, embaixo da opção `tema`.
    Themes,
}

/// Quantas sugestões de pasta cabem, com o aviso embaixo.
fn shown(folders: Rect) -> usize {
    (folders.height.saturating_sub(1) as usize).min(SUGGESTIONS)
}

/// Onde fica o nome de cada seção.
fn tabs(area: Rect) -> [Rect; SECTIONS.len()] {
    let mut x = area.x + LABEL;
    SECTIONS.map(|(name, _)| {
        let width = name.chars().count() as u16;
        let tab = Rect { x, width, ..area }.intersection(area);
        x += width + 3;
        tab
    })
}

enum Status {
    Idle,
    Saved,
    Failed(String),
}

/// A procura de uma opção.
struct Find {
    input: TextInput,
    pick: usize,
    /// A opção de antes, para o Esc.
    from: usize,
}

pub struct Options {
    cfg: Config,
    /// Tema da config em edição: a tela muda de cor na hora.
    theme: Theme,
    row: usize,
    /// Todos os temas, na luz escolhida.
    themes: Vec<Swatch>,
    sample: Sample,
    editing: Option<TextInput>,
    /// A sugestão de pasta escolhida.
    pick: usize,
    find: Option<Find>,
    status: Status,
}

impl Options {
    pub fn new(cfg: &Config) -> Self {
        Self {
            theme: theme::for_config(cfg).0,
            cfg: cfg.clone(),
            row: index_of("theme"),
            themes: theme::swatches(cfg.theme_light),
            sample: Sample::new(),
            editing: None,
            pick: 0,
            find: None,
            status: Status::Idle,
        }
    }

    pub fn saved(&mut self) {
        self.status = Status::Saved;
    }

    pub fn fail(&mut self, msg: String) {
        self.status = Status::Failed(msg);
    }

    fn now(&self) -> &'static str {
        ITEMS[self.row].2
    }

    fn part(&self) -> Part {
        SECTIONS[ITEMS[self.row].0].1
    }

    /// Vai para uma opção, e larga o que estava pela metade.
    fn go(&mut self, row: usize) {
        (self.row, self.editing, self.find) = (row, None, None);
    }

    /// As linhas que cabem em `room`. Se faltar espaço, rola até a opção escolhida.
    fn rows(&self, room: usize) -> Vec<Row> {
        let mut rows = Vec::new();
        if self.find.is_some() {
            rows.extend(self.found().into_iter().map(Row::Item));
        } else {
            let own: Vec<usize> = (0..ITEMS.len()).filter(|i| ITEMS[*i].0 == ITEMS[self.row].0).collect();
            let airy = room > own.len() * 2;
            for i in own {
                if airy && !rows.is_empty() {
                    rows.push(Row::Blank);
                }
                rows.push(Row::Item(i));
                if airy && ITEMS[i].2 == "theme" {
                    rows.push(Row::Themes);
                }
            }
        }
        let last = rows.iter().position(|r| *r == Row::Item(self.row)).unwrap_or(0);
        if rows.len() > room {
            rows.drain(..(last + 1).saturating_sub(room));
            rows.truncate(room);
        }
        rows
    }

    /// Onde as linhas começam. Procurando, o campo fica em cima delas.
    fn list(&self, places: &Places) -> Rect {
        let field = if self.find.is_some() { 2.min(places.list.height) } else { 0 };
        Rect { y: places.list.y + field, height: places.list.height - field, ..places.list }
    }

    /// Os temas que aparecem como pontos: todos, ou os que ficam em volta do escolhido.
    fn dots(&self) -> std::ops::Range<usize> {
        let n = self.themes.len().min(THEMES);
        let chosen = self.themes.iter().position(|s| s.name == self.cfg.theme).unwrap_or(0);
        let start = chosen.saturating_sub(n / 2).min(self.themes.len() - n);
        start..start + n
    }

    /// Onde ficam as sugestões de pasta e o aviso: embaixo do campo, que é a primeira opção da busca, e
    /// na coluna dele. A barra da escolhida fica uma coluna antes.
    fn folders(&self, places: &Places) -> Rect {
        let Places { list, help, .. } = *places;
        let y = (list.y + 1).min(help.bottom());
        let x = (list.x + VALUE - 1).min(list.right());
        Rect { x, y, width: list.right() - x, height: help.bottom() - y }
    }

    // ---- mudar ----

    /// `←` `→` numa opção. Devolve se o valor mudou.
    fn change(&mut self, key: &str, delta: i64) -> bool {
        let c = &mut self.cfg;
        match key {
            "show_hidden" => c.show_hidden = !c.show_hidden,
            "harness" => c.harness = config::next_harness(&c.harness, delta),
            "permission" => match config::switch_permission(&c.harness) {
                Some(cmd) => c.harness = cmd,
                None => return false,
            },
            "editor" => c.editor = !c.editor,
            "theme" => {
                let n = self.themes.len() as i64;
                let i = self.themes.iter().position(|t| t.name == c.theme).unwrap_or(0) as i64;
                c.theme = self.themes[(i + delta).rem_euclid(n) as usize].name.clone();
            }
            "theme_light" if c.theme == theme::TERMINAL => return false,
            "theme_light" => {
                let i = Light::ALL.iter().position(|(l, _)| *l == c.theme_light).unwrap_or(0) as i64;
                c.theme_light = Light::ALL[(i + delta).rem_euclid(Light::ALL.len() as i64) as usize].0;
            }
            "diff_side_by_side" => c.diff_side_by_side = !c.diff_side_by_side,
            "diff_exact" => c.diff_exact = !c.diff_exact,
            "diff_colors" => c.diff_colors = !c.diff_colors,
            "manager_model" => {
                // um modelo seu: → vai para o primeiro da lista, ← para o último
                let now = MODELS.iter().position(|model| *model == c.manager_model);
                let now = now.map_or(if delta > 0 { -1 } else { 0 }, |i| i as i64);
                c.manager_model = MODELS[(now + delta).rem_euclid(MODELS.len() as i64) as usize].into();
            }
            "manager_skip_permissions" => c.manager_skip_permissions = !c.manager_skip_permissions,
            _ => return false,
        }
        true
    }

    fn turn(&mut self, delta: i64) -> Answer {
        let light = self.cfg.theme_light;
        if self.change(self.now(), delta) { self.changed(light) } else { Answer::None }
    }

    /// Avisa o loop principal para salvar, e já aplica o tema na tela. `light` é a luz de antes.
    fn changed(&mut self, light: Light) -> Answer {
        self.theme = theme::for_config(&self.cfg).0;
        if self.cfg.theme_light != light {
            self.themes = theme::swatches(self.cfg.theme_light);
        }
        Answer::Changed(self.cfg.clone())
    }

    fn reset(&mut self) -> Answer {
        let cfg = original(&self.cfg, self.now());
        if cfg == self.cfg {
            return Answer::None;
        }
        // sem a pasta, fechar as opções voltaria à primeira vez
        if self.now() == "base_dir" && config::resolve_dir(&cfg.base_dir).is_none() {
            self.fail(format!("o padrão é {}, que não existe aqui", cfg.base_dir));
            return Answer::None;
        }
        let light = std::mem::replace(&mut self.cfg, cfg).theme_light;
        self.changed(light)
    }

    fn start_edit(&mut self) {
        let text = match self.now() {
            "base_dir" => self.cfg.base_dir.clone(),
            "claude_dirs" => self.cfg.claude_dirs.join(", "),
            _ => self.cfg.harness.clone(),
        };
        self.editing = Some(TextInput::new(text));
        self.pick = 0;
    }

    // ---- teclado e mouse ----

    pub fn key(&mut self, key: KeyEvent) -> Answer {
        self.status = Status::Idle;
        if self.editing.is_some() {
            return self.key_edit(key);
        }
        if self.find.is_some() {
            self.key_find(key);
            return Answer::None;
        }
        let (n, section) = (ITEMS.len(), ITEMS[self.row].0);
        match key.code {
            KeyCode::Esc | KeyCode::F(2) => return Answer::Back,
            KeyCode::Up => self.row = (self.row + n - 1) % n,
            KeyCode::Down => self.row = (self.row + 1) % n,
            KeyCode::Tab => self.row = first_of((section + 1) % SECTIONS.len()),
            KeyCode::BackTab => self.row = first_of((section + SECTIONS.len() - 1) % SECTIONS.len()),
            KeyCode::Char('/') => self.find = Some(Find { input: TextInput::default(), pick: 0, from: self.row }),
            KeyCode::Char('r' | 'R') if !input::holds_ctrl(key) => return self.reset(),
            KeyCode::Enter if is_text(self.now()) => self.start_edit(),
            KeyCode::Left => return self.turn(-1),
            KeyCode::Right | KeyCode::Enter => return self.turn(1),
            _ => {}
        }
        Answer::None
    }

    /// As opções que têm o texto procurado. As que têm no nome vêm primeiro.
    fn found(&self) -> Vec<usize> {
        let query = self.find.as_ref().map_or(String::new(), |f| plain(f.input.text.trim()));
        let choices = |key: &str| match key {
            "harness" => HARNESSES.map(|h| h.0).join(" "),
            "theme" => self.themes.iter().map(|t| t.name.as_str()).collect::<Vec<_>>().join(" "),
            "diff_side_by_side" => "em sequência lateral".to_string(),
            "diff_colors" => "ligadas desligadas".to_string(),
            "manager_model" => MODELS.join(" "),
            _ => String::new(),
        };
        let has = |i: &usize| {
            let (section, label, key) = ITEMS[*i];
            let all = [label, SECTIONS[section].0, &value(&self.cfg, key), &choices(key), desc(key)].join(" ");
            plain(&all).contains(&query)
        };
        let mut found: Vec<usize> = (0..ITEMS.len()).filter(has).collect();
        found.sort_by_key(|i| !plain(ITEMS[*i].1).contains(&query));
        found
    }

    fn key_find(&mut self, key: KeyEvent) {
        let found = self.found();
        let Some(find) = &mut self.find else { return };
        let n = found.len().max(1);
        match key.code {
            KeyCode::Esc | KeyCode::F(2) => {
                let from = find.from;
                return self.go(from);
            }
            KeyCode::Enter if found.is_empty() => {}
            KeyCode::Enter => {
                let row = found[find.pick.min(n - 1)];
                return self.go(row);
            }
            KeyCode::Up => find.pick = (find.pick + n - 1) % n,
            KeyCode::Down => find.pick = (find.pick + 1) % n,
            _ => {
                if find.input.key(key) {
                    find.pick = 0;
                }
            }
        }
        let pick = find.pick;
        if let Some(row) = self.found().get(pick) {
            self.row = *row;
        }
    }

    /// A primeira sugestão de pasta que aparece: a escolhida está sempre à vista.
    fn skip(&self, folders: Rect) -> usize {
        (self.pick + 1).saturating_sub(shown(folders).max(1))
    }

    /// Clique: na seção abre, no nome da opção escolhe, no valor muda (`‹` volta) ou edita, no ponto troca
    /// o tema e na miniatura vai às opções daquela parte. No `‹` de cima, sai.
    pub fn click(&mut self, at: Position, area: Rect) -> Answer {
        self.status = Status::Idle;
        let places = places(area);
        let folders = self.folders(&places);
        let skip = self.skip(folders);
        if let Some(ed) = &mut self.editing {
            if ITEMS[self.row].2 != "base_dir" || !folders.contains(at) {
                self.editing = None;
            } else if ((at.y - folders.y) as usize) < shown(folders)
                && let Some((name, _)) = input::suggestions(ed).get(skip + (at.y - folders.y) as usize)
            {
                input::accept(ed, name);
                self.pick = 0;
            }
            return Answer::None;
        }
        if places.tabs.contains(at) {
            if at.x < places.tabs.x + LABEL {
                return Answer::Back;
            }
            let tab = tabs(places.tabs).iter().position(|tab| tab.contains(at));
            tab.into_iter().for_each(|i| self.go(first_of(i)));
            return Answer::None;
        }
        if let Some(area) = places.mini.filter(|mini| mini.contains(at)) {
            let part = mini::part_at(self.part(), area, at);
            let section = SECTIONS.iter().position(|(_, p)| Some(*p) == part && *p != self.part());
            section.into_iter().for_each(|i| self.go(first_of(i)));
            return Answer::None;
        }
        let list = self.list(&places);
        if !list.contains(at) {
            return Answer::None;
        }
        let x = at.x.checked_sub(list.x + VALUE);
        match (self.rows(list.height as usize).get((at.y - list.y) as usize), x) {
            (Some(Row::Themes), Some(x)) => {
                let theme = self.dots().nth(x as usize / 2).filter(|i| self.themes[*i].name != self.cfg.theme);
                self.go(index_of("theme"));
                let Some(i) = theme else { return Answer::None };
                self.cfg.theme = self.themes[i].name.clone();
                self.changed(self.cfg.theme_light)
            }
            (Some(&Row::Item(i)), x) => {
                self.go(i);
                match x {
                    None => Answer::None,
                    Some(_) if is_text(self.now()) => {
                        self.start_edit();
                        Answer::None
                    }
                    Some(x) => self.turn(if x < 2 { -1 } else { 1 }),
                }
            }
            _ => Answer::None,
        }
    }

    fn key_edit(&mut self, key: KeyEvent) -> Answer {
        let (base, dirs) = (self.now() == "base_dir", self.now() == "claude_dirs");
        let light = self.cfg.theme_light;
        let Some(ed) = self.editing.as_mut() else { return Answer::None };
        let sugg = if base { input::suggestions(ed) } else { Vec::new() };
        let shown = sugg.len().min(SUGGESTIONS);
        match key.code {
            KeyCode::Esc => self.editing = None,
            KeyCode::Tab => {
                if let Some((name, _)) = sugg.get(self.pick) {
                    input::accept(ed, name);
                    self.pick = 0;
                }
            }
            KeyCode::Up if shown > 0 => self.pick = (self.pick + shown - 1) % shown,
            KeyCode::Down if shown > 0 => self.pick = (self.pick + 1) % shown,
            KeyCode::Enter if base => match config::resolve_dir(&ed.text) {
                Some(dir) => {
                    self.cfg.base_dir = config::text(&dir);
                    self.editing = None;
                    return self.changed(light);
                }
                // pasta inválida: Enter completa com a sugestão, igual ao Tab
                None => match sugg.get(self.pick) {
                    Some((name, _)) => {
                        input::accept(ed, name);
                        self.pick = 0;
                    }
                    None => self.fail("pasta não existe".into()),
                },
            },
            KeyCode::Enter if dirs => {
                let dirs: Vec<_> = ed.text.split(',').map(str::trim).filter(|dir| !dir.is_empty()).collect();
                if let Some(wrong) = dirs.iter().find(|dir| config::resolve_dir(dir).is_none()) {
                    let msg = format!("{wrong} não existe");
                    self.fail(msg);
                    return Answer::None;
                }
                self.cfg.claude_dirs = dirs.into_iter().map(str::to_string).collect();
                self.editing = None;
                return self.changed(light);
            }
            KeyCode::Enter => {
                let text = ed.text.trim().to_string();
                if text.is_empty() {
                    self.fail("o comando não pode ficar vazio".into());
                    return Answer::None;
                }
                self.cfg.harness = text;
                self.editing = None;
                return self.changed(light);
            }
            _ => {
                if ed.key(key) {
                    self.pick = 0;
                }
            }
        }
        Answer::None
    }

    // ---- desenho ----

    pub fn draw(&self, f: &mut Frame) {
        let t = &self.theme;
        let places = places(f.area());
        t.fill(f, f.area());
        let buf = f.buffer_mut();
        self.draw_tabs(buf, places.tabs);
        let cursor = self.draw_list(buf, &places);
        match self.editing.as_ref().filter(|_| self.now() == "base_dir") {
            Some(ed) => {
                let area = self.folders(&places);
                // o resto da lista sai enquanto o campo está aberto
                let rest = Rect { x: places.list.x, width: places.list.width, ..area };
                rest.positions().for_each(|pos| t.clear(&mut buf[pos]));
                self.draw_folders(buf, area, ed);
            }
            None => self.draw_help(buf, places.help),
        }
        if let Some(area) = places.mini {
            mini::draw(buf, t, &self.cfg, self.part(), &self.sample, area);
        }
        self.draw_keys(buf, places.keys);
        if let Some(at) = cursor {
            f.set_cursor_position(at);
        }
    }

    /// As seções numa linha, e o aviso de que salvou no canto.
    fn draw_tabs(&self, buf: &mut Buffer, area: Rect) {
        let t = &self.theme;
        put(buf, area, 0, 0, t.span(t.muted, "‹"));
        for (i, ((name, _), tab)) in SECTIONS.iter().zip(tabs(area)).enumerate() {
            let on = self.find.is_none() && i == ITEMS[self.row].0;
            put(buf, tab, 0, 0, if on { t.strong(t.accent, *name) } else { t.span(t.muted, *name) });
        }
        if let Status::Saved = self.status {
            let x = area.width.saturating_sub(6);
            if area.x + x > tabs(area)[SECTIONS.len() - 1].right() {
                put(buf, area, x, 0, t.span(t.ok, "salvo"));
            }
        }
    }

    /// As opções. Devolve onde fica o cursor, se há um campo aberto.
    fn draw_list(&self, buf: &mut Buffer, places: &Places) -> Option<Position> {
        let t = &self.theme;
        let list = self.list(places);
        let mut cursor = None;
        if let Some(find) = &self.find {
            let area = places.list;
            put(buf, area, LABEL, 0, t.strong(t.accent, "/"));
            let field = Rect { x: area.x + LABEL + 1, width: area.width.saturating_sub(LABEL + 2), ..area };
            cursor = self.draw_field(buf, field, &find.input);
        }
        let rows = self.rows(list.height as usize);
        if rows.is_empty() {
            put(buf, list, LABEL, 0, t.span(t.muted, "nenhuma opção com esse nome"));
        }
        for (y, row) in (0..list.height).zip(rows) {
            let line = Rect { y: list.y + y, height: 1, ..list };
            let place = Rect { x: line.x + VALUE.min(line.width), width: line.width.saturating_sub(VALUE), ..line };
            match row {
                Row::Blank => {}
                Row::Themes => {
                    for (x, i) in (0..).step_by(2).zip(self.dots()) {
                        let Swatch { name, accent } = &self.themes[i];
                        let dot = if *name == self.cfg.theme { "●" } else { "○" };
                        put(buf, place, x, 0, t.span(accent.unwrap_or(t.fg), dot));
                    }
                }
                Row::Item(i) => {
                    let (_, label, key) = ITEMS[i];
                    let on = i == self.row;
                    if on {
                        t.choose(buf, line);
                    }
                    put(buf, line, LABEL, 0, t.span(t.fg, label));
                    match self.editing.as_ref().filter(|_| on) {
                        Some(ed) => cursor = self.draw_field(buf, place, ed),
                        None => self.draw_value(buf, place, key, on),
                    }
                }
            }
        }
        cursor
    }

    /// Um campo de texto numa linha. Se não couber, mostra o pedaço onde está o cursor.
    fn draw_field(&self, buf: &mut Buffer, area: Rect, ed: &TextInput) -> Option<Position> {
        let room = area.width.saturating_sub(1) as usize; // a última coluna é do cursor
        if room == 0 || area.height == 0 {
            return None;
        }
        let skip = ed.cursor.saturating_sub(room);
        let visible: String = ed.text.chars().skip(skip).take(room).collect();
        put(buf, area, 0, 0, self.theme.bold(visible));
        Some(Position::new(area.x + (ed.cursor - skip) as u16, area.y))
    }

    fn draw_value(&self, buf: &mut Buffer, area: Rect, key: &str, on: bool) {
        let t = &self.theme;
        // quem decide é outro: aqui não troca
        let fixed = match key {
            "permission" => config::preset(&self.cfg.harness).is_none(),
            "theme_light" => self.cfg.theme == theme::TERMINAL,
            _ => false,
        };
        let room = area.width.saturating_sub(1) as usize;
        let text = match value(&self.cfg, key) {
            v if fixed || is_text(key) => truncate(&v, room),
            v => format!("‹ {} ›", truncate(&v, room.saturating_sub(4))),
        };
        put(buf, area, 0, 0, match (fixed, on) {
            (true, _) => t.span(t.muted, text),
            (false, true) => t.strong(t.accent, text),
            (false, false) => t.span(t.fg, text),
        });
    }

    /// Uma frase sobre a opção, ou um aviso no lugar dela.
    fn draw_help(&self, buf: &mut Buffer, area: Rect) {
        let t = &self.theme;
        let key = self.now();
        let command = self.editing.as_ref().map_or(&self.cfg.harness, |ed| &ed.text);
        let harness = matches!(key, "harness" | "permission" | "command");
        let mut lines = desc(key).lines();
        let (color, text) = match lines.next().unwrap_or("") {
            _ if harness && !config::is_installed(command) => (t.warn, "não encontrado no PATH"),
            _ if harness && self.editing.is_some() => (t.ok, "encontrado no PATH"),
            // editando as outras contas: o exemplo e como separar
            first if self.editing.is_some() => (t.muted, lines.last().unwrap_or(first)),
            _ if key == "permission" && config::preset(command).is_some_and(|(_, free)| free) => {
                (t.warn, lines.next().unwrap_or(""))
            }
            first => (t.muted, first),
        };
        let width = area.width.saturating_sub(LABEL + 1) as usize;
        let lines = wrap(text, width);
        // encostada embaixo, na altura do fim da miniatura
        let top = area.height.saturating_sub(lines.len() as u16);
        for (y, line) in (top..).zip(lines) {
            put(buf, area, LABEL, y, t.span(color, line));
        }
    }

    /// As pastas que completam o que foi digitado e, embaixo, se a pasta existe.
    fn draw_folders(&self, buf: &mut Buffer, area: Rect, ed: &TextInput) {
        let t = &self.theme;
        if area.height == 0 {
            return;
        }
        let (skip, room) = (self.skip(area), shown(area));
        let sugg = input::suggestions(ed);
        let visible = sugg.get(skip..).unwrap_or(&[]);
        let lines = input::suggestion_lines(t, visible, self.pick - skip, room, area.width as usize);
        // o aviso vem logo depois da última pasta, com uma linha em branco se couber
        let below = visible.len().min(room) as u16;
        let note = (below + (below > 0) as u16).min(area.height - 1);
        for (y, line) in (0..).zip(lines) {
            put(buf, area, 0, y, line);
        }
        let count = config::resolve_dir(&ed.text).map(|dir| config::list_subdirs(&dir, self.cfg.show_hidden).len());
        put(buf, area, 1, note, match count {
            Some(1) => t.span(t.ok, "1 pasta"),
            Some(n) => t.span(t.ok, format!("{n} pastas")),
            None => t.span(t.error, "não existe"),
        });
    }

    /// As teclas que valem agora, ou o que deu errado.
    fn draw_keys(&self, buf: &mut Buffer, area: Rect) {
        let t = &self.theme;
        if let Status::Failed(msg) = &self.status {
            put(buf, area, LABEL, 0, t.span(t.error, truncate(&format!("! {msg}"), area.width.saturating_sub(LABEL) as usize)));
            return;
        }
        let key = self.now();
        let mut keys = match (&self.editing, &self.find) {
            (Some(_), _) if key == "base_dir" => {
                vec![("enter", "confirmar"), ("tab", "completar"), ("↑↓", "sugestão"), ("esc", "cancelar")]
            }
            (Some(_), _) => vec![("enter", "confirmar"), ("ctrl+←→", "pular"), ("esc", "cancelar")],
            (None, Some(_)) => vec![("enter", "ir"), ("↑↓", "escolher"), ("esc", "cancelar")],
            (None, None) => {
                let change = if is_text(key) { ("enter", "editar") } else { ("←→", "mudar") };
                let mut keys = vec![change, ("tab", "seção"), ("/", "procurar")];
                if original(&self.cfg, key) != self.cfg {
                    keys.push(("r", "padrão"));
                }
                keys.push(("esc", "sair"));
                keys
            }
        };
        // sem espaço, saem as do meio: como mudar e como sair ficam
        while t.keys(&keys).width() + LABEL as usize > area.width as usize && keys.len() > 2 {
            keys.remove(keys.len() - 2);
        }
        put(buf, area, LABEL, 0, t.keys(&keys));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ratatui::crossterm::event::KeyModifiers;
    use ratatui::{Terminal, backend::TestBackend};

    fn press(o: &mut Options, code: KeyCode) -> Answer {
        o.key(KeyEvent::from(code))
    }

    fn write(o: &mut Options, text: &str) {
        for c in text.chars() {
            press(o, KeyCode::Char(c));
        }
    }

    fn changed(a: Answer) -> Config {
        match a {
            Answer::Changed(c) => c,
            _ => panic!("a mudança não foi enviada para salvar"),
        }
    }

    fn at(key: &str) -> Options {
        let mut o = Options::new(&Config { base_dir: "/".into(), ..Config::default() });
        o.row = index_of(key);
        o
    }

    fn screen(o: &Options, w: u16, h: u16) -> Buffer {
        let mut term = Terminal::new(TestBackend::new(w, h)).unwrap();
        term.draw(|f| o.draw(f)).unwrap();
        term.backend().buffer().clone()
    }

    fn text(buf: &Buffer) -> String {
        let Rect { width, height, .. } = buf.area;
        (0..height).map(|y| (0..width).map(|x| buf[(x, y)].symbol()).collect::<String>() + "\n").collect()
    }

    #[test]
    fn cada_mudanca_e_salva_na_hora() {
        let mut o = Options::new(&Config::default());
        assert_eq!(o.now(), "theme"); // abre no tema
        assert_eq!(changed(press(&mut o, KeyCode::Right)).theme, "brasa");
        press(&mut o, KeyCode::Down); // luz
        assert_eq!(changed(press(&mut o, KeyCode::Right)).theme_light, Light::Dark);
        assert_eq!(changed(press(&mut o, KeyCode::Right)).theme_light, Light::Light);
        assert_eq!(changed(press(&mut o, KeyCode::Right)).theme_light, Light::Auto);
        o.cfg.theme = theme::TERMINAL.into(); // ele não tem duas versões
        assert!(matches!(press(&mut o, KeyCode::Right), Answer::None));

        press(&mut o, KeyCode::Up); // tema
        press(&mut o, KeyCode::Up); // passa para a seção de cima: editor
        assert!(changed(press(&mut o, KeyCode::Right)).editor);
        press(&mut o, KeyCode::Up); // comando
        assert_eq!(o.now(), "command");
        press(&mut o, KeyCode::Up); // permissão
        assert_eq!(changed(press(&mut o, KeyCode::Right)).harness, HARNESSES[0].2);
        press(&mut o, KeyCode::Up); // harness: a escolha de permissão continua
        assert_eq!(changed(press(&mut o, KeyCode::Right)).harness, HARNESSES[1].2);
        assert!(matches!(press(&mut o, KeyCode::Esc), Answer::Back));
    }

    /// Opção nova no Config precisa de um lugar na tela.
    #[test]
    fn toda_opcao_tem_uma_secao() {
        for opt in &config::OPTIONS {
            assert!(ITEMS.iter().any(|i| i.2 == opt.key), "{} não está em ITEMS", opt.key);
        }
        for (i, (section, ..)) in ITEMS.iter().enumerate() {
            assert!(i == 0 || *section == ITEMS[i - 1].0 || *section == ITEMS[i - 1].0 + 1, "fora de ordem");
        }
        assert_eq!(ITEMS.last().unwrap().0, SECTIONS.len() - 1);
    }

    #[test]
    fn pula_de_secao() {
        let mut o = Options::new(&Config::default());
        for key in ["diff_side_by_side", "manager_model", "base_dir", "harness", "theme"] {
            press(&mut o, KeyCode::Tab);
            assert_eq!(o.now(), key);
        }
        press(&mut o, KeyCode::Down);
        press(&mut o, KeyCode::BackTab);
        assert_eq!(o.now(), "harness");
    }

    #[test]
    fn volta_ao_padrao() {
        let base = config::text(&crate::sys::resolve(&std::env::temp_dir()).unwrap());
        let all = Config {
            base_dir: base.clone(),
            show_hidden: true,
            harness: HARNESSES[1].2.into(),
            editor: true,
            theme: "brasa".into(),
            theme_light: Light::Light,
            theme_background: None,
            diff_side_by_side: true,
            diff_exact: false,
            diff_colors: false,
            manager_model: "um-modelo-meu".into(),
            manager_skip_permissions: true,
            claude_dirs: vec![base.clone()],
        };
        let d = Config::default();
        for (_, label, key) in ITEMS.iter().filter(|i| i.2 != "base_dir") {
            let mut o = Options::new(&all);
            o.row = index_of(key);
            let c = changed(press(&mut o, KeyCode::Char('r')));
            match *key {
                "harness" => assert_eq!(c.harness, HARNESSES[0].2), // a permissão continua
                "permission" => assert_eq!(c.harness, HARNESSES[1].1), // o harness continua
                _ => assert_eq!(value(&c, key), value(&d, key), "{label}"),
            }
            assert!(matches!(press(&mut o, KeyCode::Char('r')), Answer::None), "{label}: já é o padrão");
        }
        // a pasta padrão só volta se existir
        let mut o = Options::new(&all);
        o.row = index_of("base_dir");
        let answer = press(&mut o, KeyCode::Char('r'));
        match config::resolve_dir(&d.base_dir) {
            Some(_) => assert_eq!(changed(answer).base_dir, d.base_dir),
            None => assert!(matches!(o.status, Status::Failed(_)) && o.cfg.base_dir == base),
        }
    }

    #[test]
    fn procura_sem_acento() {
        let mut o = Options::new(&Config::default());
        press(&mut o, KeyCode::Char('/'));
        write(&mut o, "PERMISSAO");
        assert_eq!(o.now(), "permission");
        press(&mut o, KeyCode::Enter);
        assert!(o.find.is_none() && o.now() == "permission");

        press(&mut o, KeyCode::Char('/'));
        write(&mut o, "lateral"); // um valor que não é o de agora
        assert_eq!(o.now(), "diff_side_by_side");
        press(&mut o, KeyCode::Esc);
        assert_eq!(o.now(), "permission"); // volta para onde estava

        press(&mut o, KeyCode::Char('/'));
        write(&mut o, "cor");
        assert_eq!(o.now(), "diff_colors"); // no nome vem antes do que só está na ajuda
        press(&mut o, KeyCode::Down);
        assert_eq!(o.now(), "theme");
        write(&mut o, "xyz");
        assert!(o.found().is_empty() && text(&screen(&o, 80, 24)).contains("nenhuma opção"));
        press(&mut o, KeyCode::Enter); // nada escolhido: continua procurando
        assert!(o.find.is_some());
    }

    #[test]
    fn edita_comando_do_harness() {
        let mut o = at("command");
        press(&mut o, KeyCode::Enter); // abre o campo
        assert!(o.editing.is_some());
        o.key(KeyEvent::new(KeyCode::Char('u'), KeyModifiers::CONTROL)); // apaga tudo
        assert!(matches!(press(&mut o, KeyCode::Enter), Answer::None)); // vazio não vale
        write(&mut o, "meu-r/arness --x"); // `r` e `/` no campo são letras
        assert_eq!(changed(press(&mut o, KeyCode::Enter)).harness, "meu-r/arness --x");
        assert!(o.editing.is_none());
        o.row = index_of("permission"); // num comando seu, quem decide é ele
        assert!(matches!(press(&mut o, KeyCode::Right), Answer::None));
    }

    #[test]
    fn opcoes_do_gerente() {
        let mut o = at("manager_model");
        assert!(text(&screen(&o, 120, 30)).contains("Posso avisar"));
        assert_eq!(changed(press(&mut o, KeyCode::Left)).manager_model, "fable");
        o.cfg.manager_model = "um-modelo-meu".into();
        assert_eq!(changed(press(&mut o, KeyCode::Right)).manager_model, "opus");
        press(&mut o, KeyCode::Down);
        assert!(changed(press(&mut o, KeyCode::Right)).manager_skip_permissions);
        assert!(!text(&screen(&o, 120, 30)).contains("Posso avisar"));

        press(&mut o, KeyCode::Down);
        press(&mut o, KeyCode::Enter);
        write(&mut o, "/nao/existe");
        assert!(matches!(press(&mut o, KeyCode::Enter), Answer::None) && o.editing.is_some());
        o.key(KeyEvent::new(KeyCode::Char('u'), KeyModifiers::CONTROL));
        write(&mut o, "/, /");
        assert!(text(&screen(&o, 120, 30)).contains("separe com vírgula"));
        assert_eq!(changed(press(&mut o, KeyCode::Enter)).claude_dirs, ["/", "/"]);
    }

    /// Onde o texto está na tela, a partir da coluna `from`.
    fn find(buf: &Buffer, from: u16, what: &str) -> Position {
        let hit = |p: &Position| {
            p.x >= from && what.chars().zip(p.x..).all(|(c, x)| buf.cell((x, p.y)).is_some_and(|cell| cell.symbol() == c.to_string()))
        };
        buf.area.positions().find(hit).unwrap_or_else(|| panic!("sem {what}\n{}", text(buf)))
    }

    #[test]
    fn clica_em_cada_parte() {
        let area = Rect::new(0, 0, 120, 30);
        let mut o = at("theme");
        let click = |o: &mut Options, from: u16, what: &str| {
            let at = find(&screen(o, 120, 30), from, what);
            o.click(at, area)
        };
        // o segundo ponto é o segundo tema. No que já está escolhido, nada muda
        assert_eq!(changed(click(&mut o, 0, "○ ○")).theme, "brasa");
        assert!(matches!(click(&mut o, 0, "● ○"), Answer::None));
        // as seções. No nome da opção só escolhe, no valor muda, no ‹ volta
        click(&mut o, 0, "harness");
        assert_eq!(o.now(), "harness");
        click(&mut o, 0, "permissão");
        assert_eq!(o.now(), "permission");
        assert_eq!(changed(click(&mut o, 0, "Claude Code ›")).harness, HARNESSES[1].1);
        assert_eq!(changed(click(&mut o, 0, "‹ Codex")).harness, HARNESSES[0].1);
        // a miniatura leva às opções da parte clicada
        click(&mut o, 0, "aparência");
        click(&mut o, 40, "return peso");
        assert_eq!(o.now(), "diff_side_by_side");
        click(&mut o, 0, "aparência");
        click(&mut o, 40, "arruma o frete");
        assert_eq!(o.now(), "harness");

        click(&mut o, 0, "busca");
        click(&mut o, LABEL + VALUE, "/ "); // o valor da pasta base abre o campo
        let first = input::suggestions(o.editing.as_ref().unwrap())[0].0.clone();
        let folders = o.folders(&places(area));
        o.click(Position::new(folders.x + 4, folders.y), area); // 1ª sugestão
        assert_eq!(o.editing.as_ref().unwrap().text, format!("/{first}/"));
        o.click(Position::new(100, 10), area); // fora: cancela a edição
        assert!(o.editing.is_none());
        let tabs = places(area).tabs;
        assert!(matches!(o.click(Position::new(tabs.x, tabs.y), area), Answer::Back));
    }

    /// Nada quebra nem muda de lugar, em qualquer tamanho e em qualquer opção.
    #[test]
    fn cabe_em_qualquer_tela() {
        let sizes = [(1, 1), (3, 2), (20, 5), (40, 10), (55, 12), (56, 16), (79, 24), (80, 8), (80, 24), (100, 14), (140, 40), (300, 100)];
        for (w, h) in sizes {
            let area = Rect::new(0, 0, w, h);
            for (i, (section, label, key)) in ITEMS.iter().enumerate() {
                let mut o = at(key);
                let buf = screen(&o, w, h);
                if w >= 40 && h >= 8 {
                    let page = text(&buf);
                    let at = find(&buf, 0, &format!("▌ {label}"));
                    assert!(page.contains("esc sair") && page.contains(SECTIONS[*section].0), "{page}");
                    assert!(!page.contains('…') || is_text(key), "{w}x{h}: cortado\n{page}");
                    // o clique acerta a mesma linha
                    o.click(Position::new(at.x + 3, at.y), area);
                    assert_eq!(o.row, i, "{w}x{h}");
                }
                if is_text(key) {
                    press(&mut o, KeyCode::Enter); // editando, com ou sem sugestões
                    screen(&o, w, h);
                    for _ in 0..4 {
                        press(&mut o, KeyCode::Down); // a sugestão escolhida continua à vista
                        let folders = o.folders(&places(area));
                        assert!(folders.height < 2 || o.pick - o.skip(folders) < shown(folders), "{w}x{h}");
                        screen(&o, w, h);
                    }
                    write(&mut o, "?");
                    screen(&o, w, h);
                    press(&mut o, KeyCode::Esc);
                }
                press(&mut o, KeyCode::Char('/'));
                screen(&o, w, h);
                write(&mut o, "nada disso");
                screen(&o, w, h);
            }
        }
    }

    /// Trocar o tema muda a tela inteira, a miniatura também, e cada tema tem um ponto da cor dele.
    #[test]
    fn mostra_o_tema_de_verdade() {
        for (i, theme) in theme::swatches(Light::Light).into_iter().enumerate() {
            let o = Options::new(&Config { theme: theme.name.clone(), theme_light: Light::Light, ..Config::default() });
            let buf = screen(&o, 120, 30);
            let mini = places(buf.area).mini.unwrap();
            assert_eq!(buf[(mini.x + 2, mini.bottom() - 4)].bg, o.theme.bg);
            assert_eq!(buf[find(&buf, mini.x, "-  return")].bg, o.theme.removed_line);
            let dots = Position::new(places(buf.area).list.x + VALUE, find(&buf, 0, "▌ tema").y + 1);
            for (j, other) in o.themes.iter().enumerate() {
                let cell = &buf[(dots.x + 2 * j as u16, dots.y)];
                assert_eq!((cell.symbol(), cell.fg), (if i == j { "●" } else { "○" }, other.accent.unwrap_or(o.theme.fg)));
            }
        }
    }

    /// Com muitos temas, os pontos andam junto com o escolhido.
    #[test]
    fn muitos_temas() {
        let mut o = Options::new(&Config::default());
        o.themes = (0..40).map(|i| Swatch { name: format!("t{i}"), accent: None }).collect();
        for (i, dots) in [(0, 0..9), (3, 0..9), (20, 16..25), (39, 31..40)] {
            o.cfg.theme = format!("t{i}");
            assert_eq!(o.dots(), dots);
        }
    }

    #[test]
    fn a_miniatura_acompanha_a_opcao() {
        let mut o = at("permission");
        assert!(text(&screen(&o, 100, 30)).contains("Posso mudar frete.ts?"));
        press(&mut o, KeyCode::Right);
        let page = text(&screen(&o, 100, 30));
        assert!(page.contains("1 linha nova") && !page.contains("Posso mudar"));
        // sem o harness na máquina, o aviso é outro
        let warning = if config::is_installed(&o.cfg.harness) { "Use só onde você" } else { "não encontrado no PATH" };
        assert!(page.contains(warning), "{page}");

        let mut o = at("show_hidden");
        assert!(!text(&screen(&o, 100, 30)).contains(".cache"));
        press(&mut o, KeyCode::Right);
        assert!(text(&screen(&o, 100, 30)).contains(".cache"));

        let mut o = at("diff_side_by_side");
        assert!(text(&screen(&o, 100, 30)).contains("-  return peso * 1.2"));
        press(&mut o, KeyCode::Right);
        let page = text(&screen(&o, 120, 30));
        assert!(page.lines().any(|l| l.contains("peso * 1.2") && l.contains("peso * taxa")), "{page}");
    }
}
