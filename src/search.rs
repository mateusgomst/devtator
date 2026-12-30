//! Tela de busca: o nome e a pasta atual, o campo, o gerente, as últimas conversas e a lista de pastas.

use std::path::{MAIN_SEPARATOR_STR, PathBuf};
use std::time::{Instant, SystemTime};

use ratatui::buffer::Buffer;
use ratatui::crossterm::event::{KeyCode, KeyEvent, MouseButton, MouseEvent, MouseEventKind};
use ratatui::layout::Rect;
use ratatui::style::Style;
use ratatui::text::{Line, Span};

use crate::config::{self, Config};
use crate::letters::{self, put};
use crate::manager::{self, Owner};
use crate::session::BRING_WAIT;
use crate::talks::{self, Talk};
use crate::theme::{Theme, truncate};
use crate::{Action, Target, input, panel};

/// Colunas da branch, à direita.
const BRANCH: u16 = 16;
/// Colunas do tempo e da pasta de uma conversa, à direita.
const AGO: u16 = 9;
const PLACE: u16 = 19;
/// Linhas por passo da roda do mouse.
const STEP: isize = 3;
/// Conversas que precisam caber para a lista aparecer. As outras entram se houver espaço.
const MIN_TALKS: usize = 3;
/// Pastas que precisam caber na tela para as conversas aparecerem.
const MIN_FOLDERS: u16 = 4;

struct Entry {
    /// Caminho a partir da pasta atual. Ex.: `api` ou `grupo/api`.
    path: String,
    /// Lida só quando a linha aparece na tela. None = ainda não lida.
    branch: Option<Option<String>>,
}

fn entries(paths: Vec<String>) -> Vec<Entry> {
    paths.into_iter().map(|path| Entry { path, branch: None }).collect()
}

pub struct Search {
    base: PathBuf,
    cwd: PathBuf,
    /// Mostra as pastas ocultas?
    hidden: bool,
    /// Subpastas diretas: a lista sem filtro.
    entries: Vec<Entry>,
    /// Subpastas em vários níveis: a lista com filtro. Lida uma vez, na primeira letra.
    deep: Option<Vec<Entry>>,
    query: String,
    /// Índice em `list()` + posições das letras que casaram com a busca.
    filtered: Vec<(usize, Vec<usize>)>,
    selected: Option<usize>,
    /// Primeira linha visível da lista, para a seleção nunca sair da tela.
    offset: usize,
    /// Últimas conversas, e a selecionada. None = a seleção está nas pastas.
    talks: Vec<Talk>,
    talk: Option<usize>,
    /// A seleção está no gerente.
    manager: bool,
    /// O Claude existe nesta máquina: sem ele não há gerente.
    claude: bool,
    /// Aberta por cima de uma sessão, para abrir mais uma: sem o gerente nem o menu.
    inside: bool,
    /// Quem já cuida desta pasta, em outro terminal, e quando pedimos a conversa dele.
    owner: Option<Owner>,
    called: Option<Instant>,
    /// Há um editor aberto na sala dele: a caixa pergunta antes de trazer.
    asking: bool,
    /// O que deu errado com o gerente.
    error: Option<String>,
    /// A versão nova do devtator, se há uma. Ex.: `v0.12.0`.
    pub newer: Option<String>,
    /// O que coube no último desenho.
    areas: Areas,
}

/// Onde ficou cada parte no último desenho, para o mouse.
struct Areas {
    /// Quantas conversas cabem na tela.
    room: usize,
    /// A linha do gerente, se ela cabe.
    manager: Option<u16>,
    x: u16,
    right: u16,
    /// Linha da primeira conversa, e da primeira pasta.
    talks: u16,
    list: u16,
    rows: u16,
}

/// Letras da busca na mesma ordem dentro do nome, sem diferenciar maiúsculas.
/// Devolve (pontuação, posições). Pontuação menor é melhor: soma dos saltos
/// entre as letras + posição da primeira. None = não casa.
pub fn fuzzy(query: &str, name: &str) -> Option<(usize, Vec<usize>)> {
    let chars: Vec<char> = name.chars().collect();
    let same = |a: char, b: char| a == b || a.to_lowercase().eq(b.to_lowercase());
    let (mut start, mut score, mut positions) = (0, 0, Vec::new());
    for q in query.chars() {
        let found = start + chars[start..].iter().position(|&c| same(c, q))?;
        score += match positions.last() {
            Some(&last) => found - last - 1,
            None => found,
        };
        positions.push(found);
        start = found + 1;
    }
    Some((score, positions))
}

/// As últimas conversas suas. As que você teve com um gerente continuam por ele.
fn last_talks(harness: &str, base: &std::path::Path) -> Vec<Talk> {
    talks::last(harness, base, &manager::is_manager(&panel::data()))
}

fn has_claude(harness: &str) -> bool {
    config::is_installed(panel::claude(harness))
}

/// Nome do programa do harness, para o canto da caixa. Ex.: `claude`.
pub fn harness_name(cmd: &str) -> String {
    config::program_name(config::program(cmd).unwrap_or("harness")).to_string()
}

impl Search {
    pub fn new(base: PathBuf, harness: &str, hidden: bool) -> Self {
        let mut search = Self {
            talks: last_talks(harness, &base),
            talk: None,
            manager: false,
            claude: has_claude(harness),
            inside: false,
            owner: None,
            called: None,
            asking: false,
            error: None,
            newer: None,
            areas: Areas { room: usize::MAX, manager: Some(0), x: 0, right: 0, talks: 0, list: 0, rows: 0 },
            cwd: base.clone(),
            base,
            hidden,
            entries: Vec::new(),
            deep: None,
            query: String::new(),
            filtered: Vec::new(),
            selected: None,
            offset: 0,
        };
        search.load(None);
        search
    }

    /// A busca por cima de uma sessão.
    pub fn inside(self) -> Self {
        Self { inside: true, claude: false, ..self }
    }

