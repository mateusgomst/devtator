# UI do devtator

Versão: **v36**

Prévia das telas: `docs/ui/preview.html` (abra no navegador e use o teclado). Artifact: https://claude.ai/artifact/5HcGuTvmQ3E9r9TRgBSGWh (privado; republicar sempre neste link).

## Layout

Tudo nas cores do tema, sem caixa em volta, com uma coluna de até 68 colunas no centro. Terminal estreito ou baixo troca o logo e as letras grandes por versões menores.

- **Logo**: DEVTATOR em blocos, da cor de destaque à das linhas, com um cursor piscando dentro do O e a versão embaixo.
- **Primeira vez**: "meus projetos ficam em" (caminho com sugestão) e "e eu abro com" (`←` `→` troca), com o aviso de que ele pede permissão antes de agir. `START` grava e abre a busca. Volta a aparecer se a pasta base não existir mais.
- **Busca**: em cima, o nome e a pasta atual. Embaixo, o campo numa linha normal, as últimas conversas e a lista de pastas. A selecionada ganha um fundo e a marca `▌`, como em qualquer lista do devtator, e as outras continuam legíveis. Letras encontradas ficam sublinhadas, na cor de destaque.
- **Versão nova**: quando há uma, à direita da primeira linha da busca, `v0.12.0  f9 atualiza`. O caminho encurta para ela caber, e sem espaço fica só `f9 atualiza`. `F9` fecha a tela e roda o instalador no terminal. Não aparece no `+` das abas.
- **Gerente, na busca**: uma linha embaixo do campo, com o que ele faz e a tecla `f7` à direita. Se ele já está aberto em outro terminal, ela diz onde. Some ao buscar e sem o Claude instalado. Em terminal baixo, se não cabem os dois, ficam as conversas. Com ela escondida, o primeiro `F7` avisa que ele está em outro terminal, e só o segundo traz. Com um editor aberto lá, a caixa **Aviso do gerente** pergunta antes.
- **Continuar**: em cima das pastas, as 5 últimas conversas do Claude, com o nome, a pasta e há quanto tempo. A última já vem escolhida. Em terminal baixo ficam as que couberem, até 3. Somem ao buscar, dentro de uma pasta e em terminal com menos de 20 linhas. Com menos de 66 colunas, a pasta sai da linha.
- **Header**: a primeira linha dentro do harness. À esquerda, o botão `editor F8`, as abas e a branch. À direita, os botões `gerente F7`, `terminal F4`, `diff F3` e `menu F2`; só o que está à vista acende, na cor de destaque. O do gerente vira `? gerente` quando ele espera você. Some em terminal com menos de 8 linhas. Com menos de 76 colunas, os botões ficam sem a tecla. Com menos de 60, o do editor some, e com menos de 50, o do gerente. O do editor só existe com ele ligado em options.
- **Abas**: uma por sessão, na ordem em que abriram, sempre na cor do projeto. A que está à vista tem o fundo cheio, o nome em negrito e o `×`. As outras, só o nome colorido. Sozinha, ela mostra também a pasta de cima, se couber e a partir de 60 colunas. O `+` abre outra. Sem espaço, nesta ordem: some a branch, os nomes das outras encurtam até 6 letras e as mais longe viram uma conta (`‹2` e `3›`). Com menos de 76 colunas, uma aba e `2/5`.
- **Nova sessão**: a tela de busca, sem a linha do gerente. `Esc` volta para a sessão.
- **Fechar sessão**: caixa no meio da tela, com o resto apagado, os botões `cancelar` e `fechar` e só os avisos que valem: a conversa salva, o editor aberto, um comando rodando e a última sessão.
- **Uso do Claude**: na linha embaixo da caixa de texto dele, `contexto 42%   5h 9% zera em 2h40, às 16:00   7d 39% zera 23/12 às 11:00`. Só a porcentagem tem cor, em negrito: verde, amarela a partir de 75% e vermelha a partir de 90%. Sem espaço, nesta ordem: sai o tempo que falta; ficam só os horários (`16:00` e `23/12 11:00`); o contexto sai.
- **Cor do projeto**: uma das 8 do tema, a menos usada na primeira vez, e a mesma em qualquer janela. O botão direito na aba troca.
- **Editor**: o Neovim no lugar do harness, no mesmo espaço e na mesma pasta, com as cores do tema. Com o LazyVim, já abre com as pastas à vista: 40 colunas, ou menos em pouco espaço. Se falta algo para abrir, uma caixa no meio da tela diz o quê: `enter` instala num terminal novo ao lado, e `esc` deixa para depois.
- **Terminal**: o seu shell na pasta do projeto, do lado direito, com uma coluna de margem. Com o diff aberto, os dois dividem o lado: diff em cima, terminal embaixo. Escondido com algo rodando, o botão ganha um ponto verde.
- **Vários terminais**: a área do terminal se divide ao lado e embaixo, com a mesma linha fina das outras divisões. Cada um precisa de 10 colunas por 3 linhas; sem espaço, aparece só o que está com o teclado.
- **Menu do terminal**: caixa pequena junto do ponteiro, com copiar, colar, dividir na vertical, dividir na horizontal, ampliar e fechar. O que não dá para usar fica apagado. Com algo rodando, fechar vira `fechar mesmo assim`, em vermelho, e pede outro clique.
- **Seleção do mouse**: fundo azul e uma cor de letra só. Fica só dentro do terminal onde começou.
- **Pasta do diff**: a primeira linha do painel, apagada, com `▾`. Clicar abre um campo na mesma linha, sem lista: o resto do nome aparece apagado e `Tab` completa.
- **Git diff**: ao lado do harness. Resumo, lista de arquivos (até 1/4 da altura) e, embaixo, o arquivo escolhido inteiro, com o código colorido e as mudanças no lugar delas: fundo verde na linha nova, vermelho na removida, e mais forte no pedaço exato que mudou. O nome fica preso em cima dele, sem o caminho, que está na lista. Abre um pouco antes da primeira mudança. A barra de rolagem marca onde estão as mudanças. Linha comprida quebra. Com menos de 76 colunas ocupa a tela toda.
- **Diff lateral**: opção `modo`. O arquivo antigo fica à esquerda e o novo à direita, cada linha na altura da que ela era, com `╱╱╱` onde um lado não tem linha. Precisa de 70 colunas: o painel cresce até caber, ou ocupa a tela toda. Em terminal mais estreito e em arquivo todo novo, fica em sequência.
- **Quem está com o teclado**: as linhas em volta dele ficam na cor de destaque, e o cursor dele fica aceso.
- **Divisões**: linha entre o harness e o lado direito, outra deitada entre o diff e o terminal, e uma entre cada dois terminais, com uma parte grossa no meio. Todas abrem na metade. Arrastar ajusta, dois cliques voltam à metade. A do diff encosta embaixo do header ou no rodapé e continua à vista, para puxar de volta.
- **Gerente**: uma sessão como as outras. Depois de aberto, é a primeira aba, sem `×`. À vista, ela e o botão `gerente F7` ficam na cor de destaque, as outras abas ficam sem fundo e a pasta dele aparece no lugar da branch. A aba aparece a partir de 76 colunas ou com ele à vista, e sozinha com menos de 60. O `diff F3` dá lugar ao `sessões F3`. A conversa fica com 60% da largura.
- **Lista de sessões**: no lugar do diff. Em cima, o resumo: `1 espera você   2 trabalhando   1 parada`. Depois, as que esperam por você, com a pasta à direita, e as outras, por pasta. Cada uma tem símbolo, nome e estado e, embaixo, `3 de 5 etapas` com a próxima ação. O estado nunca é só cor: `?` espera você, `▸` trabalhando, `■` terminou, `…` comando rodando, `-` sem informação. Com menos de 44 colunas, o estado desce uma linha.
- **Mesmo arquivo**: `! mesmo arquivo que loja: Cart.php`, embaixo da sessão. Em `warn` com as duas trabalhando, e apagado quando uma delas parou.
- **Sessão escolhida**: a seleção de sempre, com fundo e `▌`. Ela abre o objetivo, as etapas com `[x]` e `[ ]`, há quanto tempo o gerente leu e se ela está nesta janela.
- **Mensagens do gerente**: no lugar da lista, da mais nova para a mais antiga: hora, para quem, se foi entregue, o texto e o motivo.
- **Aviso do gerente**: caixa no meio da tela quando ele está aberto em outro terminal, com `enter` para trazer a conversa e `esc` para deixar lá. Com um editor aberto lá, avisa que texto não salvo se perde. Enquanto ela vem, só o `esc` desiste.
- **Título da janela**: `devtator` nas telas e `projeto · devtator` dentro do harness. Ao sair, volta o título anterior.
- **Menu**: por cima da tela apagada, com `options`, `help` e `quit`, pelo teclado ou pelo mouse. É o mesmo na busca e dentro do harness. Com mais de uma sessão na janela, `quit` avisa quantas fecham e pede outro `Enter`. Com um editor aberto, avisa também que sai sem salvar.
- **Options**: a tela inteira, com nada apagado atrás e o mínimo de texto. As seções (busca, harness, aparência, diff e gerente) ficam numa linha em cima. Embaixo, as opções da seção e uma frase de ajuda, sempre no mesmo lugar. Ao lado, uma miniatura do devtator com um exemplo da parte onde a opção age. O tema tem um ponto para cada um, na cor dele. Com menos de 80 colunas sai a miniatura. Em terminal baixo, a lista rola.

