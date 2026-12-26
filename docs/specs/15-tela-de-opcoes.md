# Spec 15: Tela de opções

Status: aprovada e implementada em 26/12/2026

## Objetivo

As opções viram uma tela inteira, em que você vê o efeito de cada mudança na hora. Para testar com o teclado: `../ui/preview.html`, `F2`, options.

## O que está errado hoje

| Problema | Causa |
|---|---|
| Trocar o tema não mostra como ele fica | O menu apaga tudo o que está atrás (`Theme::dim`): as cores viram cinza justamente na hora de escolher |
| Só dá para conhecer um tema passando por ele | A linha mostra um tema por vez, com 6 quadrados de cor |
| Não cabe mais opção | A caixa tem 64 colunas, e em terminal baixo a lista rola |

## Como fica

O mínimo na tela: as seções numa linha em cima, as opções da seção e, ao lado, uma miniatura do devtator. A moldura da miniatura é a única linha da tela.

- **Nada apagado atrás.** A tela cobre tudo e já está nas cores do tema.
- **Temas:** um ponto para cada um, na cor de destaque dele, com o nome do escolhido em cima. São todos, inclusive os seus. Com mais de 9, os pontos andam junto com o escolhido. `←` `→` ou um clique no ponto troca.
- **Miniatura:** um exemplo da parte onde a opção age, com texto fixo e só com o que muda. O diff é desenhado pelo mesmo código do diff de verdade.
- **Ajuda:** uma frase apagada, sempre no mesmo lugar. O resto da explicação fica nos comentários do `config.toml`.
- **Janela grande:** o conteúdo fica junto, no centro, em vez de se espalhar.

A primeira versão tinha três colunas com divisórias, uma linha por tema, a ajuda completa e uma miniatura com terminal, uso do plano e contadores. Saiu por ter informação demais.

| Seção | Opções | Miniatura |
|---|---|---|
| busca | pasta base, pastas ocultas | A busca |
| harness | harness, permissão, comando | O harness, perguntando antes de mudar um arquivo ou não |
| aparência | tema, luz | Harness e diff |
| diff | modo, destaque, cores do código | O diff |

São as opções de hoje, menos `cantos` (`rounded_corners`): sem a caixa de options, ela só mudaria os 4 cantos do help e do menu do terminal. As caixas ficam sempre arredondadas, e a chave antiga no `config.toml` é ignorada.

### Teclas

| Tecla | O que faz |
|---|---|
| `↑` `↓` | Passa pelas opções, também de uma seção para a outra |
| `Tab` e `Shift+Tab` | Pula de seção |
| `←` `→` | Muda o valor. `Enter` também, ou edita quando é texto |
| `/` | Procura uma opção pelo nome, pelo valor ou pela ajuda, sem ligar para acento |
| `r` | Volta a opção ao padrão |
| `Esc` ou `F2` | Volta ao menu. Editando ou procurando, cancela antes |

- **Mouse:** clicar na seção abre, no valor muda (no `‹` volta), no ponto troca o tema, na miniatura leva às opções daquela parte e no `‹` de cima volta ao menu.
- Continua salvando na hora, abrindo pelo menu e pelo `devtator --config`, na busca e dentro do harness.

### Pouco espaço

- Menos de 80 colunas: sai a miniatura. Os pontos continuam mostrando a cor de cada tema.
- Terminal baixo: saem as linhas em branco e os pontos dos temas, depois a ajuda, e a lista rola.

## Sem perder velocidade

- A miniatura é desenhada, não é uma sessão de verdade: nenhum processo, nenhuma leitura de pasta.
- As cores dos temas são calculadas ao abrir a tela e ao trocar a luz, e somem da memória ao fechar.
- Dentro do harness, a tela parada não acorda. Na busca, continua o ritmo do cursor: é ele que percebe o terminal que fechou sem avisar.
- O que está atrás não é desenhado enquanto ela está aberta.
- Metas, contra a v0.5.0: mesmo tempo para abrir o devtator e por tecla na busca e na sessão, e a mesma memória com a tela fechada.

Medido em 26/12/2026, com os binários intercalados na mesma máquina (mediana). A cópia é o mesmo binário da v0.5.0, para mostrar quanto o teste varia sozinho:

| | v0.5.0 | Cópia | Com a tela nova |
|---|---|---|---|
| Abrir, com o terminal respondendo | 4,5 ms | 4,6 ms | 4,6 ms |
| Tecla na busca | 0,74 ms | 0,76 ms | 0,74 ms |
| Tecla na sessão | 1,01 ms | 1,02 ms | 1,05 ms |
| Trocar o tema em options | 0,88 ms | 0,87 ms | 0,86 ms |
| Memória na sessão, depois de abrir e fechar options | 5,29 MB | 5,24 MB | 5,25 MB |
| Acordadas com options aberto na sessão, em 3 s | 6 | | 0 |

## Critérios de aceite

- [x] Trocar o tema muda a tela inteira e a miniatura, sem nada em cinza, na busca e dentro do harness.
- [x] Os temas da pasta do usuário aparecem como pontos, na cor deles. Com muitos temas, os pontos andam.
- [x] Toda opção de `OPTIONS` está em uma seção, conferido por teste.
- [x] `r` volta cada opção ao valor de `Config::default`.
- [x] Nada quebra de 20×5 até 300×100, e a ajuda não muda de lugar.
- [x] Ao fechar dentro do harness, a tela dele volta igual.
- [x] Metas de velocidade medidas antes e depois.
- [ ] Testes no Linux e no Windows. No Linux passam. Os do Windows rodam no GitHub, com o PR.

## Depois

Cada um com a sua spec, nesta ordem:

1. **Editor de cores:** mudar as 10 cores do tema ali mesmo, com o contraste ao lado, e salvar como tema seu.
2. **Sessão e busca:** diff e terminal à direita ou embaixo, tamanho inicial, o que já abre junto, o que aparece no header, níveis da busca e quantas conversas mostrar.
3. **Atalhos:** trocar as teclas de `F2` a `F6`.