    /// Recarrega a pasta atual com as opções novas (depois das opções).
    pub fn reload(&mut self, base: PathBuf, harness: &str, hidden: bool) {
        let row = self.selected.filter(|_| self.talk.is_none() && !self.manager);
        let keep = row.map(|row| self.list()[self.filtered[row].0].path.clone());
        self.talks = last_talks(harness, &base);
        self.claude = has_claude(harness);
        if base != self.base {
            self.cwd = base.clone(); // pasta base mudou: recomeça nela
        }
        (self.base, self.hidden) = (base, hidden);
        self.load(keep.as_deref());
    }

    /// Lê as subpastas de `cwd` em ordem alfabética e limpa o filtro.
    fn load(&mut self, select: Option<&str>) {
        self.entries = entries(config::list_subdirs(&self.cwd, self.hidden));
        self.owner = manager::covering(&panel::data(), &self.cwd);
        self.deep = None;
        self.query.clear();
        self.refilter();
        if let Some(name) = select {
            if let Some(row) = self.filtered.iter().position(|(i, _)| self.entries[*i].path == name) {
                (self.selected, self.talk) = (Some(row), None);
            }
        }
    }

    /// Quantas conversas estão na tela: só na pasta base e sem busca.
    fn shown(&self) -> usize {
        let on = self.query.is_empty() && self.cwd == self.base;
        if on { self.talks.len().min(self.areas.room) } else { 0 }
    }

    /// Quantas linhas o gerente ocupa na seleção: ele sai durante a busca.
    fn head(&self) -> usize {
        (self.claude && self.areas.manager.is_some() && self.query.is_empty()) as usize
    }

    /// A lista em uso: subpastas diretas sem filtro, todos os níveis com filtro.
    fn list(&self) -> &[Entry] {
        match &self.deep {
            Some(deep) if !self.query.is_empty() => deep,
            _ => &self.entries,
        }
    }

    fn refilter(&mut self) {
        if !self.query.is_empty() && self.deep.is_none() {
            self.deep = Some(entries(config::find_subdirs(&self.cwd, self.hidden)));
        }
        let mut hits = self.matches(true);
        if hits.is_empty() {
            hits = self.matches(false);
        }
        // acima da pasta base: o caminho até ela
        let base = self.base.strip_prefix(&self.cwd).map_or(String::new(), |base| {
            base.to_string_lossy().replace(MAIN_SEPARATOR_STR, "/") + "/"
        });
        // estável: no empate, o nome exato vem antes; depois o que está na pasta base, e as mais rasas, em
        // ordem alfabética
        let exact = |i: usize| {
            let path = &self.list()[i].path;
            path[path.rfind('/').map_or(0, |b| b + 1)..].chars().count() == self.query.chars().count()
        };
        hits.sort_by_key(|h| (h.0, !exact(h.1), !self.list()[h.1].path.starts_with(&base)));
        self.filtered = hits.into_iter().map(|(_, i, pos)| (i, pos)).collect();
        self.selected = if self.filtered.is_empty() { None } else { Some(0) };
        self.offset = 0;
        self.talk = (self.shown() > 0).then_some(0);
        self.manager = false;
    }

    /// (pontuação, índice, posições no caminho) do que casa com o filtro,
    /// comparando só o nome da pasta ou o caminho inteiro.
    fn matches(&self, by_name: bool) -> Vec<(usize, usize, Vec<usize>)> {
        let hit = |(i, e): (usize, &Entry)| {
            let start = if by_name { e.path.rfind('/').map_or(0, |b| b + 1) } else { 0 };
            let (score, mut pos) = fuzzy(&self.query, &e.path[start..])?;
            let skipped = e.path[..start].chars().count();
            pos.iter_mut().for_each(|p| *p += skipped);
            Some((score, i, pos))
        };
        self.list().iter().enumerate().filter_map(hit).collect()
    }

    fn selected_path(&self) -> Option<PathBuf> {
        let row = self.selected?;
        Some(self.cwd.join(&self.list()[self.filtered[row].0].path))
    }

    fn enter(&mut self) {
        if let Some(path) = self.selected_path() {
            self.cwd = path;
            self.load(None);
        }
    }

    fn up(&mut self) {
        if self.cwd.parent().is_none() {
            return; // já está na raiz /
        }
        let child = self.cwd.file_name().map(|n| n.to_string_lossy().into_owned());
        self.cwd.pop();
        self.load(child.as_deref());
    }

    /// Linhas em que a seleção pode ficar: o gerente, as conversas e, depois, as pastas.
    fn len(&self) -> usize {
        self.head() + self.shown() + self.filtered.len()
    }

    fn row(&self) -> usize {
        match self.manager {
            true => 0,
            false => self.head() + self.talk.unwrap_or(self.shown() + self.selected.unwrap_or(0)),
        }
    }

    fn select(&mut self, row: usize) {
        self.manager = row < self.head();
        let (row, shown) = (row.saturating_sub(self.head()), self.shown());
        self.talk = (row < shown && !self.manager).then_some(row);
        // com a seleção nas conversas, a lista de pastas fica no começo
        self.selected = (!self.filtered.is_empty()).then(|| row.saturating_sub(shown));
    }

    fn step(&mut self, delta: isize) {
        if self.len() > 0 {
            self.select((self.row() as isize + delta).rem_euclid(self.len() as isize) as usize);
        }
    }

    /// Enter ou clique: volta para a conversa, ou abre a pasta. Sem o harness instalado não faz nada:
    /// o aviso embaixo já explica.
    fn open(&mut self, cfg: &Config) -> Action {
        if self.manager {
            return self.open_manager();
        }
        if !config::is_installed(&cfg.harness) {
            return Action::None;
        }
        let Some(talk) = self.talk.and_then(|i| self.talks.get(i)) else {
            let dir = self.selected_path().or_else(|| self.entries.is_empty().then(|| self.cwd.clone()));
            return dir.map_or(Action::None, |dir| Action::Open(Target::Project(dir, cfg.harness.clone())));
        };
        if talks::is_open(&talk.id) {
            // foi aberta em outra janela depois que esta tela apareceu
            self.talks = last_talks(&cfg.harness, &self.base);
            self.select(self.head());
            return Action::None;
        }
        Action::Open(Target::Project(talk.dir.clone(), talks::resume(&cfg.harness, &talk.id)))
    }