## Temas

Cada tema tem uma versão escura e uma clara. A opção `luz` escolhe: `automática` segue o fundo do terminal, `escura` e `clara` fixam. O tema pinta tudo, inclusive o fundo do harness e dos terminais.

| Tema | Estilo |
|---|---|
| `devtator` | Padrão. Preto e branco, nos tons do Terminator |
| `brasa` | Âmbar no escuro, papel e tijolo no claro |
| `floresta` | Verde calmo, de pouco brilho |
| `oceano` | Azul frio |
| `meia-noite` | Roxo, o mais próximo do btop |
| `terminal` | As cores do seu terminal, com o fundo dele, inclusive transparente. Não tem arquivo nem as duas versões |

Um tema define 10 cores por versão: `bg`, `fg`, `accent`, `red`, `green`, `yellow`, `blue`, `purple`, `cyan` e `orange`. O devtator calcula as outras (`Theme::derive`, em `src/theme.rs`) e ajusta o que ficar difícil de ler:

| O quê | Contraste mínimo |
|---|---|
| Texto | 7 |
| Apagado, destaque, estados, código e projetos | 4,5 |
| Número de linha, sugestão e o que não dá para usar | 3 |

- **Destaque** (`accent`) é só para o que está escolhido, aberto ou com o teclado.
- **Estados**: erro em `red`, aviso em `yellow` e certo em `green`.
- **Programas da sessão**: o texto, o fundo e as 16 cores básicas viram os do tema. Cor exata passa como veio. Quem pergunta o fundo recebe o do tema.
- Arquivos no repositório: `themes/*.toml`, embutidos no binário. O `.deb` também instala em `/usr/share/devtator/themes/`, para servir de modelo.
- Tema próprio: copie um tema para `~/.config/devtator/themes/<nome>.toml`, mude as cores e escolha nas opções. Com uma versão só, ela vale nas duas luzes. Cor que faltar usa a do `devtator`. O formato antigo, de 35 cores sem versões, continua valendo.
- Quem quiser fixar uma cor calculada escreve o nome dela na versão: `muted`, `line`, `select`, `marked`, `ok`, `warn`, `error`, `added`, `removed`, `added_line`, `added_text`, `removed_line`, `removed_text`, `keyword`, `control`, `function`, `string`, `number`, `comment`, `type`, `variable` e de `project_1` a `project_8`. Essa não é ajustada.

