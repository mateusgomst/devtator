# Spec 17: Abas

Status: aprovada e implementada em 28/12/2026

## Objetivo

Um devtator só, com todas as sessões em abas, em vez de um terminal aberto por projeto. Cada aba tem a sua pasta, o seu harness, os seus terminais e o seu diff. Pelo gerente, dá para ir a qualquer uma.

## Como fica

```
 gerente   loja  [devtator ×]  api   site   +  main      gerente F7   terminal F4   diff F3   menu F2
```

- **Cor:** cada aba tem sempre a cor do projeto dela. A que está à vista tem o fundo cheio, o nome em negrito e o `×`. As outras, só o nome colorido. Assim a cor não pula de uma aba para outra a cada clique.
- **Sem ícones de estado:** o que cada sessão está fazendo aparece no gerente.
- **Ordem:** a de abertura. Ir e voltar não muda a ordem.
- **Gerente:** depois de aberto, ele é a primeira aba, sem `×`. À vista, ela fica na cor de destaque do tema, que não é de nenhum projeto, as outras ficam sem fundo e o botão `gerente F7` acende. Clicar nela leva até ele. `Enter` ou dois cliques na lista vão até a aba. O botão aparece sempre, mesmo antes de abrir o gerente.
- **Nome:** o da pasta. Se duas pastas diferentes têm o mesmo nome, entra a de cima (`loja/api` e `site/api`). A segunda sessão da mesma pasta vira `loja 2`.

| Ação | Mouse |
|---|---|
| Nova sessão | `+`: a busca em tela cheia, para escolher uma pasta ou uma conversa. `Esc` desiste |
| Trocar | Clique na aba |
| Fechar | `×` na que está à vista, com pergunta |
| Trocar a cor do projeto | Botão direito na aba. O clique nunca troca a cor |

### Fechar

O `×` nunca fecha direto. A pergunta aparece no meio da tela, com o resto apagado atrás:

```
╭─ fechar sessão ──────────────────────────────────────╮
│ Fechar loja?                                         │
│                                                      │
│ A conversa fica salva em "continuar".                │
│ Há um comando rodando no terminal, e ele será        │
│ encerrado.                                           │
│                                                      │
│                                  cancelar    fechar  │
╰──────────────────────────────────────────────────────╯
```

- `Enter` ou `fechar` confirma. `Esc`, `cancelar` ou um clique fora desiste.
- Cada aviso só aparece quando vale: a conversa, com o Claude; o comando, com algo rodando num terminal da aba; e `É a última: o devtator fecha junto.`
- A aba some na hora. O harness termina de salvar fora da vista e, se não sair em 3 segundos, é encerrado.
- Sair pelo próprio harness (`/exit`) fecha a aba sem perguntar.

### Pouco espaço

Nesta ordem: some a branch; os nomes das outras abas encurtam, até 6 letras; ficam só as vizinhas da que está à vista, com `‹2` e `3›` contando as escondidas. Clicar na conta vai à mais próxima daquele lado. Com menos de 76 colunas, fica uma aba e `2/5`, que leva à próxima. A aba do gerente aparece a partir de 76 colunas ou com ele à vista. Com menos de 60, ela fica sozinha. Com menos de 50, some o botão dele: com ele à vista, clicar na aba volta ao projeto.

## Conversas recentes: 5 em vez de 3

A lista `continuar` mostra até 5 conversas, também no `+`. Se a janela cair, é por ali que elas voltam, uma por vez. Em terminal baixo ela mostra as que couberem, de 5 até 3, e o gerente vem antes da quarta. Ver `06-continuar-conversa.md`.

## Como funciona

- A janela já tinha várias salas por causa do gerente (`Room`, em `src/session.rs`). A aba é uma sala, na ordem do número dela.
- `src/tabs.rs` calcula onde fica cada aba. O desenho e o clique usam a mesma conta.
- O `+` usa a mesma tela de busca, sem a linha do gerente.

Medido no Linux, na versão de release, com um harness de mentira:

| | |
|---|---|
| Trocar de aba | 0,8 ms (o pior fica entre 3 e 5 ms) |
| CPU com 5 abas paradas | 0% |
| Memória da janela com 5 abas | 7 MB, fora os harness |

## Limites

- Só com o mouse, sem teclas novas: exceção à regra de `../visao.md`. Pelo teclado, dá para trocar de sessão pelo gerente (`F7`, `F5`, setas e `Enter`), mas não para abrir uma.
- Tudo está numa janela: se o terminal fecha, fecham todas. As conversas do Claude voltam por `continuar`, e o que rodava nos terminais se perde.
- Duas abas na mesma pasta mexem nos mesmos arquivos. O gerente avisa, se estiver aberto.

## Fora desta spec

- Arrastar para reordenar, renomear, reabrir sozinho as abas da última vez e atalhos de teclado.

## Critérios de aceite

- [x] Várias sessões na mesma janela, cada uma com os seus terminais e o seu diff, trabalhando fora da vista.
- [x] O `+` abre uma pasta ou uma conversa, e `Esc` volta sem abrir nada.
- [x] A lista do gerente leva até a aba, e a sessão que ele abre vira uma.
- [x] A cor de uma aba só muda com o botão direito.
- [x] O `×` pergunta antes e fecha só aquela, sem esperar o harness sair. A última fecha o devtator.
- [x] Em qualquer largura, nada passa por cima dos botões.
- [x] Depois de a janela cair, as conversas aparecem em `continuar`.
