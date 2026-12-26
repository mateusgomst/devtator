//! O gerente na janela: o comando que abre ele, e a lista das sessões ao lado da conversa.
//!
//! Aqui fica só a tela. Quem olha as sessões e guarda o que foi dito é o `manager`.

use std::io;
use std::path::{Path, PathBuf};

use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::Color;
use ratatui::text::{Line, Span};

use crate::config::{self, Config};
use crate::letters::{put, row_mut};
use crate::manager::{self, Host, Manager, Row, Sent, Status, View};
use crate::theme::{Theme, cut, spread, wrap};
use crate::{sys, talks, usage};

/// Mais larga do que isto, a lista deixaria o estado longe demais do nome.
const MAX_WIDTH: u16 = 76;
/// Com menos colunas, o estado desce para a linha de baixo.
const MIN_BESIDE: usize = 44;
/// Linhas que a roda anda.
const STEP: isize = 3;
/// Quantas linhas um texto ocupa numa sessão que não está escolhida.
const SHORT: usize = 2;

// ---- abrir ----

/// Onde ficam os arquivos dele.
pub fn data() -> PathBuf {
    config::dir().join("gerente")
}

/// O `claude` da pessoa, com as variáveis que vierem na frente. Se o harness é outro, o do PATH.
pub fn claude(harness: &str) -> &str {
    let Some(name) = config::program(harness).filter(|_| talks::is_claude(harness)) else { return "claude" };
    // `name` é um pedaço do comando. Procurar o texto dele acharia antes a pasta de `X=~/.claude2 claude`
    let end = name.as_ptr() as usize - harness.as_ptr() as usize + name.len();
    &harness[..end + harness[end..].starts_with('"') as usize]
}

/// A pasta de configuração do Claude da pessoa: a que está no comando, ou a de sempre.
fn root(harness: &str) -> PathBuf {
    let set = claude(harness).split_whitespace().find_map(|word| word.strip_prefix("CLAUDE_CONFIG_DIR="));
    set.map_or_else(talks::root, |dir| config::expand_home(dir.trim_matches(['"', '\''])))
}

/// O comando inteiro, para o shell do sistema.
fn line(claude: &str, args: &[String]) -> String {
    let args: Vec<_> = args.iter().map(|arg| sys::quote(arg)).collect();
    sys::exec(&format!("{claude} {}", args.join(" ")))
}

fn host(cfg: &Config, t: &Theme, scope: &Path) -> io::Result<Host> {
    let exe = std::env::current_exe()?;
    // depois de uma atualização, o Linux ainda mostra o arquivo que foi trocado
    let exe = exe.to_str().map_or(exe.clone(), |text| text.trim_end_matches(" (deleted)").into());
    let mut roots = vec![root(&cfg.harness)];
    for dir in cfg.claude_dirs.iter().map(|dir| config::expand_home(dir)) {
        if !roots.contains(&dir) {
            roots.push(dir);
        }
    }
    Ok(Host {
        data: data(),
        extra: usage::for_manager(&exe.to_string_lossy(), &roots[0], scope, t),
        roots,
        exe,
        model: cfg.manager_model.clone(),
        skip: cfg.manager_skip_permissions,
    })
}

/// O gerente aberto nesta janela, com o que aparece ao lado da conversa dele.
pub struct Panel {
    pub manager: Manager,
    list: List,
}

impl Panel {
    /// Passa a cuidar de `scope`. Devolve também o comando que abre a conversa, nessa pasta. None se
    /// outra janela já cuida dela. `talk`: a conversa a continuar.
    pub fn open(cfg: &Config, t: &Theme, scope: &Path, talk: Option<&str>) -> io::Result<Option<(Self, String)>> {
        let open = Manager::open(&host(cfg, t, scope)?, scope, talk)?;
        Ok(open.map(|(manager, args)| {
            (Self { manager, list: List::default() }, line(claude(&cfg.harness), &args))
        }))
    }

    /// Troca a lista pelo registro das mensagens, ou volta.
    pub fn turn(&mut self) {
        self.list = List { log: !self.list.log, ..List::default() };
    }

    /// O teclado chegou: a primeira sessão já vem escolhida.
    pub fn enter(&mut self) {
        if self.list.selected.is_none() {
            self.list.key(b"\x1b[B", &self.manager.view);
        }
    }

    pub fn key(&mut self, key: &[u8]) -> Key {
        self.list.key(key, &self.manager.view)
    }

    pub fn click(&mut self, x: u16, y: u16, clicks: u8) -> Option<String> {
        self.list.click(x, y, clicks, &self.manager.view)
    }

    pub fn wheel(&mut self, down: bool) {
        self.list.wheel(down);
    }

    /// `on`: o teclado está na lista. `here`: esta sessão, da lista toda, está aberta nesta janela?
    pub fn draw(&mut self, buf: &mut Buffer, t: &Theme, area: Rect, on: bool, here: &dyn Fn(&Row, &[Row]) -> bool) {
        let Manager { view, scope, .. } = &self.manager;
        self.list.draw(buf, t, view, scope, manager::now(), area, on, &|row| here(row, &view.rows));
    }
}

// ---- a lista ----