## Princípios de usabilidade

- Pouca coisa na tela: o campo, a lista e uma linha de teclas.
- Toda tecla útil aparece na linha de teclas.
- Opções salvas a cada mudança. Não existe passo de salvar.
- Em options, `Tab` pula de seção, `/` procura uma opção e `r` volta ela ao padrão.
- `Esc` abre o menu na busca (com texto digitado, limpa antes). Dentro do harness, `Esc` é dele e o menu abre com `F2`. Em options e help, `Esc` fecha tudo e volta para a tela de antes, sem passar pelo menu.
- Mouse: vale no menu, em options (clicar no valor muda, no `‹` volta, no ponto troca o tema, na miniatura vai às opções daquela parte e no `‹` de cima sai) e na sessão. Em cima do harness, o mouse é dele. Na busca, o clique abre a conversa ou a pasta, e a roda move a seleção. No terminal e no código do diff, arrastar seleciona e copia, e o botão direito abre o menu dele. Na lista de sessões, um clique escolhe e dois vão até a sessão. Num programa que usa o mouse, a seleção pede `Ctrl`. No resto da tela, `Shift` + arrastar seleciona texto.
- Abas: só com o mouse, sem tecla nova. É a exceção de `visao.md`. Clique troca, `+` abre e `×` fecha.
- Teclado: fica na esquerda, com o harness ou o editor, ou no terminal. `F8` troca quem está na esquerda, sem fechar nenhum. `F5` ou um clique troca, e o cursor aceso mostra quem está com ele. `Shift+F5` vai para o próximo terminal, `F6` abre o menu dele e `Shift+F3` troca a pasta do diff. Um clique no diff leva o teclado para ele, e os cursores apagam: `Ctrl+C` copia a seleção, e `↑` `↓` `PgUp` `PgDn` `Home` `End` rolam. Qualquer outra tecla, `F5` ou um clique volta para quem estava com ele.
- Gerente: `F7` vai até ele e volta. Nele, `F5` passa do harness para a lista e dela para o terminal, e `Shift+F3` troca a lista pelas mensagens. Na lista, `↑` `↓` escolhem, `Enter` vai até a sessão se ela está nesta janela, e `Esc` volta.
- `Ctrl+Backspace` apaga a palavra, no mesmo passo do `Ctrl+←`: na busca, nos campos, no Claude e no terminal (`bash`, `zsh`, PowerShell e `cmd`). Num programa aberto no terminal, como o `vim`, a tecla é dele.
- Sair é uma escolha no menu: `quit`. `Ctrl+C` na busca abre o menu já nele, e `Ctrl+C` de novo sai.
- Erro de tema ou de harness vira aviso embaixo da busca. O devtator não fecha por causa deles.

