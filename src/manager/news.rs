//! Quando acordar o gerente, e o que contar a ele.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use super::{Ms, passed};
use super::changes::WINDOW;
use super::live::Status;
use super::watch::Row;
use crate::talks;

/// Quanto esperar para contar junto o que acontecer em seguida.
const TOGETHER: Ms = 5_000;
/// O turno mais curto que isto só é contado quando acaba.
const LONG: Ms = 30_000;
/// O mínimo entre dois avisos.
const GAP: Ms = 60_000;
/// De quanto em quanto tempo ele revisa, se houver sessão trabalhando.
const REVIEW: Ms = 15 * 60_000;
/// Quantos arquivos citar quando duas sessões mudam os mesmos.
const MAX_FILES: usize = 3;

/// O que aconteceu, e com qual conversa.
#[derive(Clone, PartialEq, Debug)]
enum Event {
    /// O gerente acabou de abrir.
    Start,
    /// Trabalha num pedido de que ele ainda não sabe.
    New(String),
    /// Era de outro gerente, que fechou.
    Yours(String),
    Done(String),
    Waits(String),
    /// O número dela e como se chamava.
    Closed(String, String),
    /// Duas que estão trabalhando mudaram o mesmo arquivo.
    Clash(String, String),
    Review,
}

#[derive(Default)]
pub struct News {
    before: Option<HashMap<String, Row>>,
    events: Vec<Event>,
    /// Quando veio a primeira novidade que ainda não foi contada.
    first: Ms,
    /// O último aviso: a hora e o que ele contou.
    last: Ms,
    told: Vec<Event>,
    /// Desde quando há sessão trabalhando sem uma revisão.
    review: Ms,
    /// O último pedido de cada sessão de que ele soube.
    asked: HashMap<String, Ms>,
    /// Quando ele soube de cada par de sessões no mesmo arquivo.
    clashes: HashMap<(String, String, PathBuf), Ms>,
}

impl News {
    /// Compara com a última vez e guarda o que mudou.
    pub fn step(&mut self, now: Ms, scope: &Path, rows: &[Row]) {
        let mut new = Vec::new();
        let working = rows.iter().any(|row| row.mine() && row.status == Status::Busy);
        let start = self.before.is_none();
        if start {
            new.push(Event::Start);
        }
        if start || !working {
            self.review = now;
        } else if passed(now, self.review, REVIEW) {
            self.review = now;
            new.push(Event::Review);
        }
        if let Some(before) = &self.before {
            for row in rows.iter().filter(|row| row.mine()) {
                compare(before.get(&row.id), row, &mut new);
            }
            // com o `/clear`, a conversa é outra e o processo é o mesmo: a sessão não fechou
            let gone = |old: &&Row| !rows.iter().any(|row| row.id == old.id || row.pid == old.pid);
            let closed = before.values().filter(|old| old.mine() && old.asked > 0).filter(gone);
            new.extend(closed.map(|old| Event::Closed(old.id.clone(), old.label(scope))));
        }
        for row in rows.iter().filter(|row| row.mine()) {
            let long = row.status == Status::Busy && passed(now, row.asked, LONG);
            let known = row.ours || row.steps().is_some() || self.asked.get(&row.id) == Some(&row.asked);
            if start || long && !known {
                self.asked.insert(row.id.clone(), row.asked);
                new.extend((!start).then(|| Event::New(row.id.clone())));
            }
        }
        // com uma parada, ninguém atropela ninguém: a lista mostra, e ele não precisa acordar
        let active = |row: &&Row| !row.status.done();
        for row in rows.iter().filter(active) {
            for (other, file) in row.clashes.iter().filter(|(other, _)| row.id < *other) {
                let Some(other) = rows.iter().filter(active).find(|row| row.id == *other) else { continue };
                let key = (row.id.clone(), other.id.clone(), file.clone());
                if (row.mine() || other.mine()) && self.clashes.get(&key).is_none_or(|told| passed(now, *told, WINDOW)) {
                    self.clashes.insert(key, now);
                    new.push(Event::Clash(row.id.clone(), other.id.clone()));
                }
            }
        }
        new.dedup();
        new.retain(|event| !self.events.contains(event));
        if self.events.is_empty() {
            self.first = now;
        }
        self.events.extend(new);
        self.before = Some(rows.iter().map(|row| (row.id.clone(), row.clone())).collect());
    }