    /// Abre o gerente desta pasta. Se ele está em outro terminal, pede a conversa, e quem abre é o `brought`.
    fn open_manager(&mut self) -> Action {
        let told = self.error.take().is_some() || self.head() > 0 && self.owner.is_some();
        if !self.claude {
            self.error = Some("claude não encontrado no PATH. O gerente é uma sessão dele".into());
            return Action::None;
        }
        self.owner = manager::covering(&panel::data(), &self.cwd);
        let Some(owner) = &self.owner else { return Action::Open(Target::Manager(self.cwd.clone(), None)) };
        if owner.editing(&panel::data()) {
            self.asking = true;
            return Action::None;
        }
        if !told {
            // a linha dele está escondida, ou ele abriu depois dela. E trazer interrompe a resposta em andamento
            self.error = Some("o gerente está aberto em outro terminal. F7 de novo traz para cá".into());
            return Action::None;
        }
        self.call();
        Action::None
    }

    /// Pede a conversa ao outro terminal.
    fn call(&mut self) {
        let Some(owner) = &self.owner else { return };
        match manager::call(&panel::data(), &owner.scope) {
            Ok(()) => self.called = Some(Instant::now()),
            Err(e) => self.error = Some(format!("não consegui chamar o gerente: {e}")),
        }
    }

    /// O gerente que a caixa pergunta se é para trazer.
    pub fn asks(&self) -> Option<&Owner> {
        self.owner.as_ref().filter(|_| self.asking)
    }

    /// O gerente que pedimos, quando o outro terminal já saiu dele.
    pub fn brought(&mut self) -> Option<Target> {
        let (since, owner) = (self.called?, self.owner.as_ref()?);
        let now = manager::covering(&panel::data(), &owner.scope);
        if now.is_none_or(|now| now.scope != owner.scope) {
            return Some(Target::Manager(owner.scope.clone(), Some(owner.talk.clone())));
        }
        if since.elapsed() > BRING_WAIT {
            self.give_up();
            self.called = None;
            self.error = Some("o outro terminal não respondeu. Feche o gerente por lá".into());
        }
        None
    }

    /// O gerente que estava vindo fica onde está, se a janela de lá ainda não fechou ele.
    fn give_up(&mut self) {
        let late = self.owner.as_ref().is_some_and(|owner| !manager::uncall(&panel::data(), &owner.scope));
        self.called = self.called.filter(|_| late);
    }

    pub fn mouse(&mut self, ev: MouseEvent, cfg: &Config) -> Action {
        if self.called.is_some() {
            return Action::None; // o gerente está vindo
        }
        if self.asking {
            self.asking = !matches!(ev.kind, MouseEventKind::Down(_)); // um clique desiste, como nos outros avisos
            return Action::None;
        }
        let last = self.len().saturating_sub(1);
        match ev.kind {
            MouseEventKind::ScrollDown if self.len() > 0 => {
                self.select(self.row().saturating_add_signed(STEP).min(last));
            }
            MouseEventKind::ScrollUp if self.len() > 0 => self.select(self.row().saturating_add_signed(-STEP)),
            MouseEventKind::Down(MouseButton::Left) => {
                if let Some(row) = self.row_at(ev.column, ev.row) {
                    self.select(row);
                    return self.open(cfg);
                }
            }
            _ => {}
        }
        Action::None
    }

    /// A linha da seleção que está em (x, y).
    fn row_at(&self, x: u16, y: u16) -> Option<usize> {
        let Areas { x: left, right, talks, list, rows, manager, .. } = self.areas;
        let (head, shown) = (self.head(), self.shown());
        if !(left..right).contains(&x) {
            return None;
        }
        if head > 0 && manager == Some(y) {
            return Some(0);
        }
        if (talks..talks + shown as u16).contains(&y) {
            return Some(head + (y - talks) as usize);
        }
        let row = head + shown + self.offset + (y.checked_sub(list).filter(|y| *y < rows)?) as usize;
        (row < self.len()).then_some(row)
    }

    pub fn key(&mut self, key: KeyEvent, cfg: &Config) -> Action {
        let ctrl = input::holds_ctrl(key);
        if self.called.is_some() {
            // o gerente está vindo: só dá para desistir
            if key.code == KeyCode::Esc {
                self.give_up();
            }
            return Action::None;
        }
        if self.asking {
            // só estas duas: quem digita sem olhar não fecha o editor de lá
            match key.code {
                KeyCode::Enter => {
                    self.asking = false;
                    self.call();
                }
                KeyCode::Esc => self.asking = false,
                _ => {}
            }
            return Action::None;
        }
        if key.code != KeyCode::F(7) {
            self.error = None;
        }
        match key.code {
            KeyCode::F(9) if self.newer.is_some() => return Action::Update,
            KeyCode::F(7) if self.inside => {}
            KeyCode::F(7) => return self.open_manager(),
            KeyCode::Esc if !self.query.is_empty() => {
                self.query.clear();
                self.refilter();
            }
            KeyCode::Esc | KeyCode::F(2) => return Action::Menu,
            KeyCode::Enter => return self.open(cfg),
            KeyCode::Right | KeyCode::Char('/') if self.talk.is_some() || self.manager => {} // não têm subpasta
            KeyCode::Right | KeyCode::Char('/') => self.enter(),
            KeyCode::Left => self.up(),
            _ if input::erases_word(key) => {
                let start = self.query.trim_end().rfind(' ').map_or(0, |i| i + 1);
                self.query.truncate(start);
                self.refilter();
            }
            KeyCode::Backspace if self.query.is_empty() => self.up(),
            KeyCode::Backspace => {
                self.query.pop();
                self.refilter();
            }
            KeyCode::Up => self.step(-1),
            KeyCode::Down => self.step(1),
            KeyCode::Char(c) if !ctrl => {
                self.query.push(c);
                self.refilter();
            }
            _ => {}
        }
        Action::None
    }