## Histórico

| Versão | Mudança |
|---|---|
| v36 | A busca avisa quando há versão nova, e `F9` atualiza. A ajuda do menu ganha a tecla |
| v35 | Opção `editor`, na seção harness. Desligada, o botão some e o `F8` é do harness. Se falta algo para abrir, a caixa diz o quê, e `Enter` instala num terminal ao lado. No LazyVim do devtator, o arquivo abre pronto para escrever, com as teclas do VS Code |
| v34 | Trazer o gerente de outro terminal avisa quando há um editor aberto lá. Na busca, a caixa pergunta antes. `quit` com várias sessões e um editor aberto avisa das duas coisas |
| v33 | Editor no lugar do harness (`F8`), um por aba, com o botão no canto superior esquerdo, as cores do tema e as pastas à vista. `quit` e o `×` avisam se ele estiver aberto. Os avisos que não são do gerente ganham o título `aviso` |
| v32 | Abas: várias sessões na mesma janela, cada uma sempre na cor do projeto, com `+` para abrir e `×` para fechar, que pergunta antes. O gerente, depois de aberto, é a primeira aba, e o botão `gerente F7` aparece sempre. As conversas recentes passam de 3 para 5. `Esc` em options e help sai do menu inteiro, em vez de voltar a ele |
| v31 | O gerente de sessões: uma linha na busca e o `F7` abrem uma sessão do Claude que acompanha as outras, com a lista delas ao lado, o estado, as etapas e a próxima ação. `Shift+F3` mostra as mensagens que ele mandou. A janela passa a ter mais de uma sessão. Options ganha a seção `gerente` |
| v30 | Options com menos coisa: seções em cima, sem divisórias, um ponto por tema, uma frase de ajuda e uma miniatura só com o que muda |
| v29 | Options vira uma tela inteira, com seções, todos os temas à vista e uma miniatura que muda na hora. `/` procura e `r` volta ao padrão. Sai a opção `cantos`: as caixas são sempre arredondadas |
| v28 | A busca olha até 10 níveis de pastas, e a ajuda do menu diz isso. Pastas ocultas não aparecem mais: a opção `pastas ocultas`, em options, mostra |
| v27 | Temas refeitos: 6, cada um com versão escura e clara, e a opção `luz` no lugar de `fundo`. O tema pinta a tela inteira, também o harness e os terminais. Uma seleção só (`▌` com fundo) em todas as listas, botões do header sem fundo quando fechados, linhas acesas em volta de quem está com o teclado e fundo próprio nas caixas. Erro, aviso e certo têm cor em todos os temas |
| v26 | No Windows, a ajuda de `pasta base` e de `comando` fala do disco e do PowerShell. As telas são as mesmas, com os caminhos em `/` |
| v25 | Um clique no diff leva o teclado para ele: `Ctrl+C` copia e as setas rolam |
| v24 | O menu do terminal ganha ícone em todos os itens, e os de dividir viram `◫ dividir na vertical` e `⊟ dividir na horizontal`, como no Terminator |
| v23 | Texto selecionado com o mouse em azul (`marked` nos temas), com uma cor de letra só |
| v22 | A pasta do diff vira um campo só, sem lista, com `Tab`. O código do diff seleciona e copia. Linha quebrada pela largura é copiada como uma só |
| v21 | O terminal se divide, seleciona, copia e ganha um menu no botão direito (`F6`). O diff mostra de que pasta vem, deixa trocar (`Shift+F3`) e, numa pasta sem git, abre o repositório de dentro que mudou por último |
| v20 | O uso do Claude fica mais fácil de enxergar: texto na cor normal e porcentagem colorida, em negrito. O 5h ganha a hora em que zera, e o 7d a data e a hora. 1 cor nova nos temas |
| v19 | O uso do Claude embaixo da caixa de texto dele: contexto, limite de 5 horas com o tempo que falta para zerar, e limite de 7 dias. 2 cores novas nos temas |
| v18 | O harness abre pedindo permissão. A opção `permissão`, em options, troca para abrir sem pedir. Quem já tem o comando salvo continua como está |
| v17 | O nome da conversa saiu do header: ficam só a etiqueta do projeto e a branch |
| v16 | Terminal na pasta do projeto (`F4`), sozinho ou junto com o diff, com barra arrastável, e `F5` para trocar o teclado. O header ganha a etiqueta com a cor do projeto e o nome da conversa, no lugar do `devtator`. O título da janela começa pelo projeto. O diff mostra só o nome do arquivo em cima do código. 8 cores novas nos temas |
| v15 | As 3 últimas conversas em cima das pastas, para continuar de onde parou. Clique e roda do mouse na busca |
| v14 | Diff com o código colorido, o pedaço exato que mudou em destaque e o modo lateral. Options ganha a parte `diff`, com amostra. O diff abre na metade da tela. 12 cores novas nos temas |
| v13 | O diff mostra um arquivo por vez, inteiro, com as mudanças no lugar. A lista em cima troca de arquivo. Marcas na barra de rolagem mostram onde estão as mudanças |
| v12 | O menu abre na hora, sem a animação do fundo apagando |
| v11 | Header em cima, no lugar da barra de baixo, com botões clicáveis. Git diff ao lado do harness, com rolagem e divisão arrastável. Cores `added` e `removed` nos temas |
| v10 | Options sempre do mesmo tamanho. Saíram as opções de pastas ocultas e de branch: as duas coisas ficam sempre ligadas, com as ocultas no fim da lista. Menu e options aceitam clique |
| v9 | O campo da busca virou uma linha normal, sem letras grandes |
| v8 | Telas novas em preto e branco: logo em blocos, primeira vez numa frase, busca em letras grandes. Menu com options, help e quit no lugar da pergunta de sair. Barra, título e menu dentro do harness. Tema `ciano` guarda as cores antigas |
| v7 | Saiu o contador de pastas (`7 / 7`) da linha de busca |
| v6 | Lista única em ordem alfabética. Saíram os recentes, a linha "abrir esta pasta" e a opção `max_recents` |
| v5 | Recentes de qualquer nível na tela inicial, com o tempo desde a abertura. Linha "abrir esta pasta" |
| v4 | Busca em até 3 níveis, com o caminho apagado e o nome em evidência. Pergunta de sair com `F` sai em vermelho e `Esc` continua em verde |
| v3 | Layout Paleta (uma caixa só), 6 temas com 9 cores, opções salvas a cada mudança, primeiro uso sem assistente, confirmação ao sair. Saíram a caixa de prévia e a opção `show_preview` |
| v2 | Visual no estilo btop, temas próprios em arquivo, menu de opções (`F2`), passo Tema no assistente |
| v1 | Configuração dentro da TUI em 3 passos, busca com lista e prévia, autocomplete de pasta com cursor |
