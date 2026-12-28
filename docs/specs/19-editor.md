# Spec 19: LazyVim na sessão

Status: implementada em 28/12/2026

## Objetivo

Editar um arquivo sem sair do devtator nem perder a conversa: uma tecla troca o Claude pelo LazyVim, e a mesma tecla volta.

## Como fica

```
 editor F8   loja ×   +  main              gerente F7   terminal F4   diff F3   menu F2
┌ LazyVim, no lugar do Claude ──────┃ diff e terminal, como já eram ───────
```

- O botão `editor` é o primeiro do header, no canto superior esquerdo, antes das abas. Acende com o editor à vista e some com menos de 60 colunas.
- Cada aba tem o seu editor, e o gerente também.
- O editor ocupa só o espaço do harness. O diff, o terminal e as divisões não mudam.

| Ação | Efeito |
|---|---|
| `F8` ou clique em `editor` | Troca o harness pelo editor, e de volta. O teclado vai para quem apareceu |
| `F5` ou clique | Troca o teclado entre o lado esquerdo, com quem estiver nele, e o terminal |
| `:q` | Na última janela de código, fecha o editor e volta ao harness. Com texto não salvo, o LazyVim pergunta antes. O próximo `F8` abre um novo |

- Em janela estreita, onde o diff, a lista de sessões ou o terminal cobre a tela toda, o `F8` mostra o editor. O diff fecha, e o terminal continua aberto por trás.

## Pastas e cores

- O editor já abre com as pastas à esquerda e o teclado nelas. `↑` `↓` escolhe, `Enter` abre o arquivo ou a pasta e `/` busca.
- O desenho é o do explorer do LazyVim, que o devtator não refaz: caixa de busca, ícones, linhas da árvore, pastas fechadas e `○` no que mudou no git. Só as cores vêm do tema.
- Ele usa 40 colunas. Com menos de 100 para o editor, como com o diff ao lado, encolhe para até 30.
- As teclas são as do LazyVim: `Espaço` e depois `e` esconde e mostra as pastas, `Ctrl+l` vai para o código e `Ctrl+h` volta.
- O editor usa as cores do tema do devtator: fundo, texto, linha escolhida e as mesmas cores de código do diff.
- As duas coisas só valem no editor aberto pelo devtator. O seu Neovim fora dele e os arquivos em `~/.config/nvim` não mudam.
- Trocar o tema em options vale no próximo editor que abrir. No tema `terminal`, o fundo é o do terminal.

## Pasta e estado

- O editor abre na mesma pasta em que o harness abriu.
- Trocar não fecha nada. No editor ficam os arquivos, o cursor e o texto não salvo. O harness continua trabalhando fora da vista.
- Ao voltar, o editor recebe o aviso de foco, e o LazyVim recarrega o que o Claude mudou, menos os arquivos com texto não salvo.
- O estado dura enquanto a aba está aberta.

## Como funciona

- É mais um pseudo-terminal com o emulador do harness (`src/term.rs`), que só existe depois do primeiro `F8`. Os ajustes de teclado e as respostas do terminal seguem as regras da spec 08.
- O comando é `nvim`, que usa a sua configuração, e o devtator não mexe nela. Quem não tem uma usa a que ele instala à parte. Ver `20-instalar-editor.md`.
- As cores e as pastas abertas vão por um script (`src/editor.lua`) que o devtator passa ao abrir o `nvim`. No Windows ele é gravado em `editor.lua`, na pasta de configuração do devtator. Ele reaplica as cores depois que o LazyVim carrega o tema dele, e abre as pastas pelo atalho do próprio LazyVim. Num `nvim` sem LazyVim, só as cores valem.
- `Ctrl+Z` não faz nada no editor: não há shell para voltar.
- Se o editor for encerrado à força, o Neovim guarda o rascunho e oferece recuperar ao abrir o arquivo de novo.
- Quando um programa pergunta se o terminal tem um modo de desenho que o emulador não tem, o devtator responde que não. Antes a pergunta ia para o terminal de verdade: ele dizia ter margens laterais, o Neovim rolava só o código com elas, e as pastas sumiam.
- Se falta algo para ele abrir, o `F8` diz o quê e oferece instalar, e o harness continua à vista.
- Quem está fora da vista continua sendo lido, para nada travar, mas não desenha. Se o espaço mudou, recebe o tamanho novo ao voltar.
- Se o harness terminar com o editor aberto, o editor aparece, e a aba só fecha depois dele.
- `quit` com algum editor aberto avisa que sai sem salvar e pede outro `Enter`. O `×` da aba inclui o editor nos avisos.
- Trazer o gerente para outro terminal fecha o editor dele. Quem pede vê antes um aviso, e só `Enter` confirma.

## Limites

- Com o editor ligado em options, `F8` é do devtator: o harness e os programas do terminal não recebem essa tecla.
- O LazyVim pede Neovim 0.11.2 ou mais novo.
- Os ícones pedem uma Nerd Font no terminal, que precisa ser fechado e aberto depois de instalar a fonte. Sem ela, aparecem quadrados no lugar.

## Fora desta spec

- Abrir no editor o arquivo escolhido no diff.
- Escolher outro editor em options.

## Critérios de aceite

- [x] `F8` e o botão alternam, e o teclado vai junto.
- [x] O editor abre com as pastas à vista, na pasta do harness.
- [x] `~/.config/nvim` fica igual.
- [x] As cores batem com as do tema (conferidos com o LazyVim: `devtator` escuro e `oceano` claro).
- [x] Texto não salvo, cursor e arquivos abertos continuam iguais depois de ir e voltar.
- [ ] O Claude termina uma resposta com o editor à vista, e ela está lá na volta.
- [x] Arquivo mudado pelo Claude aparece atualizado no editor ao voltar.
- [x] O editor ocupa só a área do harness: sozinho, com o diff, com o terminal e com os dois.
- [x] Rolar o código não estraga as pastas ao lado (conferido no VTE, o componente do Terminator).
- [x] Trocar não deixa ajuste de teclado de um no outro.
- [ ] Sem abrir o editor, nada muda em memória.
- [ ] Sem abrir o editor, a velocidade por tecla não muda.
- [x] Parado, 0% de CPU, com o editor à vista e escondido.
- [x] Sair do devtator não deixa processo órfão, e texto não salvo gera aviso antes.
- [x] Cada aba guarda o seu editor, e fechar uma não mexe nas outras.
- [ ] Funciona no Windows. Até aqui, só compila.