    /// `eye`: o cursor está aceso.
    pub fn draw(&mut self, buf: &mut Buffer, t: &Theme, cfg: &Config, warning: Option<&str>, eye: bool) {
        let area = buf.area;
        let w = area.width.saturating_sub(6).clamp(1, letters::WIDTH);
        let x = letters::center(area, w);
        // terminal baixo: sem espaços, para sobrar lista
        let tall = area.height >= 16;
        let (top, field, mut list) = if tall { (2, 4, 6) } else { (0, 1, 2) };
        let below = if tall { 4 } else { 2 };

        // o gerente e as conversas ficam entre o campo e as pastas. Se não cabem os dois, ficam as conversas
        let least = self.talks.len().min(MIN_TALKS) as u16;
        let fits = tall && area.height >= list + least + 3 + MIN_FOLDERS + below;
        self.areas.room = if fits { least as usize } else { 0 };
        let rest = if self.shown() > 0 { least + 3 } else { 0 } + MIN_FOLDERS + below;
        self.areas.manager = (tall && area.height >= list + 2 + rest).then_some(list);
        self.manager &= self.head() > 0;
        if fits {
            // o que sobrar é das conversas mais antigas
            let used = list + 2 * self.head() as u16 + 3 + MIN_FOLDERS + below;
            self.areas.room = area.height.saturating_sub(used).max(least) as usize;
        }
        let shown = self.shown();
        self.talk = self.talk.filter(|_| shown > 0).map(|row| row.min(shown - 1));
        if self.head() > 0 {
            self.draw_manager(buf, t, x, list, w);
            list += 2;
        }
        self.areas.talks = list + 1;
        if shown > 0 {
            put(buf, x, list, t.span(t.muted, "continuar"));
            self.draw_talks(buf, t, x, w);
            list += shown as u16 + 3;
            put(buf, x, list - 1, t.span(t.muted, "pastas"));
        }

        let mut head = vec![t.strong(t.accent, letters::NAME)];
        let mut room = (w as usize).saturating_sub(letters::NAME.len() + 2);
        // a versão nova, à direita. Sem espaço, só a tecla
        if let Some(newer) = &self.newer {
            let mut news = Line::from(vec![t.span(t.accent, format!("{newer}  ")), t.strong(t.accent, "f9"), t.span(t.muted, " atualiza")]);
            if news.width() + 6 > room {
                news.spans.remove(0);
            }
            if news.width() + 6 <= room {
                room -= news.width() + 2;
                put(buf, x + w - news.width() as u16, top, news);
            }
        }
        head.push(t.span(t.muted, format!("  {}", truncate(&config::display(&self.cwd), room))));
        put(buf, x, top, Line::from(head));

        // o campo: se não couber, mostra o fim do texto
        let typed = !self.query.is_empty();
        let skip = (self.query.chars().count() + 1).saturating_sub(w as usize);
        let mut line = Line::from(t.strong(t.accent, self.query.chars().skip(skip).collect::<String>()));
        line.push_span(t.span(t.accent, if eye { "█" } else { " " }));
        if !typed {
            line.push_span(t.span(t.muted, "digite para buscar"));
        }
        put(buf, x, field, line);

        // a lista
        let name = harness_name(&cfg.harness);
        let rows = area.height.saturating_sub(list + below) as usize;
        self.areas = Areas { x: x.saturating_sub(2), right: x + w, list, rows: rows as u16, ..self.areas };
        if self.filtered.is_empty() {
            let text = if self.entries.is_empty() { "nenhuma subpasta aqui" } else { "nada com esse nome por aqui" };
            put(buf, x, list, t.span(t.muted, text));
        } else if rows > 0 {
            let sel = self.selected.unwrap_or(0);
            self.offset = self.offset.min(sel).max((sel + 1).saturating_sub(rows));
            let entries = match &mut self.deep {
                Some(deep) if !self.query.is_empty() => deep,
                _ => &mut self.entries,
            };
            for (y, (i, (idx, pos))) in (list..).zip(self.filtered.iter().enumerate().skip(self.offset).take(rows)) {
                let entry = &mut entries[*idx];
                let is_sel = i == sel && self.talk.is_none() && !self.manager;
                if is_sel {
                    t.choose(buf, chosen(x, y, w));
                }
                let mut room = w;
                if w > BRANCH * 2 {
                    let dir = self.cwd.join(&entry.path);
                    if let Some(b) = entry.branch.get_or_insert_with(|| config::git_branch(&dir)) {
                        room = w - BRANCH - 2;
                        let color = if is_sel { t.fg } else { t.muted };
                        put(buf, x + w - BRANCH, y, t.span(color, truncate(b, BRANCH as usize)));
                    }
                }
                put(buf, x, y, t.path(&entry.path, pos, t.name_style(is_sel), room as usize));
            }
            let more = self.filtered.len().saturating_sub(self.offset + rows);
            if more > 0 && tall {
                put(buf, x, list + rows as u16, t.span(t.muted, format!("mais {more}")));
            }
        }

        // dica e aviso
        let open = format!("no {name}");
        let mut keys = match self.talk {
            _ if self.manager => vec![("enter", if self.owner.is_some() { "traz para cá" } else { "abre o gerente" })],
            Some(_) => vec![("enter", "continua a conversa"), ("↓", "pastas")],
            None => vec![("enter abre", open.as_str())],
        };
        if !self.entries.is_empty() && self.talk.is_none() && !self.manager {
            keys.push(("→", "entra"));
        }
        if !typed && self.cwd != self.base {
            keys.push(("←", "volta"));
        }
        keys.push(("esc", if typed { "limpa" } else if self.inside { "cancela" } else { "menu" }));
        if self.called.is_some() {
            keys = vec![("esc", "desiste")]; // o gerente está vindo, e as outras não fazem nada
        }
        let bottom = area.height.saturating_sub(1);
        put(buf, x, if tall { bottom - 1 } else { bottom }, t.keys(&keys));
        let note = match config::is_installed(&cfg.harness) {
            false => Some(format!("{name} não encontrado no PATH. Troque em options, no menu")),
            true if self.called.is_some() && self.head() == 0 => Some("trazendo o gerente para cá...".into()),
            true => self.error.clone().or(warning.map(str::to_string)),
        };
        if let Some(note) = note {
            if !tall {
                letters::blank(buf, t, Rect { x, y: bottom, width: w, height: 1 });
            }
            put(buf, x, bottom, t.span(t.warn, truncate(&note, w as usize)));
        }
    }

