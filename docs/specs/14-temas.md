# Spec 14: Temas

Status: aprovada em 25/12/2026 e implementada em 26/12/2026

## Objetivo

Todo tema fica legível em qualquer terminal, claro ou escuro, e pinta a tela inteira. As telas ganham um visual só.

## O que está errado hoje

Conferido no binário 0.4.0, em um terminal escuro e em um claro.

| Erro | Causa |
|---|---|
| Tema claro some no terminal escuro (contraste 1,1), e o `devtator`, que é o padrão, some no claro (1,5) | `fundo = do terminal` troca o texto e deixa o fundo como está |
| Com `fundo = do tema`, só o header e o diff mudam. O harness e os terminais ficam com o fundo antigo | A sessão não pinta o que está em volta deles |
| O harness escolhe as cores dele para o fundo errado | A pergunta sobre o fundo vai para o terminal, e não para o tema |
| O Claude com `theme: dark` escreve branco num tema claro | Nada avisa o Claude |
| Prompt e `ls` com cores de outro tema | As 16 cores básicas vêm do terminal |
| Código apagado em cima do verde e do vermelho do diff (contraste 2,1 a 3,7) | Cada tema tem 35 cores escolhidas à mão |
| No `devtator`, erro e aviso são brancos, iguais ao texto | Idem |

## Como fica

### Os temas

Cada um tem versão escura e clara.

| Tema | Estilo | Substitui |
|---|---|---|
| `devtator` | Preto e branco. O padrão | `devtator` |
| `brasa` | Âmbar no escuro, papel e tijolo no claro | `brasa` e `papel` |
| `floresta` | Verde calmo | `floresta` |
| `oceano` | Azul frio | `ciano` e `devtator-claro` |
| `meia-noite` | Roxo, o mais próximo do btop | `meia-noite` |
| `terminal` | As cores do seu terminal, com o fundo dele | `fundo = do terminal` |

### Opções

- `luz` (`theme_light`): `automática`, `escura` ou `clara`. A automática segue o fundo do terminal.
- `fundo` sai. Quem quer o fundo do terminal, inclusive transparente, usa o tema `terminal`, que não tem como ficar ilegível.
- `tema` mostra uma amostra das cores na linha. Trocar muda a tela toda na hora.
- Config antiga continua valendo: os nomes da coluna "Substitui" viram o tema novo com a luz certa, e `theme_background = false` vira o tema `terminal`.

### Uma cor para cada coisa

- **Destaque:** o que está escolhido, aberto ou com o teclado. Nada mais.
- **Seleção:** fundo e a marca `▌`, igual na busca, no diff, em options e no menu do terminal. As outras linhas da busca não apagam mais.
- **Teclado:** as linhas em volta de quem está com ele ficam na cor de destaque.
- **Header:** botão fechado não tem fundo. Só o que está à vista acende.
- **Caixas:** help e o menu do terminal têm um fundo próprio, para se soltar da tela. As opções viraram uma tela inteira (`15-tela-de-opcoes.md`).
- **Estado:** erro vermelho, aviso amarelo e certo verde, em todos os temas.

Teclas, layout e textos não mudam.

### O arquivo do tema

10 cores por versão, no lugar de 35:

```toml
[escura]
bg = "#1d1613"
fg = "#e9dccb"
accent = "#f0a24a"
red = "#e8705a"
green = "#8fc27a"
yellow = "#e0b050"
blue = "#7fa7c9"
purple = "#c58fb5"
cyan = "#84b5a0"
orange = "#e08a4a"

[clara]
# as mesmas 10
```

- O devtator calcula o resto: apagado, linhas, fundos do diff, cores do código, projetos e as 16 cores dos programas.
- Cor com pouco contraste é ajustada só o necessário. Mínimos: texto 7, apagado, destaque, estado e código 4,5, número de linha 3.
- Tema seu com uma versão só: ela vale nas duas luzes.
- Tema seu no formato antigo continua funcionando, com as cores que ele define.

### O que roda dentro

- Texto e fundo padrão viram os do tema, e as 16 cores básicas também. Cor exata (RGB e as outras 240) passa como veio.
- O devtator responde às perguntas de cor (`OSC 4`, `10` e `11`) com o tema, sem repassar ao terminal. No tema `terminal`, a resposta é a do terminal.
- **Claude:** o `--settings` da sessão, que já leva o uso do plano, leva também `theme: auto`. A configuração da pessoa não muda. Testado no 2.1.358: vale por cima de `theme: dark`, e trocar o tema com ele aberto (aviso `CSI ? 997 n`) muda as cores na hora.
- Quem usa no Claude um tema para daltonismo fica com ele, na luz certa. Tema personalizado do Claude não é trocado.
- Comando com `--settings` próprio não é alterado: o Claude fica com o tema dele.

### Descobrir a luz do terminal

- Só pergunta com `luz = automática` ou com o tema `terminal`, uma vez, ao abrir.
- A pergunta vai junto com outra que todo terminal responde, para não esperar à toa. Sem resposta em 100 ms, fica escura.
- Resposta atrasada é descartada: nunca vira texto na busca.

## Sem perder velocidade

- As cores são calculadas ao carregar o tema, não a cada quadro.
- Metas: a mesma velocidade da v0.4.0, cerca de 3,7 MB, nenhuma acordada parado e abrir em até 1 ms a mais, fora a resposta do terminal.

Medido em 25/12/2026, com os dois binários intercalados na mesma máquina (mediana):

| | v0.4.0 | Com os temas |
|---|---|---|
| Abrir, com o terminal respondendo | 3,1 ms | 3,2 ms |
| Tecla na busca | 0,57 ms | 0,62 ms |
| Tecla na sessão | 0,74 ms | 0,73 ms |
| CPU por tecla, busca e sessão | 0,59 e 0,54 ms | 0,58 e 0,55 ms |
| Memória na sessão | 3,70 MB | 3,78 MB |
| 400 mil linhas no terminal | 227 ms | 215 ms |
| Acordadas parado, em 5 s | 0 | 0 |

Duas cópias iguais da v0.4.0 diferem em até 0,07 ms por tecla nesse teste. Em terminal que não responde às perguntas de cor, abrir leva 104 ms. Com `luz` fixa não há pergunta nem espera.

## Critérios de aceite

- [x] Os 6 temas, nas 2 luzes, em terminal claro e escuro: nenhum texto do devtator abaixo dos mínimos, conferido por teste. No tema `terminal`, as cores são as do seu terminal, sem ajuste.
- [x] Na sessão, nenhuma célula fica com o fundo do terminal, fora do tema `terminal` (192 telas do binário).
- [x] Programa que pergunta o fundo recebe o do tema.
- [x] O Claude abre na luz do tema com `theme: dark` na configuração da pessoa, e muda junto ao trocar em options (Claude 2.1.358).
- [ ] Codex e Kiro abrem legíveis nas duas luzes. Conferidos só até a tela de login. O Codex 0.180 está legível. No Kiro, em tema claro, a opção escolhida fica com contraste 2,6: é um roxo exato dele, que passa como veio.
- [x] Config e tema antigos continuam abrindo.
- [x] Terminal que não responde abre em até 100 ms a mais, sem lixo na busca.
- [x] Metas de velocidade medidas antes e depois.
- [x] Testes no Linux e no Windows, este na máquina do GitHub.

## Depois

- Acompanhar o terminal quando ele troca de claro para escuro com o devtator aberto.