/// O que uma tecla na lista fez.
#[derive(Debug, PartialEq)]
pub enum Key {
    /// Não é dela: vai para o gerente.
    Other,
    Used,
    /// Devolve o teclado.
    Back,
    /// Ir até a sessão desta conversa.
    Go(String),
}

/// De quem são estas linhas: uma sessão, uma mensagem ou ninguém.
type Block = (Option<String>, Vec<Line<'static>>);

/// A lista de sessões, ou o registro das mensagens no lugar dela.
#[derive(Default)]
struct List {
    log: bool,
    /// A sessão ou a mensagem escolhida, que mostra tudo o que se sabe dela.
    selected: Option<String>,
    /// Rolar até a escolhida no próximo desenho.
    follow: bool,
    top: usize,
    /// De quem é cada linha do último desenho, e onde ele ficou.
    owners: Vec<Option<String>>,
    area: Rect,
    /// Em que linha foi o último clique: no segundo, a lista já pode ter andado.
    clicked: Option<String>,
}

impl List {
    /// O que dá para escolher, na ordem da tela.
    fn ids(&self, view: &View) -> Vec<String> {
        match self.log {
            true => view.sent.iter().rev().map(|sent| sent.msg.clone()).collect(),
            false => view.rows.iter().map(|row| row.id.clone()).collect(),
        }
    }

    /// A sessão de que a linha escolhida fala.
    fn session(&self, view: &View) -> Option<String> {
        let id = self.selected.as_ref()?;
        match self.log {
            true => view.sent.iter().find(|sent| sent.msg == *id).map(|sent| sent.to.clone()),
            false => Some(id.clone()),
        }
    }

    fn key(&mut self, key: &[u8], view: &View) -> Key {
        let ids = self.ids(view);
        let page = self.area.height as isize / 4; // uma sessão ocupa umas três linhas
        let by = match key {
            b"\x1b[A" | b"\x1bOA" => -1,
            b"\x1b[B" | b"\x1bOB" => 1,
            b"\x1b[5~" => -page.max(1),
            b"\x1b[6~" => page.max(1),
            b"\x1b[H" | b"\x1bOH" | b"\x1b[1~" => isize::MIN,
            b"\x1b[F" | b"\x1bOF" | b"\x1b[4~" => isize::MAX,
            b"\r" | b"\x1b[13u" => return self.session(view).map_or(Key::Used, Key::Go),
            b"\x1b" | b"\x1b[27u" => {
                self.selected = None;
                return Key::Back;
            }
            _ => return Key::Other,
        };
        let now = self.selected.as_ref().and_then(|id| ids.iter().position(|other| other == id));
        let to = match now {
            None if by == 1 || by == -1 => 0, // a primeira seta só entra na lista
            now => now.unwrap_or(0).saturating_add_signed(by).min(ids.len().saturating_sub(1)),
        };
        (self.selected, self.follow) = (ids.into_iter().nth(to), true);
        Key::Used
    }

    /// Um clique escolhe. Dois vão até a sessão, que é o que isto devolve.
    fn click(&mut self, x: u16, y: u16, clicks: u8, view: &View) -> Option<String> {
        let row = self.area.contains((x, y).into()).then(|| (y - self.area.y) as usize)?;
        if clicks != 2 {
            self.clicked = self.owners.get(row).cloned().flatten();
        }
        (self.selected, self.follow) = (Some(self.clicked.clone()?), true);
        self.session(view).filter(|_| clicks == 2)
    }

    fn wheel(&mut self, down: bool) {
        self.top = self.top.saturating_add_signed(if down { STEP } else { -STEP });
    }

    // ---- desenho ----

    #[allow(clippy::too_many_arguments)]
    fn draw(
        &mut self,
        buf: &mut Buffer,
        t: &Theme,
        view: &View,
        scope: &Path,
        now: u64,
        area: Rect,
        on: bool,
        here: &dyn Fn(&Row) -> bool,
    ) {
        for y in area.y..area.bottom() {
            for cell in row_mut(buf, area.x, y, area.width) {
                t.clear(cell);
            }
        }
        // margem de uma coluna dos dois lados
        let (x, w) = (area.x + 1, area.width.min(MAX_WIDTH).saturating_sub(2) as usize);
        (self.area, self.owners) = (area, Vec::new());
        if w < 8 || area.height < 3 {
            return;
        }
        let near = |id: &str| view.rows.iter().any(|row| row.id == id && here(row));
        let blocks = if self.log { self.messages(t, view, now, w) } else { self.sessions(t, view, scope, now, w, &near) };
        let lines: Vec<_> = blocks.iter().flat_map(|(id, lines)| lines.iter().map(move |line| (id, line))).collect();

        let room = area.height as usize - 1; // a última linha é a das teclas
        if std::mem::take(&mut self.follow) {
            let mine = |line: &&(&Option<String>, &Line)| line.0.is_some() && *line.0 == self.selected;
            let first = lines.iter().position(|line| mine(&line)).unwrap_or(0);
            let last = lines.iter().rposition(|line| mine(&line)).unwrap_or(0);
            self.top = self.top.max((last + 1).saturating_sub(room)).min(first);
            if self.top == first && first <= 2 {
                self.top = 0; // o resumo aparece junto com a primeira
            }
        }
        self.top = self.top.min(lines.len().saturating_sub(room));
        for (y, (id, line)) in (area.y..).zip(lines.iter().skip(self.top).take(room)) {
            if id.is_some() && **id == self.selected {
                t.choose(buf, Rect { y, height: 1, ..area });
            }
            put(buf, x, y, (*line).clone());
            self.owners.push((*id).clone());
        }

        let other = if self.log { "sessões" } else { "mensagens" };
        let mut keys = match on {
            true => vec![("↑↓", "escolhe"), ("esc", "volta")],
            false => vec![("f5", "escolhe"), ("shift+f3", other)],
        };
        if on && self.session(view).is_some_and(|id| near(&id)) {
            keys.insert(1, ("enter", "vai até ela"));
        }
        let y = area.bottom() - 1;
        let hint = t.keys(&keys);
        let more = lines.len() > self.top + room;
        put(buf, x, y, Line::from(t.span(t.muted, cut(&hint.to_string(), w))));
        if more && hint.width() + 8 <= w {
            put(buf, x + (w - 6) as u16, y, t.span(t.muted, "↓ mais"));
        }
    }

    fn sessions(
        &self,
        t: &Theme,
        view: &View,
        scope: &Path,
        now: u64,
        w: usize,
        near: &dyn Fn(&str) -> bool,
    ) -> Vec<Block> {
        let mut out: Vec<Block> = Vec::new();
        if let Some(trouble) = &view.trouble {
            let text = wrap(&format!("! {trouble}"), w, usize::MAX);
            out.push((None, text.into_iter().map(|line| t.strong(t.warn, line).into()).chain([Line::default()]).collect()));
        }
        if view.rows.is_empty() {
            let about = format!("As que abrirem em {}, em qualquer terminal, aparecem nesta lista.", config::display(scope));
            let about = wrap(&about, w, usize::MAX).into_iter().map(|line| t.span(t.muted, line).into());
            let title = Line::from(t.bold(cut("nenhuma sessão do Claude aberta aqui", w)));
            out.push((None, [title, Line::default()].into_iter().chain(about).collect()));
            return out;
        }
        out.push((None, vec![summary(t, &view.rows, w)]));
        let mut group = None;
        for row in &view.rows {
            let place = manager::place(scope, &row.dir);
            if row.waits() {
                out.push((None, vec![Line::default()]));
            } else if group.as_ref() != Some(&place) {
                out.push((None, vec![Line::default(), t.span(t.muted, cut(&place, w)).into()]));
                group = Some(place.clone());
            }
            out.push((Some(row.id.clone()), self.lines(t, view, row, scope, &place, now, w, near(&row.id))));
        }
        out
    }

    /// As linhas de uma sessão.
    #[allow(clippy::too_many_arguments)]
    fn lines(
        &self,
        t: &Theme,
        view: &View,
        row: &Row,
        scope: &Path,
        place: &str,
        now: u64,
        w: usize,
        near: bool,
    ) -> Vec<Line<'static>> {
        let on = self.selected.as_ref() == Some(&row.id);
        let waits = row.waits();
        let state = t.span(if waits { t.warn } else { t.muted }, row.state(now));
        // quem espera está longe das outras do projeto: a pasta aparece no lugar do estado
        let beside = !waits && w >= MIN_BESIDE;
        let right = match waits {
            true => Some(t.span(t.muted, cut(place, w / 2))),
            false => beside.then(|| state.clone()),
        };
        let symbol = match row.status {
            _ if waits => t.strong(t.warn, "? "),
            Status::Busy => t.strong(t.ok, "▸ "),
            Status::Idle => t.span(t.muted, "■ "),
            Status::Shell | Status::Opening => t.span(t.muted, "… "),
            _ => t.span(t.muted, "- "),
        };
        let room = w.saturating_sub(2 + right.as_ref().map_or(0, |right| right.width() + 2));
        let name = t.bold(cut(&row.name, room));
        let mut out = vec![spread(vec![symbol, name], right.into_iter().collect(), w)];

        let mut add = |color: Color, text: String, max: usize| {
            let lines = wrap(&text, w - 2, if on { usize::MAX } else { max });
            out.extend(lines.into_iter().map(|line| Line::from(vec![Span::raw("  "), t.span(color, line)])));
        };
        if !beside {
            add(state.style.fg.unwrap_or(t.muted), state.content.into_owned(), 1);
        }
        match row.steps() {
            Some(plan) => {
                let (done, all) = (plan.done(), plan.steps.len());
                let next = match row.asks() {
                    Some(text) => format!("para você: {text}"),
                    None if done == all => plan.next.clone(),
                    None => format!("próxima: {}", plan.next),
                };
                add(t.fg, format!("{done} de {all} etapas, {next}"), SHORT);
            }
            None if row.mine() && row.plan.is_some() => add(t.muted, "pedido novo, sem etapas ainda".into(), 1),
            None if row.mine() && row.asked > 0 => add(t.muted, "sem etapas ainda".into(), 1),
            None => {}
        }
        let mut told: Vec<&str> = Vec::new();
        for (other, file) in &row.clashes {
            let Some(other) = view.rows.iter().find(|row| row.id == *other) else { continue };
            if told.contains(&other.id.as_str()) {
                continue;
            }
            told.push(&other.id);
            let more = match row.clashes.iter().filter(|(id, _)| *id == other.id).count() {
                1 => String::new(),
                n => format!(" e mais {}", n - 1),
            };
            let file = file.file_name().unwrap_or(file.as_os_str()).to_string_lossy();
            // só chama a atenção enquanto as duas podem se atropelar
            let (color, max) = if row.status.done() || other.status.done() { (t.muted, 1) } else { (t.warn, SHORT) };
            add(color, format!("! mesmo arquivo que {}: {file}{more}", other.name), max);
        }
        match &row.other {
            _ if row.auto => add(t.muted, "automática, só leitura".into(), 1),
            Some(other) => add(t.muted, format!("com o gerente de {}, só leitura", manager::place(scope, other)), 1),
            None => {}
        }
        if on {
            if let Some(plan) = row.steps() {
                add(t.fg, plan.goal.clone(), 1);
                for step in &plan.steps {
                    let (mark, color) = if step.done { ("[x]", t.muted) } else { ("[ ]", t.fg) };
                    add(color, format!("{mark} {}", step.name), 1);
                }
                let ago = manager::lasted(now.saturating_sub(plan.when));
                if !ago.is_empty() {
                    add(t.muted, format!("lido pelo gerente há {ago}"), 1);
                }
            }
            add(t.muted, if near { "aberta nesta janela" } else { "aberta em outro terminal" }.into(), 1);
        }
        out
    }

    /// As mensagens que ele mandou, da mais nova para a mais antiga.
    fn messages(&self, t: &Theme, view: &View, now: u64, w: usize) -> Vec<Block> {
        let n = view.sent.len();
        let title = match n {
            0 => "nenhuma mensagem ainda".into(),
            1 => "1 mensagem do gerente".into(),
            _ => format!("{n} mensagens do gerente"),
        };
        let mut out = vec![(None, vec![t.bold(cut(&title, w)).into()])];
        for sent in view.sent.iter().rev() {
            out.push((None, vec![Line::default()]));
            out.push((Some(sent.msg.clone()), self.message(t, sent, now, w)));
        }
        out
    }

    /// As linhas de uma mensagem.
    fn message(&self, t: &Theme, sent: &Sent, now: u64, w: usize) -> Vec<Line<'static>> {
        let on = self.selected.as_ref() == Some(&sent.msg);
        // `26/12/2026 14:32`: hoje basta a hora
        let (day, hour) = sent.date.split_once(' ').unwrap_or(("", &sent.date));
        let day = if manager::date(now).starts_with(day) { "" } else { day.get(..5).unwrap_or(day) };
        let when = t.span(t.muted, format!("{day} {hour} para ").trim_start().to_string());
        let fate = t.span(if sent.fate.waits() { t.warn } else { t.muted }, sent.fate.text());
        let room = w.saturating_sub(when.width() + fate.width() + 2);
        let name = t.bold(cut(&sent.name, room));
        let mut lines = vec![spread(vec![when, name], vec![fate], w)];
        let why = format!("por quê: {}", sent.why);
        for (color, text, max) in [(t.fg, &sent.text, SHORT), (t.muted, &why, 1)] {
            let text = wrap(text, w - 2, if on { usize::MAX } else { max });
            lines.extend(text.into_iter().map(|line| Line::from(vec![Span::raw("  "), t.span(color, line)])));
        }
        lines
    }
}