    /// O gerente e o que ele faz, com a tecla dele à direita.
    fn draw_manager(&self, buf: &mut Buffer, t: &Theme, x: u16, y: u16, w: u16) {
        let about = match &self.owner {
            _ if self.called.is_some() => "trazendo para cá...".into(),
            Some(owner) if owner.scope == self.cwd => "aberto em outro terminal".into(),
            Some(owner) => format!("aberto em outro terminal, em {}", config::display(&owner.scope)),
            None => "acompanha as sessões do Claude abertas aqui".to_string(),
        };
        if self.manager {
            t.choose(buf, chosen(x, y, w));
        }
        put(buf, x, y, Span::styled("gerente", t.name_style(self.manager)));
        let color = if self.manager { t.fg } else { t.muted };
        let room = w.saturating_sub(9 + 4) as usize; // `gerente  ` antes e `  f7` depois
        put(buf, x + 9, y, t.span(color, truncate(&about, room)));
        if w > 13 {
            put(buf, x + w - 2, y, t.span(color, "f7"));
        }
    }

    /// Nome, pasta e há quanto tempo. Em terminal estreito a pasta sai.
    fn draw_talks(&self, buf: &mut Buffer, t: &Theme, x: u16, w: u16) {
        let now = SystemTime::now();
        let place = if w >= 60 { PLACE + 2 } else { 0 };
        let room = w.saturating_sub(AGO + 2 + place);
        for (y, (i, talk)) in (self.areas.talks..).zip(self.talks.iter().enumerate().take(self.shown())) {
            let on = self.talk == Some(i);
            let name = truncate(&talk.name, room as usize);
            if on {
                t.choose(buf, chosen(x, y, w));
            }
            put(buf, x, y, Span::styled(name, t.name_style(on)));
            let color = if on { t.fg } else { t.muted };
            if place > 0 {
                let dir = talk.dir.strip_prefix(&self.base).ok().filter(|d| !d.as_os_str().is_empty());
                let dir = config::text(dir.unwrap_or(&talk.dir));
                put(buf, x + room + 2, y, t.path(&dir, &[], Style::new().fg(color), PLACE as usize));
            }
            let ago = Line::from(t.span(color, talk.ago(now)));
            put(buf, (x + w).saturating_sub(ago.width() as u16), y, ago);
        }
    }
}

/// A linha escolhida: a coluna do conteúdo, com duas de folga de cada lado.
fn chosen(x: u16, y: u16, w: u16) -> Rect {
    Rect { x: x.saturating_sub(2), y, width: w + 4, height: 1 }
}

#[cfg(test)]
mod tests {
    use super::{Buffer, MouseButton, MouseEvent, MouseEventKind, Search, fuzzy};
    use crate::{Action, Target};
    use crate::talks::Talk;
    use crate::config::Config;
    use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

    #[test]
    fn volta_acima_da_base() {
        let tmp = std::env::temp_dir().join(format!("devtator-up-{}", std::process::id()));
        std::fs::create_dir_all(tmp.join("a/b")).unwrap();
        let tmp = crate::sys::resolve(&tmp).unwrap();
        let cfg = Config::default();
        let mut s = Search::new(tmp.join("a/b"), "sh", false);
        s.key(KeyEvent::from(KeyCode::Left), &cfg);
        assert_eq!(s.cwd, tmp.join("a"));
        assert_eq!(s.selected_path(), Some(tmp.join("a/b"))); // volta com a pasta de onde veio selecionada
        for _ in 0..64 {
            s.key(KeyEvent::from(KeyCode::Left), &cfg);
        }
        assert_eq!(Some(s.cwd.as_path()), tmp.ancestors().last()); // para na raiz, sem travar
        std::fs::remove_dir_all(&tmp).unwrap();
    }

    #[test]
    fn filtra_em_niveis() {
        let tmp = std::env::temp_dir().join(format!("devtator-deep-{}", std::process::id()));
        for d in ["conflor/loja", "conflor/geo", "zeta/loja", "outra", ".oculta/segredo"] {
            std::fs::create_dir_all(tmp.join(d)).unwrap();
        }
        let tmp = crate::sys::resolve(&tmp).unwrap();
        let cfg = Config::default();
        let mut s = Search::new(tmp.clone(), "sh", false);
        let shown = |s: &Search| -> Vec<String> { s.filtered.iter().map(|(i, _)| s.list()[*i].path.clone()).collect() };
        let typed = |s: &mut Search, text: &str| {
            s.key(KeyEvent::from(KeyCode::Esc), &cfg); // limpa o filtro anterior
            text.chars().for_each(|c| {
                s.key(KeyEvent::from(KeyCode::Char(c)), &cfg);
            });
        };

        assert_eq!(shown(&s), ["conflor", "outra", "zeta"]); // sem filtro: só as diretas
        assert!(s.deep.is_none()); // e nada foi lido além delas
        typed(&mut s, "confl");
        assert_eq!(shown(&s), ["conflor"]); // o nome vale antes do caminho
        typed(&mut s, "confloja");
        assert_eq!(shown(&s), ["conflor/loja"]); // nenhum nome casou: usa o caminho
        typed(&mut s, "loja");
        assert_eq!(shown(&s), ["conflor/loja", "zeta/loja"]);
        assert_eq!(s.filtered[0].1, [8, 9, 10, 11]); // destaque no lugar certo do caminho
        std::fs::create_dir_all(tmp.join("loja-antigo")).unwrap();
        s.deep = None;
        typed(&mut s, "loja");
        assert_eq!(shown(&s), ["conflor/loja", "zeta/loja", "loja-antigo"]); // nome exato antes do mais raso
        s.key(KeyEvent::from(KeyCode::Down), &cfg);
        s.key(KeyEvent::from(KeyCode::Right), &cfg); // entra no resultado
        assert_eq!((s.cwd.clone(), s.query.as_str()), (tmp.join("zeta/loja"), ""));
        s.key(KeyEvent::from(KeyCode::Left), &cfg);
        assert_eq!(s.cwd, tmp.join("zeta")); // ← volta para a pasta de cima dele
        // pastas ocultas: só com a opção, que vale assim que o menu fecha
        s.key(KeyEvent::from(KeyCode::Left), &cfg);
        assert_eq!(s.cwd, tmp);
        typed(&mut s, "segredo");
        assert!(shown(&s).is_empty());
        s.reload(tmp.clone(), "sh", true);
        assert_eq!(shown(&s).last().unwrap(), ".oculta");
        typed(&mut s, "segredo");
        assert_eq!(shown(&s), [".oculta/segredo"]);
        let mut s = Search::new(tmp.join("zeta"), "sh", false);
        s.key(KeyEvent::from(KeyCode::Left), &cfg);
        typed(&mut s, "loja");
        assert_eq!(shown(&s), ["zeta/loja", "conflor/loja", "loja-antigo"]); // acima da base: ela primeiro
        std::fs::remove_dir_all(&tmp).unwrap();
    }