    /// O que contar agora a um gerente parado. None se não há nada, ou ainda não é hora.
    pub fn notice(&mut self, now: Ms, scope: &Path, rows: &[Row]) -> Option<String> {
        let start = self.events.contains(&Event::Start);
        let ready = passed(now, self.first, TOGETHER) && passed(now, self.last, GAP);
        if self.events.is_empty() || !start && !ready {
            return None;
        }
        self.told = std::mem::take(&mut self.events);
        // só entra o que ainda é verdade, e o que ele ainda não leu
        let news = |row: &Row, event: &Event| match event {
            Event::Start if row.asked > 0 => Some(""),
            Event::Yours(id) if *id == row.id => Some("passou para você; "),
            Event::New(id) if *id == row.id && row.steps().is_none() => Some("recebeu um pedido; "),
            _ if row.read() => None,
            Event::Done(id) if *id == row.id && row.status.done() && row.ours => Some("respondeu à sua mensagem; "),
            Event::Done(id) if *id == row.id && row.status.done() => Some(""),
            Event::Waits(id) if *id == row.id && row.status.waits() => Some(""),
            _ => None,
        };
        let line = |row: &Row, news: &str| {
            let plan = match row.steps() {
                Some(plan) => format!("Plano: {} de {} etapas", plan.done(), plan.steps.len()),
                None if row.plan.is_some() => "O plano é de antes do último pedido".into(),
                None => "Sem plano".into(),
            };
            format!("- {}: {news}{}. {plan}", row.label(scope), row.state(now))
        };
        let (mut lines, mut review) = (Vec::new(), Vec::new());
        for row in rows.iter().filter(|row| row.mine()) {
            let found: Vec<_> = self.told.iter().filter_map(|event| news(row, event)).collect();
            if !found.is_empty() {
                lines.push(line(row, &found.concat()));
            } else if self.told.contains(&Event::Review) && row.status == Status::Busy {
                review.push(line(row, ""));
            }
        }
        for event in &self.told {
            match event {
                Event::Closed(id, label) if !rows.iter().any(|row| row.id == *id) => lines.push(format!("- {label}: fechou")),
                Event::Clash(one, other) => lines.extend(clash(scope, rows, one, other)),
                _ => {}
            }
        }
        if !lines.is_empty() {
            let title = if start { format!("Você acabou de abrir em {}. Sessões:", scope.display()) } else { "Novidades das sessões:".into() };
            lines.insert(0, title);
        }
        if !review.is_empty() {
            lines.push("Revisão de 15 minutos. Trabalhando agora:".into());
            lines.append(&mut review);
        }
        if lines.is_empty() {
            return None;
        }
        self.last = now;
        Some(lines.join("\n"))
    }

    /// Ninguém leu o último aviso: o que ele contava volta para a fila.
    pub fn unread(&mut self) {
        let told = std::mem::take(&mut self.told);
        self.events.retain(|event| !told.contains(event));
        self.events.splice(0..0, told);
    }
}

/// O que mudou numa sessão entre duas olhadas.
fn compare(old: Option<&Row>, row: &Row, new: &mut Vec<Event>) {
    if old.is_some_and(|old| old.other.is_some()) {
        new.push(Event::Yours(row.id.clone()));
        return;
    }
    let same = |old: &Row| (old.status, old.since) == (row.status, row.since);
    // o comando em segundo plano acabou, ou ficou, sem um turno novo
    let shell = |old: &Row| old.status != row.status && old.status.done() && row.status.done();
    if old.is_some_and(|old| same(old) || shell(old)) {
        return;
    }
    if row.status.waits() && !(row.status == Status::Held && row.ours) {
        new.push(Event::Waits(row.id.clone()));
    }
    // a resposta a uma mensagem dele também conta, senão o plano ficaria velho. Não vira um ciclo:
    // `gate` limita quantas ele manda sem a pessoa falar
    if row.status.done() && row.asked > 0 {
        new.push(Event::Done(row.id.clone()));
    }
}