/// `1 espera você   2 trabalhando   1 parada`. O que não cabe sai inteiro.
fn summary(t: &Theme, rows: &[Row], w: usize) -> Line<'static> {
    let waits = rows.iter().filter(|row| row.waits()).count();
    let busy = rows.iter().filter(|row| !row.waits() && row.status == Status::Busy).count();
    let rest = rows.len() - waits - busy;
    let parts = [
        (waits, if waits == 1 { "espera você" } else { "esperam você" }, t.warn),
        (busy, "trabalhando", t.fg),
        (rest, if rest == 1 { "parada" } else { "paradas" }, t.muted),
    ];
    let mut out = Line::default();
    for (n, text, color) in parts.into_iter().filter(|part| part.0 > 0) {
        let gap = if out.spans.is_empty() { "" } else { "   " };
        let part = format!("{gap}{n} {text}");
        if out.width() + part.chars().count() <= w {
            out.push_span(if color == t.warn { t.strong(color, part) } else { t.span(color, part) });
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{Value, json};

    const NOW: u64 = 1_800_000_000_000;
    const MIN: u64 = 60_000;

    fn id(n: usize) -> String {
        format!("{n:08x}-0000-4000-8000-000000000000")
    }

    fn row(n: usize, name: &str, dir: &str, status: &str, minutes: u64, more: Value) -> Row {
        let mut row = json!({
            "id": id(n), "pid": n, "name": name, "dir": format!("/www/{dir}"), "status": status,
            "since": NOW - minutes * MIN, "asked": 1, "person": 1, "auto": false, "other": null, "ours": false,
            "clashes": [], "plan": null, "address": null, "talk": null,
        });
        row.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
        serde_json::from_value(row).unwrap()
    }

    fn plan(done: usize, of: usize, next: &str, waits: &str) -> Value {
        let steps: Vec<_> = (0..of).map(|i| json!({"nome": format!("etapa {}", i + 1), "feita": i < done})).collect();
        json!({"plan": {"objetivo": "Calcular o frete por faixa de CEP", "etapas": steps, "proxima": next, "espera": waits, "quando": NOW}})
    }

    /// Quatro sessões em dois projetos: uma à espera, duas no mesmo arquivo e uma automática.
    fn view() -> View {
        let mut busy = row(2, "checkout", "loja/api", "Busy", 12, plan(1, 4, "teste do cupom", ""));
        busy.clashes = vec![(id(3), "/www/loja/api/Cart.php".into())];
        let mut done = row(3, "pedidos", "loja/api", "Idle", 20, plan(5, 5, "nada a fazer", ""));
        done.clashes = vec![(id(2), "/www/loja/api/Cart.php".into())];
        let auto = row(4, "tradução", "site", "Busy", 3, json!({"auto": true}));
        let first = row(1, "frete", "loja/api", "Idle", 4, plan(3, 5, "fechar a conta", "2 ou 3 casas decimais?"));
        View { rows: vec![first, busy, done, auto], ..View::default() }
    }

    fn draw(list: &mut List, view: &View, w: u16, h: u16, on: bool) -> Vec<String> {
        let t = crate::theme::for_config(&Config::default()).0;
        let mut buf = Buffer::empty(Rect::new(0, 0, w + 4, h + 2));
        let here = |row: &Row| row.pid == 2;
        list.draw(&mut buf, &t, view, Path::new("/www"), NOW, Rect::new(2, 1, w, h), on, &here);
        let line = |y: u16| (2..w + 2).map(|x| buf[(x, y)].symbol().to_string()).collect::<String>();
        (1..=h).map(|y| line(y).trim_end().to_string()).collect()
    }

    #[test]
    fn quem_espera_vem_primeiro() {
        let got = draw(&mut List::default(), &view(), 60, 24, false);
        let want = [
            " 1 espera você   2 trabalhando   1 parada",
            "",
            " ? frete                                           loja/api",
            "   pergunta há 4 min",
            "   3 de 5 etapas, para você: 2 ou 3 casas decimais?",
            "",
            " loja/api",
            " ▸ checkout                           trabalhando há 12 min",
            "   1 de 4 etapas, próxima: teste do cupom",
            "   ! mesmo arquivo que pedidos: Cart.php",
            " ■ pedidos                               terminou há 20 min",
            "   5 de 5 etapas, nada a fazer",
            "   ! mesmo arquivo que checkout: Cart.php",
            "",
            " site",
            " ▸ tradução                            trabalhando há 3 min",
            "   automática, só leitura",
        ];
        assert_eq!(got[..want.len()], want);
        assert_eq!(got[23], " f5 escolhe   shift+f3 mensagens");
    }

    #[test]
    fn estreito_o_estado_desce() {
        let got = draw(&mut List::default(), &view(), 34, 30, false);
        assert_eq!(got[0], " 1 espera você   2 trabalhando"); // o que não cabe sai inteiro
        assert_eq!(got[2..7], [" ? frete                 loja/api", "   pergunta há 4 min", "   3 de 5 etapas, para você: 2 ou", "   3 casas decimais?", ""]);
        assert_eq!(got[8..10], [" ▸ checkout", "   trabalhando há 12 min"]);
    }

    #[test]
    fn escolhe_uma_sessao() {
        let (mut list, view) = (List::default(), view());
        draw(&mut list, &view, 60, 40, false);
        assert_eq!(list.key(b"\r", &view), Key::Used); // nada escolhido ainda
        assert_eq!(list.key(b"\x1b[B", &view), Key::Used);
        list.key(b"\x1b[B", &view);
        let got = draw(&mut list, &view, 60, 40, true);
        let want = [
            "▌▸ checkout                           trabalhando há 12 min",
            "▌  1 de 4 etapas, próxima: teste do cupom",
            "▌  ! mesmo arquivo que pedidos: Cart.php",
            "▌  Calcular o frete por faixa de CEP",
            "▌  [x] etapa 1",
            "▌  [ ] etapa 2",
            "▌  [ ] etapa 3",
            "▌  [ ] etapa 4",
            "▌  aberta nesta janela",
        ];
        assert_eq!(got[7..7 + want.len()], want);
        // as etapas de um pedido não servem para o próximo
        let mut next = view.clone();
        next.rows[1].asked = NOW + 1;
        let got = draw(&mut list, &next, 60, 40, true);
        assert_eq!(got[8..11], ["▌  pedido novo, sem etapas ainda", "▌  ! mesmo arquivo que pedidos: Cart.php", "▌  aberta nesta janela"]);
        // num turno comprido o plano fica velho: a tela diz de quando ele é
        let mut old = view.clone();
        old.rows[1].plan.as_mut().unwrap().when = NOW - 8 * MIN;
        let got = draw(&mut list, &old, 60, 40, true);
        assert_eq!(got[15..17], ["▌  lido pelo gerente há 8 min", "▌  aberta nesta janela"]);
        assert_eq!(got[39], " ↑↓ escolhe   enter vai até ela   esc volta");
        assert_eq!(list.key(b"\r", &view), Key::Go(id(2)));
        // a escolha é da sessão, e não da linha: a lista muda de ordem
        list.key(b"\x1b[B", &view);
        let got = draw(&mut list, &view, 60, 40, true);
        assert!(got.contains(&"▌  aberta em outro terminal".to_string()));
        assert_eq!(got[39], " ↑↓ escolhe   esc volta");
        // as pontas não dão a volta, e as outras teclas são do gerente
        (0..9).for_each(|_| drop(list.key(b"\x1b[A", &view)));
        assert_eq!(list.key(b"\r", &view), Key::Go(id(1)));
        assert_eq!(list.key(b"o", &view), Key::Other);
        assert_eq!(list.key(b"\x1b", &view), Key::Back); // se fosse para o Claude, interromperia o gerente
        assert_eq!(list.selected, None); // e a lista volta a ser curta
    }

    #[test]
    fn clique_escolhe_e_dois_vao_ate_ela() {
        let (mut list, view) = (List::default(), view());
        draw(&mut list, &view, 60, 24, false);
        assert_eq!(list.click(10, 9, 1, &view), None);
        assert_eq!(list.selected, Some(id(2)));
        assert_eq!(list.click(10, 9, 2, &view), Some(id(2)));
        for clicks in [1, 2] {
            assert_eq!(list.click(10, 1, clicks, &view), None); // no resumo não há sessão
        }
        assert_eq!(list.selected, Some(id(2)));
        // a que estava aberta se fecha e a lista sobe: o segundo clique é da mesma que o primeiro
        let y = |got: Vec<String>| 1 + got.iter().position(|line| line.contains("▸ tradução")).unwrap() as u16;
        let before = y(draw(&mut list, &view, 60, 40, true));
        assert_eq!(list.click(10, before, 1, &view), None);
        assert_ne!(y(draw(&mut list, &view, 60, 40, true)), before);
        assert_eq!(list.click(10, before, 2, &view), Some(id(4)));
    }

    #[test]
    fn a_lista_rola_ate_a_escolhida() {
        let rows = (0..40).map(|n| row(n, &format!("sessão {n}"), "loja", "Busy", 1, json!({}))).collect();
        let (mut list, view) = (List::default(), View { rows, ..View::default() });
        draw(&mut list, &view, 60, 12, true);
        for key in [&b"\x1b[F"[..], b"\x1b[H"] {
            list.key(key, &view);
            let got = draw(&mut list, &view, 60, 12, true).join("\n");
            let name = if key == b"\x1b[F" { "sessão 39 " } else { "sessão 0 " };
            assert!(got.contains(name), "{name}: {got}");
        }
        list.wheel(true);
        assert!(!draw(&mut list, &view, 60, 12, true).join("\n").contains("sessão 0 "));
        (0..99).for_each(|_| list.wheel(true));
        assert!(draw(&mut list, &view, 60, 12, true).join("\n").contains("sessão 39 "));
    }

    #[test]
    fn registro_das_mensagens() {
        let sent = |n: usize, minutes: u64, fate: &str| -> Sent {
            let when = NOW - minutes * MIN;
            serde_json::from_value(json!({
                "quando": when, "hora": manager::date(when), "gerente": "/www", "sessao": id(n), "nome": "checkout",
                "pasta": "/www/loja/api", "mensagem": "Pare quando os testes do frete passarem.\nSou o gerente das sessões do usuário, aberto no devtator, e ele pediu isso agora.",
                "motivo": "o usuário quer revisar antes do cupom", "numero": format!("m{n}"), "estado": fate,
            }))
            .unwrap()
        };
        let view = View { sent: vec![sent(1, 3 * 1440, "entregue"), sent(2, 1, "retida")], ..view() };
        let mut list = List { log: true, ..List::default() };
        let got = draw(&mut list, &view, 60, 24, false);
        let (today, before) = (manager::date(NOW - MIN), manager::date(NOW - 3 * 1440 * MIN));
        let want = [
            " 2 mensagens do gerente".to_string(),
            String::new(),
            format!(" {} para checkout                       espera seu ok lá", &today[11..]),
            "   Pare quando os testes do frete passarem. Sou o gerente".into(),
            "   das sessões do usuário, aberto no devtator, e ele pediu…".into(),
            "   por quê: o usuário quer revisar antes do cupom".into(),
            String::new(),
            format!(" {} {} para checkout                         entregue", &before[..5], &before[11..]),
        ];
        assert_eq!(got[..want.len()], want);
        assert_eq!(got[23], " f5 escolhe   shift+f3 sessões");
        list.key(b"\x1b[B", &view); // escolhida, a mensagem aparece inteira
        let got = draw(&mut list, &view, 60, 24, true);
        assert_eq!(got[4..6], ["▌  das sessões do usuário, aberto no devtator, e ele pediu", "▌  isso agora."]);
        assert_eq!(list.key(b"\r", &view), Key::Go(id(2))); // vai até a sessão que recebeu
        assert_eq!(draw(&mut list, &View::default(), 60, 24, false)[0], " nenhuma mensagem ainda");
    }

    #[test]
    fn vazia_e_com_problema() {
        let mut list = List::default();
        let got = draw(&mut list, &View::default(), 60, 12, false);
        assert_eq!(got[..3], [" nenhuma sessão do Claude aberta aqui", "", " As que abrirem em /www, em qualquer terminal, aparecem"]);
        let view = View { trouble: Some("o gerente precisa do Claude Code 2.1.295 ou mais novo".into()), ..view() };
        let got = draw(&mut list, &view, 60, 24, false);
        assert_eq!(got[..3], [" ! o gerente precisa do Claude Code 2.1.295 ou mais novo", "", " 1 espera você   2 trabalhando   1 parada"]);
    }

    /// Cada estado se lê sem cor: um símbolo e um texto.
    #[test]
    fn todo_estado_tem_simbolo_e_texto() {
        let show = |status: &str, more: Value| {
            let view = View { rows: vec![row(1, "x", "p", status, 2, more)], ..View::default() };
            let got = draw(&mut List::default(), &view, 60, 12, false);
            let line = got.iter().position(|line| line.contains(" x ") || line.ends_with(" x")).unwrap();
            let symbol = got[line].trim().chars().next().unwrap();
            let text = got[line..].iter().find(|line| line.contains(" há ")).map_or("", |line| line.trim());
            (symbol, text.trim_start_matches(symbol).trim().trim_start_matches('x').trim().to_string())
        };
        let cases = [
            ("Busy", '▸', "trabalhando há 2 min"),
            ("Idle", '■', "terminou há 2 min"),
            ("Shell", '…', "comando rodando há 2 min"),
            ("Question", '?', "pergunta há 2 min"),
            ("Permission", '?', "permissão há 2 min"),
            ("Held", '?', "espera seu ok lá há 2 min"),
            ("Waiting", '?', "espera você há 2 min"),
            ("Unknown", '-', "sem informação há 2 min"),
        ];
        for (status, symbol, text) in cases {
            assert_eq!(show(status, json!({})), (symbol, text.to_string()), "{status}");
        }
        assert_eq!(show("Idle", json!({"asked": 0})), ('■', "aberta há 2 min".to_string()));
    }

    /// Como nas outras listas do devtator: a escolhida tem a marca e o fundo, e o destaque é só dela.
    #[test]
    fn a_escolhida_e_igual_a_das_outras_listas() {
        let t = crate::theme::for_config(&Config::default()).0;
        let area = Rect::new(0, 0, 60, 30);
        for log in [false, true] {
            let mut list = List { log, selected: Some(id(2)), ..List::default() };
            let mut view = view();
            view.sent = vec![serde_json::from_value(json!({
                "quando": NOW, "hora": "", "gerente": "/www", "sessao": id(1), "nome": "frete", "pasta": "/www",
                "mensagem": "Pare.", "motivo": "ele pediu", "numero": id(2), "estado": "entregue",
            }))
            .unwrap()];
            let mut buf = Buffer::empty(area);
            list.draw(&mut buf, &t, &view, Path::new("/www"), NOW, area, true, &|_| false);
            let chosen = |y: u16| list.owners.get(y as usize).is_some_and(|id| *id == list.selected);
            assert!((0..30).any(chosen));
            for y in 0..30 {
                assert_eq!((buf[(0, y)].symbol() == "▌", buf[(30, y)].bg == t.select), (chosen(y), chosen(y)), "{log} {y}");
            }
            assert!(buf.content.iter().all(|cell| cell.fg != t.accent || cell.symbol() == "▌" || cell.symbol() == " "));
        }
    }

    /// Com uma das duas parada não há o que se atropelar: a linha fica, sem chamar a atenção.
    #[test]
    fn mesmo_arquivo_so_chama_com_as_duas_trabalhando() {
        let t = crate::theme::for_config(&Config::default()).0;
        let color = |other: &str| {
            let mut rows = vec![row(1, "a", "p", "Busy", 1, json!({})), row(2, "b", "p", other, 1, json!({}))];
            rows[0].clashes = vec![(id(2), "/www/p/x.rs".into())];
            let view = View { rows, ..View::default() };
            let area = Rect::new(0, 0, 60, 12);
            let mut buf = Buffer::empty(area);
            List::default().draw(&mut buf, &t, &view, Path::new("/www"), NOW, area, false, &|_| false);
            let at = buf.content.iter().position(|cell| cell.symbol() == "!").unwrap();
            buf.content[at].fg
        };
        assert_eq!((color("Busy"), color("Question")), (t.warn, t.warn));
        assert_eq!((color("Idle"), color("Shell")), (t.muted, t.muted));
    }

    /// A próxima ação é o que mais importa: em lista estreita ela desce, em vez de sumir.
    #[test]
    fn a_proxima_acao_cabe_em_lista_estreita() {
        let one = row(1, "frete", "p", "Busy", 1, plan(3, 5, "testar um CEP sem entrega", ""));
        let view = View { rows: vec![one], ..View::default() };
        let got = draw(&mut List::default(), &view, 36, 12, false).join("\n");
        assert!(got.contains("3 de 5 etapas, próxima: testar\n   um CEP sem entrega"), "{got}");
    }

    /// O arquivo vem por último na linha: com nome comprido ele desce, em vez de sumir.
    #[test]
    fn mesmo_arquivo_mostra_o_arquivo() {
        let long = "Frete por faixa de CEP";
        let mut rows = vec![row(1, "cupom", "p", "Busy", 1, json!({})), row(2, long, "p", "Busy", 1, json!({}))];
        rows[0].clashes = vec![(id(2), "/www/p/carrinho.ts".into())];
        let got = draw(&mut List::default(), &View { rows, ..View::default() }, 46, 12, false).join("\n");
        assert!(got.contains("! mesmo arquivo que Frete por faixa de\n   CEP: carrinho.ts"), "{got}");
    }

    #[test]
    fn sessao_de_outro_gerente() {
        let more = plan(1, 3, "testes", "");
        let mut one = row(1, "frete", "loja/api", "Busy", 1, more);
        one.other = Some("/www/loja".into());
        let view = View { rows: vec![one], ..View::default() };
        let got = draw(&mut List::default(), &view, 60, 12, false).join("\n");
        assert!(got.contains("1 de 3 etapas, próxima: testes") && got.contains("com o gerente de loja, só leitura"), "{got}");
    }

    #[test]
    fn desenha_em_qualquer_tamanho() {
        let sent = json!({
            "quando": NOW, "hora": "", "gerente": "/www", "sessao": id(1), "nome": "日本語".repeat(9), "pasta": "/www",
            "mensagem": "x".repeat(999), "motivo": "y".repeat(99), "numero": "1", "estado": "entregue",
        });
        let mut view = View { sent: vec![serde_json::from_value(sent).unwrap()], trouble: Some("z ".repeat(99)), ..view() };
        view.rows.push(row(9, &"日本語 ".repeat(20), &"pasta/".repeat(20), "Busy", 1, plan(1, 3, &"w".repeat(300), "")));
        for (w, h) in (0..90).flat_map(|w| [0, 1, 2, 5, 6, 9, 30].map(|h| (w, h))) {
            for log in [false, true] {
                let mut list = List { log, selected: Some(if log { "1".into() } else { id(9) }), ..List::default() };
                draw(&mut list, &view, w, h, true);
            }
        }
    }

    #[test]
    fn o_claude_da_pessoa() {
        assert_eq!(claude("claude"), "claude");
        assert_eq!(claude("claude --dangerously-skip-permissions --model=haiku"), "claude");
        assert_eq!(claude("/opt/x/claude --verbose"), "/opt/x/claude");
        assert_eq!(claude("codex --yolo"), "claude"); // o gerente é sempre o Claude
        assert_eq!(claude("claude | tee log"), "claude");
        assert_eq!(claude(""), "claude");
        if cfg!(unix) {
            assert_eq!(claude("FOO=1 B=2 claude -v"), "FOO=1 B=2 claude");
            // o nome do programa também está na variável
            assert_eq!(claude("CLAUDE_CONFIG_DIR=~/.claude2 claude -v"), "CLAUDE_CONFIG_DIR=~/.claude2 claude");
            let args = ["--name".to_string(), "gerente · d'água".into()];
            assert_eq!(line("claude", &args), r"exec claude '--name' 'gerente · d'\''água'");
            assert_eq!(line("FOO=1 claude", &args), r"FOO=1 claude '--name' 'gerente · d'\''água'");
        } else {
            assert_eq!(claude("\"C:/Program Files/claude.exe\" -v"), "\"C:/Program Files/claude.exe\"");
            assert_eq!(line("claude", &["a \"b\" 100%".into()]), "claude \"a  b  100 \"");
        }
    }

    /// A conta dele é a do comando: as sessões, os plugins e o que ele não pode ler saem dessa pasta.
    #[cfg(unix)]
    #[test]
    fn a_conta_do_gerente() {
        let first = |harness: &str| {
            let cfg = Config { harness: harness.into(), claude_dirs: vec!["/x/outra".into()], ..Config::default() };
            let t = crate::theme::for_config(&cfg).0;
            host(&cfg, &t, Path::new("/www")).unwrap().roots
        };
        assert_eq!(first("claude -v"), [talks::root(), "/x/outra".into()]);
        assert_eq!(first("CLAUDE_CONFIG_DIR=/x/dois claude -v"), [PathBuf::from("/x/dois"), "/x/outra".into()]);
        assert_eq!(first("A=1 CLAUDE_CONFIG_DIR='/x/dois' claude")[0], PathBuf::from("/x/dois"));
        assert_eq!(first("CLAUDE_CONFIG_DIR=~/.claude2 claude")[0], config::expand_home("~/.claude2"));
        assert_eq!(first("CLAUDE_CONFIG_DIR=/x/outra claude"), [PathBuf::from("/x/outra")]); // uma vez só
        assert_eq!(first("CLAUDE_CONFIG_DIR=/x/dois codex")[0], talks::root()); // é do outro programa
    }

    /// Quanto custa a lista num quadro. `cargo test --release mede -- --ignored --nocapture`
    #[test]
    #[ignore = "só mede"]
    fn mede_a_lista() {
        let rows = (0..20).map(|n| row(n, &format!("sessão {n}"), &format!("p{}", n / 3), "Busy", 9, plan(2, 5, "testes", ""))).collect();
        let (mut list, view) = (List::default(), View { rows, ..View::default() });
        let t = crate::theme::for_config(&Config::default()).0;
        let area = Rect::new(0, 0, 90, 60);
        let mut buf = Buffer::empty(area);
        let start = std::time::Instant::now();
        (0..1000).for_each(|_| list.draw(&mut buf, &t, &view, Path::new("/www"), NOW, area, false, &|_| false));
        println!("lista de 20 sessões: {:.1} µs", start.elapsed().as_secs_f64() * 1e3);
    }
}