    #[test]
    fn desenha_em_qualquer_tamanho() {
        let tmp = std::env::temp_dir().join(format!("devtator-draw-{}", std::process::id()));
        for i in 0..30 {
            std::fs::create_dir_all(tmp.join(format!("grupo/projeto-de-nome-comprido-{i:02}"))).unwrap();
        }
        let cfg = Config { harness: "sh".into(), ..Config::default() };
        let t = crate::theme::for_config(&cfg).0;
        let mut s = Search::new(tmp.join("grupo"), "sh", false);
        for query in ["", "projeto", "um texto grande demais para caber em letras grandes", "xyz"] {
            for (w, h) in [(1, 1), (5, 3), (20, 8), (40, 15), (60, 16), (100, 30), (200, 60)] {
                for _ in 0..3 {
                    s.step(-1); // seleção no fim: a lista rola
                }
                let mut buf = Buffer::empty(ratatui::layout::Rect::new(0, 0, w, h));
                s.draw(&mut buf, &t, &cfg, None, true);
                if w >= 40 && query.is_empty() {
                    let text: String = buf.content.iter().map(|c| c.symbol()).collect();
                    assert!(text.contains('▌'), "seleção fora da tela em {w}x{h}");
                }
            }
            s.query = query.into();
            s.refilter();
        }
        std::fs::remove_dir_all(&tmp).unwrap();
    }

    #[test]
    fn continua_uma_conversa() {
        let tmp = std::env::temp_dir().join(format!("devtator-talks-{}", std::process::id()));
        for i in 0..9 {
            std::fs::create_dir_all(tmp.join(format!("p{i}/sub"))).unwrap();
        }
        let cfg = Config { harness: "sh".into(), ..Config::default() };
        let t = crate::theme::for_config(&cfg).0;
        let mut s = Search::new(tmp.clone(), "sh", false);
        s.claude = false; // o gerente tem o teste dele
        s.talks = (0..3).map(|i| Talk::fake(i, &format!("Conversa {i}"), tmp.join(format!("p{i}")))).collect();
        s.refilter();
        let draw = |s: &mut Search, w, h| {
            let mut buf = Buffer::empty(ratatui::layout::Rect::new(0, 0, w, h));
            s.draw(&mut buf, &t, &cfg, None, true);
            let line = |y| (0..w).map(|x| buf[(x, y)].symbol().to_string()).collect::<String>();
            (0..h).map(|y| line(y).trim_end().to_string()).collect::<Vec<_>>()
        };
        let press = |s: &mut Search, key| s.key(KeyEvent::from(key), &cfg);
        let mouse = |s: &mut Search, kind, column, row| {
            s.mouse(MouseEvent { kind, column, row, modifiers: KeyModifiers::NONE }, &cfg)
        };
        let resume = |i: usize| format!("sh --resume aaaaaaaa-0000-4000-8000-{i:012}");
        let click = MouseEventKind::Down(MouseButton::Left);

        // a última já vem escolhida
        let view = draw(&mut s, 80, 30);
        assert_eq!((view[6].trim(), view[11].trim(), view[12].trim()), ("continuar", "pastas", "p0"));
        assert!(view[7].contains("▌ Conversa 0") && view[7].ends_with("agora") && view[7].contains(" p0 "));
        assert!(matches!(press(&mut s, KeyCode::Enter), Action::Open(Target::Project(dir, cmd)) if dir == tmp.join("p0") && cmd == resume(0)));
        press(&mut s, KeyCode::Right);
        assert_eq!(s.cwd, tmp); // conversa não tem subpasta

        // setas e roda passam das conversas para as pastas e voltam
        (0..3).for_each(|_| drop(press(&mut s, KeyCode::Down)));
        assert_eq!((s.talk, s.selected), (None, Some(0)));
        assert!(matches!(press(&mut s, KeyCode::Enter), Action::Open(Target::Project(dir, cmd)) if dir == tmp.join("p0") && cmd == "sh"));
        press(&mut s, KeyCode::Up);
        assert_eq!(s.talk, Some(2));
        (0..9).for_each(|_| drop(mouse(&mut s, MouseEventKind::ScrollDown, 1, 1)));
        assert_eq!((s.talk, s.selected), (None, Some(8))); // a roda para no fim, sem dar a volta
        press(&mut s, KeyCode::Down);
        assert_eq!((s.talk, s.selected), (Some(0), Some(0))); // a seta dá

        // clique: numa conversa, numa pasta e fora das duas
        assert!(matches!(mouse(&mut s, click, 20, 8), Action::Open(Target::Project(_, cmd)) if cmd == resume(1)));
        assert!(matches!(mouse(&mut s, click, 20, 14), Action::Open(Target::Project(dir, _)) if dir == tmp.join("p2")));
        for (x, y) in [(20, 6), (20, 10), (20, 11), (20, 25), (0, 8), (79, 8)] {
            assert!(matches!(mouse(&mut s, click, x, y), Action::None), "clique em {x},{y}");
        }

        // buscando, dentro de uma pasta ou em terminal baixo, só as pastas
        press(&mut s, KeyCode::Char('p'));
        assert_eq!(s.shown(), 0);
        assert!(matches!(press(&mut s, KeyCode::Enter), Action::Open(Target::Project(_, cmd)) if cmd == "sh"));
        press(&mut s, KeyCode::Esc);
        assert_eq!(s.talk, Some(0));
        (0..3).for_each(|_| drop(press(&mut s, KeyCode::Down)));
        press(&mut s, KeyCode::Right);
        assert_eq!((s.shown(), &s.cwd), (0, &tmp.join("p0")));
        press(&mut s, KeyCode::Left);
        assert_eq!((s.shown(), s.talk, s.selected), (3, None, Some(0))); // volta na pasta de onde veio
        assert!(!draw(&mut s, 80, 18).iter().any(|l| l.contains("Conversa")));
        assert_eq!((s.shown(), s.talk), (0, None));
        for (w, h) in [(1, 1), (20, 20), (40, 20), (66, 25), (200, 60)] {
            draw(&mut s, w, h);
        }
        std::fs::remove_dir_all(&tmp).unwrap();
    }