/// A linha do conflito entre duas sessões. None se uma fechou, ou se a mudança já ficou antiga.
fn clash(scope: &Path, rows: &[Row], one: &str, other: &str) -> Option<String> {
    let find = |id: &str| rows.iter().find(|row| row.id == id);
    let (one, other) = (find(one)?, find(other)?);
    let files = one.clashes.iter().filter(|(id, _)| *id == other.id);
    let files: Vec<_> = files.map(|(_, file)| file.strip_prefix(scope).unwrap_or(file).display().to_string()).collect();
    let more = if files.len() > MAX_FILES { format!(" e mais {}", files.len() - MAX_FILES) } else { String::new() };
    let shown = files[..files.len().min(MAX_FILES)].join(", ");
    let (one, other) = (one.label(scope), other.label(scope));
    (!files.is_empty()).then(|| format!("- {one} e {other} mudaram há pouco o mesmo arquivo: {}{more}", talks::clean(&shown)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::manager::store::{Plan, Step};
    use Status::*;

    /// A sessão `n`, na pasta de mesmo número.
    fn row(n: u32, status: Status, since: Ms) -> Row {
        Row {
            id: format!("{n:08}-0000-4000-8000-000000000000"),
            pid: n,
            name: format!("s{n}"),
            dir: format!("/w/p{n}").into(),
            status,
            since,
            asked: 1,
            person: 1,
            auto: false,
            other: None,
            ours: false,
            clashes: Vec::new(),
            plan: None,
            address: None,
            talk: None,
        }
    }

    /// Um gerente que já contou o que havia quando abriu. O relógio começa em 1000 segundos.
    struct Desk(News);

    impl Desk {
        fn new(rows: &[Row]) -> Self {
            let mut news = News::default();
            news.step(0, Path::new("/w"), rows);
            news.notice(0, Path::new("/w"), rows);
            news.review = 1000 * SEC;
            Self(news)
        }

        /// Passa para o segundo `sec` e diz o que ele ouve.
        fn at(&mut self, sec: Ms, rows: &[Row]) -> Option<String> {
            self.0.step(sec * SEC, Path::new("/w"), rows);
            self.0.notice(sec * SEC, Path::new("/w"), rows)
        }
    }

    const SEC: Ms = 1000;

    fn lines(text: Option<String>) -> Vec<String> {
        text.unwrap_or_default().lines().filter(|line| line.starts_with("- ")).map(str::to_string).collect()
    }

    #[test]
    fn termina_espera_e_fecha() {
        let busy = [row(1, Busy, 1), row(2, Busy, 1), row(3, Busy, 1)];
        let mut desk = Desk::new(&busy);
        assert_eq!(desk.at(1000, &busy), None);
        let after = [row(1, Idle, 1001 * SEC), row(2, Question, 1001 * SEC)];
        assert_eq!(desk.at(1001, &after), None); // espera as próximas
        let got = lines(desk.at(1006, &after));
        assert_eq!(
            got,
            [
                "- «s1» p1 [00000001]: terminou. Sem plano",
                "- «s2» p2 [00000002]: pergunta. Sem plano",
                "- «s3» p3 [00000003]: fechou",
            ]
        );
        // nada mudou: nada a contar
        assert_eq!(desk.at(2000, &after), None);
    }

    #[test]
    fn chegam_juntas_e_no_maximo_uma_vez_por_minuto() {
        let busy = [row(1, Busy, 1), row(2, Busy, 1)];
        let mut desk = Desk::new(&busy);
        let one = [row(1, Idle, 1001 * SEC), row(2, Busy, 1)];
        let both = [row(1, Idle, 1001 * SEC), row(2, Idle, 1004 * SEC)];
        assert_eq!(desk.at(1001, &one), None);
        assert_eq!(desk.at(1005, &both), None);
        assert_eq!(lines(desk.at(1006, &both)).len(), 2);
        let again = [row(1, Permission, 1010 * SEC), row(2, Idle, 1004 * SEC)];
        for sec in [1010, 1020, 1065] {
            assert_eq!(desk.at(sec, &again), None, "{sec}");
        }
        assert_eq!(lines(desk.at(1066, &again)), ["- «s1» p1 [00000001]: permissão. Sem plano"]);
    }

    /// Ele escreve e a sessão responde: ele relê uma vez, para o plano não ficar velho, e nada mais.
    #[test]
    fn a_resposta_a_ele_acorda_uma_vez() {
        let mut desk = Desk::new(&[row(1, Idle, 1), row(2, Idle, 1), row(3, Idle, 1)]);
        let ours = |status, since| Row { ours: true, ..row(1, status, since) };
        let held = Row { ours: true, ..row(2, Held, 1001 * SEC) };
        let rest = row(3, Idle, 1);
        // começar a trabalhar, ou reter a mensagem dele, não é novidade
        let busy = [ours(Busy, 1001 * SEC), held.clone(), rest.clone()];
        assert_eq!((desk.at(1001, &busy), desk.at(1008, &busy)), (None, None));
        let done = [ours(Idle, 1009 * SEC), held.clone(), rest.clone()];
        desk.at(1009, &done);
        assert_eq!(lines(desk.at(1014, &done)), ["- «s1» p1 [00000001]: respondeu à sua mensagem; terminou. Sem plano"]);
        assert_eq!(desk.at(2000, &done), None);
        // uma pergunta à pessoa também é, e a mensagem retida de outra sessão
        let other = row(3, Held, 2001 * SEC);
        let all = [ours(Question, 2001 * SEC), held, other];
        assert_eq!(desk.at(2001, &all), None);
        let got = lines(desk.at(2006, &all));
        assert_eq!(got, ["- «s1» p1 [00000001]: pergunta. Sem plano", "- «s3» p3 [00000003]: espera seu ok lá. Sem plano"]);
    }

    /// Na hora de contar, o que já não é verdade fica de fora.
    #[test]
    fn o_que_passou_nao_e_contado() {
        let mut desk = Desk::new(&[row(1, Busy, 1), row(2, Busy, 1), row(3, Busy, 1)]);
        desk.at(1001, &[row(1, Permission, 1001 * SEC), row(2, Idle, 1001 * SEC)]); // a 3 some da leitura
        let now = [row(1, Busy, 1002 * SEC), row(2, Busy, 1003 * SEC), row(3, Busy, 1)];
        assert_eq!(desk.at(1006, &now), None);
        assert_eq!(desk.at(1100, &now), None);
    }

    /// O plano gravado depois que ela parou é a prova de que ele leu a conversa: contar de novo só gastaria.
    #[test]
    fn o_que_ele_ja_leu_nao_e_contado() {
        let mut desk = Desk::new(&[row(1, Busy, 1), row(2, Busy, 1)]);
        let read = |when| [Row { plan: plan(when), ..row(1, Question, 1001 * SEC) }, row(2, Idle, 1001 * SEC)];
        desk.at(1001, &read(900));
        assert_eq!(lines(desk.at(1006, &read(1003))), ["- «s2» p2 [00000002]: terminou. Sem plano"]);
        // parou outra vez: agora é novidade
        let again = [Row { plan: plan(1003), ..row(1, Idle, 1100 * SEC) }];
        desk.at(1100, &again);
        assert!(lines(desk.at(1106, &again)).contains(&"- «s1» p1 [00000001]: terminou. Plano: 0 de 0 etapas".to_string()));
    }

    #[test]
    fn turno_mais_curto_que_uma_olhada() {
        let mut desk = Desk::new(&[row(1, Idle, 1)]);
        desk.at(1001, &[row(1, Idle, 1001 * SEC)]);
        assert_eq!(lines(desk.at(1006, &[row(1, Idle, 1001 * SEC)])).len(), 1);
        // um comando em segundo plano que só acabou não é um turno
        desk.at(1100, &[row(1, Shell, 1100 * SEC)]);
        desk.at(1101, &[row(1, Idle, 1101 * SEC)]);
        assert_eq!(desk.at(1200, &[row(1, Idle, 1101 * SEC)]), None);
    }

    fn plan(when: Ms) -> Option<Plan> {
        Some(Plan { goal: "g".into(), steps: vec![], next: "n".into(), waits: "".into(), when: when * SEC, stuck: false })
    }

    /// O turno curto é contado quando acaba. O comprido, também no meio: a lista precisa das etapas.
    #[test]
    fn pedido_novo_conta_se_o_turno_demora() {
        let busy = |asked: Ms, old| [Row { asked: asked * SEC, plan: old, ..row(1, Busy, asked * SEC) }];
        let mut desk = Desk::new(&[]);
        let open = [Row { asked: 0, ..row(1, Idle, 1001 * SEC) }];
        for sec in [1001, 1100] {
            assert_eq!(desk.at(sec, &open), None, "{sec}");
        }
        for sec in [1101, 1130, 1131] {
            assert_eq!(desk.at(sec, &busy(1101, None)), None, "{sec}");
        }
        let line = "- «s1» p1 [00000001]: recebeu um pedido; trabalhando. ";
        assert_eq!(lines(desk.at(1136, &busy(1101, None))), [format!("{line}Sem plano")]);
        assert_eq!(desk.at(1300, &busy(1101, None)), None);
        // outro pedido: as etapas gravadas são do anterior
        desk.at(1431, &busy(1401, plan(1200)));
        let got = lines(desk.at(1436, &busy(1401, plan(1200))));
        assert_eq!(got, [format!("{line}O plano é de antes do último pedido")]);
        // o gerente já gravou as deste
        for sec in [1531, 1600] {
            assert_eq!(desk.at(sec, &busy(1501, plan(1505))), None, "{sec}");
        }
        // acabou antes: só o fim é novidade
        desk.at(1701, &busy(1701, None));
        let done = [Row { asked: 1701 * SEC, ..row(1, Idle, 1720 * SEC) }];
        desk.at(1720, &done);
        assert_eq!(lines(desk.at(1725, &done)), ["- «s1» p1 [00000001]: terminou. Sem plano"]);
        // `/clear`: a conversa é outra, no mesmo processo, e a sessão não fechou
        let clear = [Row { pid: 1, asked: 0, ..row(9, Idle, 1800 * SEC) }];
        desk.at(1800, &clear);
        assert_eq!(desk.at(1900, &clear), None);
    }

    #[test]
    fn automaticas_e_as_de_outro_gerente_nao_acordam() {
        let auto = |status, since| Row { auto: true, ..row(1, status, since) };
        let other = |status, since| Row { other: Some("/w/p2".into()), ..row(2, status, since) };
        let mut desk = Desk::new(&[auto(Busy, 1), other(Busy, 1), other(Busy, 1)]);
        desk.at(1001, &[auto(Idle, 1001 * SEC), other(Question, 1001 * SEC)]);
        assert_eq!(desk.at(1100, &[other(Question, 1001 * SEC)]), None);
        // o outro gerente fechou: agora ela é deste
        let mine = [row(2, Question, 1001 * SEC)];
        desk.at(1101, &mine);
        assert_eq!(lines(desk.at(1106, &mine)), ["- «s2» p2 [00000002]: passou para você; pergunta há 1 min. Sem plano"]);
    }

    #[test]
    fn mesmo_arquivo_acorda_uma_vez() {
        let clash = |n: u32, other: u32, status, files: &[&str]| Row {
            clashes: files.iter().map(|file| (row(other, Busy, 1).id, format!("/w/loja/{file}").into())).collect(),
            ..row(n, status, 1)
        };
        let both = |status, files: &[&str]| [clash(1, 2, status, files), clash(2, 1, Busy, files)];
        let line = "- «s1» p1 [00000001] e «s2» p2 [00000002] mudaram há pouco o mesmo arquivo: loja/Cart.php";
        let mut desk = Desk::new(&[row(1, Idle, 1), row(2, Busy, 1)]);
        // uma já parou: ninguém atropela ninguém
        for sec in [1001, 1100] {
            assert_eq!(desk.at(sec, &both(Idle, &["Cart.php"])), None, "{sec}");
        }
        assert_eq!(desk.at(1101, &both(Busy, &["Cart.php"])), None);
        assert_eq!(lines(desk.at(1106, &both(Busy, &["Cart.php"]))), [line]);
        assert_eq!(desk.at(1200, &both(Busy, &["Cart.php"])), None);
        // as mesmas duas, em outro arquivo
        desk.at(1201, &both(Busy, &["Cart.php", "Frete.php"]));
        assert_eq!(lines(desk.at(1206, &both(Busy, &["Cart.php", "Frete.php"]))), [format!("{line}, loja/Frete.php")]);
        // na revisão não repete, e depois de meia hora, sim
        desk.at(1900, &both(Busy, &["Cart.php"]));
        let review = desk.at(1905, &both(Busy, &["Cart.php"])).unwrap();
        assert!(review.contains("Revisão") && !review.contains("Cart.php"), "{review}");
        desk.at(1101 + WINDOW / SEC, &both(Busy, &["Cart.php"]));
        assert!(lines(desk.at(1200 + WINDOW / SEC, &both(Busy, &["Cart.php"]))).contains(&line.to_string()));

        // com uma automática vale; entre duas em que ele não manda, não há o que fazer
        let auto = |row: Row| Row { auto: true, ..row };
        let [one, other] = both(Busy, &["Cart.php"]);
        let mut desk = Desk::new(&[]);
        let rows = [auto(one.clone()), other.clone()];
        desk.at(1001, &rows);
        assert!(lines(desk.at(1006, &rows)).contains(&line.replace(" e «", " (automática) e «")));
        let mut desk = Desk::new(&[]);
        let rows = [auto(one), auto(other)];
        desk.at(1001, &rows);
        assert_eq!(desk.at(1006, &rows), None);
    }

    #[test]
    fn revisao_so_com_sessao_trabalhando() {
        let quarter = REVIEW / SEC;
        let idle = [row(1, Idle, 1)];
        let mut desk = Desk::new(&idle);
        assert_eq!(desk.at(1000 + 4 * quarter, &idle), None);
        // o quarto de hora conta de quando ela começou a trabalhar
        let start = 1001 + 4 * quarter;
        let busy = [row(1, Busy, start * SEC)];
        assert_eq!(desk.at(start, &busy), None);
        assert_eq!(desk.at(start + quarter - 2, &busy), None);
        desk.at(start + quarter, &busy);
        let got = desk.at(start + quarter + 5, &busy).unwrap();
        assert!(got.contains("Revisão") && got.contains("«s1» p1 [00000001]: trabalhando há 15 min"), "{got}");
        assert_eq!(desk.at(start + quarter + 100, &busy), None);
        desk.at(start + 2 * quarter + 5, &busy);
        assert!(desk.at(start + 2 * quarter + 10, &busy).is_some());
        // uma automática trabalhando não conta
        let auto = [Row { auto: true, ..row(1, Busy, 1) }];
        let mut desk = Desk::new(&auto);
        assert_eq!(desk.at(1000 + 4 * quarter, &auto), None);
    }

    /// O acerto da hora pela rede, ou o fim do horário de verão, não podem calar o gerente.
    #[test]
    fn o_relogio_pode_voltar() {
        let busy = [row(1, Busy, 1)];
        let mut desk = Desk::new(&busy);
        desk.at(9000, &busy);
        desk.at(9005, &busy); // contou agora há pouco, na revisão
        let done = [row(1, Idle, 1001 * SEC)];
        desk.at(1001, &done);
        assert_eq!(lines(desk.at(1070, &done)), ["- «s1» p1 [00000001]: terminou há 1 min. Sem plano"]);
        let quarter = REVIEW / SEC;
        let busy = [row(1, Busy, 1100 * SEC)];
        desk.at(1100, &busy);
        desk.at(500, &busy);
        assert!(desk.at(505, &busy).unwrap().contains("Revisão"));
        assert_eq!(desk.at(499 + quarter, &busy), None);
    }

    #[test]
    fn ao_abrir_conta_o_que_ha() {
        let step = |done| Step { name: "x".into(), done };
        let plan = Plan { goal: "g".into(), steps: [true, true, false].map(step).into(), next: "n".into(), waits: "".into(), when: 1, stuck: false };
        let rows = [
            row(1, Question, 1),
            Row { plan: Some(plan), ..row(2, Busy, 1) },
            Row { auto: true, ..row(3, Busy, 1) },
            Row { asked: 0, ..row(4, Idle, 1) },
        ];
        let mut news = News::default();
        news.step(500_000, Path::new("/w"), &rows);
        // sem esperar: a lista precisa dos objetivos logo
        let got = news.notice(500_000, Path::new("/w"), &rows).unwrap();
        assert!(got.starts_with("Você acabou de abrir em /w"), "{got}");
        assert_eq!(
            lines(Some(got)),
            [
                "- «s1» p1 [00000001]: pergunta há 8 min. Sem plano",
                "- «s2» p2 [00000002]: trabalhando há 8 min. Plano: 2 de 3 etapas",
            ]
        );
        let mut news = News::default();
        news.step(0, Path::new("/w"), &[]);
        assert_eq!(news.notice(99_000, Path::new("/w"), &[]), None);
    }

    /// O aviso que ninguém leu volta, com o que ainda valer.
    #[test]
    fn aviso_que_ninguem_leu() {
        let mut desk = Desk::new(&[row(1, Busy, 1), row(2, Busy, 1)]);
        let rows = [row(1, Idle, 1001 * SEC), row(2, Idle, 1001 * SEC)];
        desk.at(1001, &rows);
        assert_eq!(lines(desk.at(1006, &rows)).len(), 2);
        desk.0.unread();
        let later = [row(1, Idle, 1001 * SEC), row(2, Busy, 1020 * SEC)];
        assert_eq!(desk.at(1020, &later), None);
        assert_eq!(lines(desk.at(1066, &later)), ["- «s1» p1 [00000001]: terminou há 1 min. Sem plano"]);
    }

    #[test]
    fn o_estado_que_aparece() {
        let state = |row: &Row| row.state(600_000);
        assert_eq!(state(&row(1, Idle, 600_000)), "terminou");
        assert_eq!(state(&row(1, Shell, 300_000)), "comando rodando há 5 min");
        assert_eq!(state(&row(1, Busy, 0)), "trabalhando"); // sem a hora
        assert_eq!(state(&Row { asked: 0, ..row(1, Idle, 540_000) }), "aberta há 1 min");
        // o gerente leu a conversa e viu que falta uma resposta
        let plan = |when, waits: &str| Plan { goal: "".into(), steps: vec![], next: "".into(), waits: waits.into(), when, stuck: false };
        let asks = |status, when, waits| Row { plan: Some(plan(when, waits)), ..row(1, status, 540_000) };
        assert_eq!(state(&asks(Idle, 541_000, "2 ou 3 casas?")), "pergunta há 1 min");
        assert!(asks(Idle, 541_000, "2 ou 3 casas?").waits());
        // depois do que ele leu ela andou, por uma mensagem dele ou um comando que acabou: falta a resposta
        assert_eq!(state(&asks(Idle, 539_000, "2 ou 3 casas?")), "pergunta há 1 min");
        // a pessoa falou, ou a caixa em que o Claude perguntava sumiu
        let spoke = Row { person: 539_500, ..asks(Idle, 539_000, "2 ou 3 casas?") };
        assert_eq!(state(&spoke), "terminou há 1 min");
        let boxed = Plan { stuck: true, ..plan(539_000, "2 ou 3 casas?") };
        assert!(!Row { plan: Some(boxed), ..row(1, Idle, 540_000) }.waits());
        assert_eq!(state(&asks(Busy, 541_000, "2 ou 3 casas?")), "trabalhando há 1 min");
        assert!(!asks(Idle, 541_000, "").waits());
        // sem as horas não dá para saber
        assert!(!Row { since: 0, person: 0, ..asks(Idle, 541_000, "2 ou 3 casas?") }.waits());
        // ela parou perguntando: o estado continua o dela, e o que falta responder aparece
        let stuck = asks(Permission, 541_000, "pode apagar a tabela?");
        assert_eq!((&*state(&stuck), stuck.asks()), ("permissão há 1 min", Some("pode apagar a tabela?")));
    }
}