    /// Aparecem de 3 a 5, conforme a altura. O gerente vem antes da quarta.
    #[test]
    fn as_conversas_que_cabem() {
        let tmp = std::env::temp_dir().join(format!("devtator-cabem-{}", std::process::id()));
        std::fs::create_dir_all(tmp.join("pasta")).unwrap();
        let cfg = Config { harness: "sh".into(), ..Config::default() };
        let t = crate::theme::for_config(&cfg).0;
        let mut s = Search::new(tmp.clone(), "sh", false);
        for (talks, claude, heights) in [
            (5, false, &[(19, 0), (20, 3), (21, 4), (22, 5), (60, 5)][..]),
            (5, true, &[(19, 0), (20, 3), (21, 4), (22, 3), (23, 4), (24, 5), (60, 5)]),
            (3, false, &[(19, 0), (20, 3), (60, 3)]),
            (1, false, &[(17, 0), (18, 1), (60, 1)]),
            (0, true, &[(60, 0)]),
        ] {
            s.talks = (0..talks).map(|i| Talk::fake(i, &format!("Conversa {i}"), tmp.join("pasta"))).collect();
            s.claude = claude;
            for (h, want) in heights {
                s.areas.room = usize::MAX;
                s.refilter();
                (0..talks).for_each(|_| s.step(1)); // a escolhida é a última linha, ou sai junto com ela
                let mut buf = Buffer::empty(ratatui::layout::Rect::new(0, 0, 80, *h));
                s.draw(&mut buf, &t, &cfg, None, true);
                let line = |y| (0..80).map(|x| buf[(x, y)].symbol().to_string()).collect::<String>();
                let rows: Vec<u16> = (0..*h).filter(|y| line(*y).contains("Conversa ")).collect();
                assert_eq!((rows.len(), s.shown()), (*want, *want), "{talks} conversas em {h} linhas");
                assert!(s.talk.is_none_or(|row| row < *want));
                for (i, y) in rows.iter().enumerate() {
                    assert_eq!(s.row_at(20, *y), Some(s.head() + i));
                }
                let folder = (0..*h).rfind(|y| line(*y).contains("pasta ")).unwrap();
                assert_eq!(s.row_at(20, folder), Some(s.head() + want));
            }
        }
        std::fs::remove_dir_all(&tmp).unwrap();
    }

    #[test]
    fn por_cima_de_uma_sessao() {
        let tmp = std::env::temp_dir().join(format!("devtator-por-cima-{}", std::process::id()));
        std::fs::create_dir_all(tmp.join("p0")).unwrap();
        let cfg = Config { harness: "sh".into(), ..Config::default() };
        let t = crate::theme::for_config(&cfg).0;
        let mut s = Search::new(tmp.clone(), "sh", false).inside();
        let mut buf = Buffer::empty(ratatui::layout::Rect::new(0, 0, 80, 30));
        s.draw(&mut buf, &t, &cfg, None, true);
        let text: String = buf.content.iter().map(|c| c.symbol()).collect();
        assert!(!text.contains("gerente") && text.contains("esc cancela"));
        assert!(matches!(s.key(KeyEvent::from(KeyCode::F(7)), &cfg), Action::None) && s.error.is_none());
        assert!(matches!(s.key(KeyEvent::from(KeyCode::Enter), &cfg), Action::Open(Target::Project(dir, _)) if dir == tmp.join("p0")));
        std::fs::remove_dir_all(&tmp).unwrap();
    }

    #[test]
    fn avisa_da_versao_nova() {
        let tmp = std::env::temp_dir().join(format!("devtator-nova-{}", std::process::id()));
        let dir = tmp.join("uma-pasta-de-nome-comprido/e-outra-dentro-dela-tambem-comprida");
        std::fs::create_dir_all(&dir).unwrap();
        let cfg = Config { harness: "sh".into(), ..Config::default() };
        let t = crate::theme::for_config(&cfg).0;
        let mut s = Search::new(dir, "sh", false);
        let head = |s: &mut Search, w, h| {
            let mut buf = Buffer::empty(ratatui::layout::Rect::new(0, 0, w, h));
            s.draw(&mut buf, &t, &cfg, None, true);
            let y = if h >= 16 { 2 } else { 0 };
            (0..w).map(|x| buf[(x, y)].symbol()).collect::<String>().trim().to_string()
        };
        let f9 = |s: &mut Search| s.key(KeyEvent::from(KeyCode::F(9)), &cfg);
        assert!(!head(&mut s, 80, 30).contains("f9") && matches!(f9(&mut s), Action::None));
        s.newer = Some("v0.12.0".into());
        for (w, h) in [(80, 30), (80, 10), (50, 30)] {
            let line = head(&mut s, w, h);
            assert!(line.ends_with("…  v0.12.0  f9 atualiza"), "{w}x{h}: {line}");
        }
        assert!(head(&mut s, 40, 30).ends_with("…  f9 atualiza"));
        (1..40).for_each(|w| drop(head(&mut s, w, 5))); // não quebra em nenhum tamanho
        assert!(matches!(f9(&mut s), Action::Update));
        std::fs::remove_dir_all(&tmp).unwrap();
    }

    #[test]
    fn o_gerente_na_busca() {
        let tmp = std::env::temp_dir().join(format!("devtator-chefe-{}", std::process::id()));
        for i in 0..9 {
            std::fs::create_dir_all(tmp.join(format!("p{i}/sub"))).unwrap();
        }
        let tmp = crate::sys::resolve(&tmp).unwrap();
        let cfg = Config { harness: "sh".into(), ..Config::default() };
        let t = crate::theme::for_config(&cfg).0;
        let mut s = Search::new(tmp.clone(), "sh", false);
        (s.claude, s.owner) = (true, None);
        s.talks = (0..3).map(|i| Talk::fake(i, &format!("Conversa {i}"), tmp.join(format!("p{i}")))).collect();
        s.refilter();
        let draw = |s: &mut Search, w, h| {
            let mut buf = Buffer::empty(ratatui::layout::Rect::new(0, 0, w, h));
            s.draw(&mut buf, &t, &cfg, None, true);
            let line = |y| (0..w).map(|x| buf[(x, y)].symbol().to_string()).collect::<String>();
            (0..h).map(|y| line(y).trim_end().to_string()).collect::<Vec<_>>()
        };
        let press = |s: &mut Search, key| s.key(KeyEvent::from(key), &cfg);
        let opens = |action, dir| matches!(action, Action::Open(Target::Manager(scope, None)) if scope == dir);

        // acima de tudo, mas a escolhida continua sendo a última conversa
        let view = draw(&mut s, 80, 30);
        assert!(view[6].contains("  gerente  acompanha as sessões do Claude abertas aqui") && view[6].ends_with(" f7"));
        assert_eq!((view[8].trim(), view[13].trim(), view[14].trim()), ("continuar", "pastas", "p0"));
        assert!(view[9].contains("▌ Conversa 0"));
        press(&mut s, KeyCode::Up);
        let view = draw(&mut s, 80, 30);
        assert!(view[6].contains("▌ gerente") && !view[9].contains('▌') && !view[14].contains('▌'));
        assert!(view[28].contains("enter abre o gerente"), "{}", view[28]);
        assert!(opens(press(&mut s, KeyCode::Enter), tmp.clone()));
        press(&mut s, KeyCode::Right);
        assert_eq!(s.cwd, tmp); // não é uma pasta
        press(&mut s, KeyCode::Down);
        assert_eq!((s.manager, s.talk), (false, Some(0)));

        // o clique nele e nas linhas que desceram
        let click = |s: &mut Search, column, row| {
            let kind = MouseEventKind::Down(MouseButton::Left);
            s.mouse(MouseEvent { kind, column, row, modifiers: KeyModifiers::NONE }, &cfg)
        };
        assert!(opens(click(&mut s, 20, 6), tmp.clone()));
        assert!(matches!(click(&mut s, 20, 7), Action::None));
        assert!(matches!(click(&mut s, 20, 16), Action::Open(Target::Project(dir, _)) if dir == tmp.join("p2")));

        // dentro de uma pasta, ele é o dela
        press(&mut s, KeyCode::Right);
        let view = draw(&mut s, 80, 30);
        assert!(view[6].contains("  gerente") && view[8].contains("▌ sub"));
        assert!(opens(press(&mut s, KeyCode::F(7)), tmp.join("p2")));
        press(&mut s, KeyCode::Up);
        assert!(s.manager && opens(press(&mut s, KeyCode::Enter), tmp.join("p2")));
        press(&mut s, KeyCode::Left);

        // buscando ele sai, e o F7 continua
        press(&mut s, KeyCode::Char('p'));
        assert!(!draw(&mut s, 80, 30).iter().any(|line| line.contains("gerente")));
        assert!(opens(press(&mut s, KeyCode::F(7)), tmp.clone()));
        press(&mut s, KeyCode::Esc);

        // sem espaço para os dois, ficam as conversas; e sem o Claude, nada
        let has = |view: &[String], text: &str| view.iter().any(|line| line.contains(text));
        for (h, manager, talks) in [(24, true, true), (22, true, true), (21, false, true), (18, true, false), (15, false, false)] {
            let view = draw(&mut s, 80, h);
            assert_eq!((has(&view, "gerente"), has(&view, "Conversa")), (manager, talks), "{h}");
        }
        s.claude = false;
        assert!(!has(&draw(&mut s, 80, 30), "gerente"));
        assert!(matches!(press(&mut s, KeyCode::F(7)), Action::None));
        assert!(has(&draw(&mut s, 80, 30), "claude não encontrado no PATH"));
        for (w, h) in [(1, 1), (8, 20), (12, 30), (20, 20), (200, 60)] {
            (s.claude, s.manager) = (true, true);
            draw(&mut s, w, h);
        }
        std::fs::remove_dir_all(&tmp).unwrap();
    }

    #[test]
    fn busca_fuzzy() {
        // c(0) + salto até f(3) = 2 + salto até l(4) = 0
        assert_eq!(fuzzy("cfl", "conflor"), Some((2, vec![0, 3, 4])));
        assert!(fuzzy("CONFL", "conflor").is_some());
        assert_eq!(fuzzy("xyz", "conflor"), None);
        assert_eq!(fuzzy("lfc", "conflor"), None); // ordem importa
        assert_eq!(fuzzy("", "qualquer"), Some((0, vec![])));
        assert!(fuzzy("conf", "conflor").unwrap().0 < fuzzy("conf", "meu-conf").unwrap().0);
        assert!(fuzzy("api", "api").unwrap().0 < fuzzy("api", "a-p-i").unwrap().0);
    }
}
