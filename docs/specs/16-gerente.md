# Spec 16: Gerente de sessões

Status: implementada em 26/12/2026

## Objetivo

Com várias sessões do Claude abertas em projetos diferentes, ver em segundos o que cada uma faz, quanto falta e quais esperam por você. E pedir coisas sobre elas num lugar só: "peça para a loja parar depois dos testes", "avise a API que o contrato mudou".

O gerente é uma sessão normal do Claude Code, com instruções próprias. O modelo pensa; o devtator cuida da lista, dos avisos e da tela.

## Como fica

```
 gerente  /var/www                      projeto F7   terminal F4   sessões F3   menu F2
 > peça para a loja parar depois dos testes │ 1 espera você   2 trabalhando   1 parada
                                            │
 ● Avisei a loja. Ela está nos testes e     │ ? frete                           loja/api
   para quando eles terminarem.             │   pergunta há 4 min
                                            │   3 de 5 etapas, para você: 2 ou 3 casas?
                                            │
                                            │ loja/api
                                            │ ▸ checkout           trabalhando há 12 min
                                            │   1 de 4 etapas, próxima: teste do cupom
                                            │   ! mesmo arquivo que pedidos: Cart.php
                                            │
                                            │ cliente/site
                                            │ ■ menu do celular       terminou há 20 min
                                            │   5 de 5 etapas, nada a fazer
 >                                          │ ▸ tradução            trabalhando há 3 min
                                            │   automática, só leitura
```

- **Abrir:** o item `gerente` na busca, que vale para a pasta mostrada, ou `F7`. Dentro de um projeto, `F7` vai ao gerente da pasta base (ou do próprio projeto, se ele está fora dela) e volta. O projeto continua trabalhando enquanto isso.
- **`F3`** mostra e esconde a lista. **`Shift+F3`** troca a lista pelo registro das mensagens.
- **`F5`** leva o teclado para a lista. `↑↓`, ou um clique, escolhe uma sessão e abre o objetivo e as etapas dela. `Enter`, ou dois cliques, vai até ela, se estiver aberta nesta janela.

| Símbolo | Texto | Quando |
|---|---|---|
| `?` | `pergunta`, `permissão`, `espera seu ok lá` | Parou e espera você. Fica no topo |
| `▸` | `trabalhando` | No meio de um turno |
| `■` | `terminou`, ou `aberta` se ainda não recebeu nenhum pedido | Fim do turno. Se a conversa mostra que falta uma resposta sua, vira `?` |
| `…` | `comando rodando`, ou `abrindo` | Fim do turno, com um comando ainda em segundo plano. Ou a sessão que o gerente acabou de abrir |
| `-` | `sem informação` | O Claude mudou o formato do estado |
| `!` | `mesmo arquivo que ...` | Outra sessão mudou o mesmo arquivo na última meia hora |

As automáticas (`claude -p`) são só para leitura.

## O que ele faz

| Sozinho | Pergunta antes | Só a seu pedido | Nunca |
|---|---|---|---|
| Lembra o objetivo e as regras, corrige desvio, leva informação de uma sessão a outra, pede pausa quando duas mexem no mesmo arquivo e diz qual segue | Mudar objetivo, descartar trabalho, mandar fazer commit, push ou publicação, gastar, contrariar algo que você disse à sessão | Abrir sessão, que aparece na mesma janela | Editar arquivos, encerrar sessões, escrever para as automáticas |

## Quando ele acorda

- Uma sessão termina, fecha, passa a esperar por você, ou trabalha há mais de 30 segundos num pedido que ele ainda não leu.
- Duas que estão trabalhando mudam o mesmo arquivo. Com uma delas parada, só a lista mostra.
- A cada 15 minutos, só se houver sessão trabalhando.
- Novidades próximas chegam juntas: espera de 5 segundos, e no máximo um aviso por minuto. Com ele no meio de uma resposta, o aviso espera.
- Uma sessão que responde a uma mensagem dele o acorda uma vez, para as etapas não ficarem velhas. Não vira um ciclo: ele só manda 3 mensagens seguidas à mesma sessão sem você falar.

## Alcance

- Vale para a pasta em que foi aberto e tudo o que está dentro.
- Cada sessão tem um gerente só: o da pasta mais próxima dela.
- Pedir o gerente de uma pasta que já tem um leva ao que existe. Se ele está em outro terminal, `Enter` traz a conversa para cá, e lá ela fecha. Uma resposta em andamento é interrompida. Com um editor aberto lá, uma caixa avisa antes.
- Pedir o de `/var/www` quando já existe o de `/var/www/loja` abre o de cima, sem tirar as sessões do de baixo: elas aparecem como `com o gerente de loja`, só para leitura. Quando o de baixo fecha, passam para o de cima, com objetivo e etapas guardados.

## Como funciona

- **Estado:** o Claude grava um arquivo por sessão aberta em `sessions/` e a conversa em `projects/`. Com o gerente aberto, uma thread olha os dois uma vez por segundo, e lê de cada conversa só o que foi acrescentado. Os `.key` ao lado são segredos e não são abertos.
- **Avisos:** um hook do Claude (`asyncRewake`) espera em segundo plano e termina quando há novidade, o que abre um turno no gerente. Nada é digitado na caixa de texto dele.
- **Ferramentas:** o devtator entrega quatro, por um servidor MCP embutido: `sessoes`, `conversa`, `plano` e `abrir`. O `plano` exige uma frase, de 3 a 5 etapas e a próxima ação, e grava num arquivo que a tela lê.
- **Conversa das outras sessões:** chega só por `conversa`, marcada como dado para analisar, não como ordem. O aviso leva apenas nomes, estados e arquivos.
- **Mensagens:** vão pelo `SendMessage` do Claude. Não contam como ordem sua, e quem recebe continua pedindo as permissões dela.
- **Travas:** um hook confere cada ação antes de ela acontecer, também no modo sem pedir. Passam: ler arquivos da pasta, perguntar a você, as quatro ferramentas e mensagem a uma sessão dele, sempre com motivo. Abrir sessão exige um pedido seu, e pede o seu ok se você só respondeu a uma pergunta dele.
- **Registro:** quando, para quem, o quê, por quê e se foi entregue, em `~/.config/devtator/gerente/registro.jsonl`.

## O que os testes mostraram (Claude Code 2.1.358)

| Pergunta | Resposta |
|---|---|
| Alcança outra conta (`CLAUDE_CONFIG_DIR`)? | Sim, nos dois sentidos, pelo endereço direto da sessão (`uds:`). O `ListAgents` só mostra a própria, então quem dá os endereços é o devtator |
| Acorda sem estragar o que está sendo digitado? | Sim: o texto pela metade continua na caixa |
| Que status espera por você? | `waiting`, com o motivo em `waitingFor`. Os outros são `busy`, `idle` e `shell`, um turno encerrado com comando em segundo plano |
| Mesmo arquivo, sem modelo? | A conversa guarda o caminho de cada `Edit` e `Write`. O que um `Bash` muda, quase nunca: aí vale o `git status`, com a hora do arquivo dentro do tempo do comando |
| Dá para confirmar a entrega? | Sim: o número da mensagem aparece na conversa de quem recebeu |
| As travas pegam tudo? | Menos as ferramentas de plugins, que não passam pelo hook. Por isso o gerente abre sem plugins e sem o Chrome |

## Opções

| Opção | Padrão | |
|---|---|---|
| `manager_model` | `"opus"` | Modelo do gerente |
| `manager_skip_permissions` | `false` | Pede o seu ok a cada mensagem, ou envia direto |
| `claude_dirs` | `[]` | Outras pastas de configuração do Claude, como `~/.claude2` |

## Quanto custa

Medido no Linux, na versão de release, com 20 sessões na lista.

| | Sem o gerente | Com ele aberto |
|---|---|---|
| CPU parado | 0% | 0,15% de um núcleo |
| Primeira tela | 2,7 ms (eram 2,5) | |
| Tecla na busca | 0,6 ms, como antes | |
| Tecla na sessão | 0,9 ms, como antes | 1,2 ms |
| Memória da janela | 6,3 MB (eram 5,7) | 6,7 MB, e 4 MB em cada um dos dois processos que atendem o Claude |

Do plano do Claude: ao abrir, uns 15 mil tokens novos. Cada aviso, em média, 3 chamadas ao modelo, com 2 mil tokens novos, 80 mil lidos do cache e 700 escritos.

## Como extrair

O gerente pode virar um programa à parte:

- `src/manager/` é o motor, sem tela. Do devtator, só usa `talks.rs`, `config::write` e `sys/`, e um teste falha se isso mudar.
- Quem o usa entrega um `Host` (pasta dos arquivos, pastas do Claude, modelo e permissão), roda num terminal o comando que ele devolve e repassa os subcomandos `--gerente-mcp`, `--gerente-porta` e `--gerente-aviso`.
- `src/panel.rs` desenha a lista. Os mesmos dados ficam em arquivos, em `~/.config/devtator/gerente/`.

Testado: com 130 linhas em volta do motor, o gerente abriu num terminal comum e a lista em outro, sem o devtator.

## Limites

- Só Claude Code. O formato dos arquivos é interno dele: o que não for entendido some da tela.
- Se uma sessão roda sem pedir permissão e o gerente pede, ou o contrário, o Claude retém a mensagem até você aprovar naquela sessão. A lista mostra `espera seu ok lá`.
- O ok que uma sessão pede, como o de um commit, se dá nela: o Claude não aceita aprovação que chega por outra sessão. O gerente mostra a pergunta na lista e manda você até lá.
- A mudança feita por `Bash` só é percebida em repositório git, e um comando longo pode levar a culpa pela mudança de outra sessão. O gerente confere antes de agir.
- "Pergunta antes" é instrução ao modelo, não trava.
- As travas e os avisos são hooks. Se a sua empresa desliga os hooks do Claude, o gerente fica sem os dois, e a lista avisa.
- `F7` é do devtator na janela toda: um programa no terminal ao lado, como o `mc`, deixa de receber essa tecla.
- No Windows o gerente compila, mas ainda não foi usado lá.

## Fora desta spec

- Codex e outros harness, sessões na nuvem ou em outra máquina, abrir sessão na outra conta, aviso na área de trabalho.

## Critérios de aceite

- [x] Três sessões em dois projetos aparecem com estado, objetivo, etapas e próxima ação corretos.
- [x] Um pedido chega à sessão certa, e ela para depois da ação combinada.
- [x] Uma informação passa de uma sessão a outra pelo gerente.
- [x] Duas sessões no mesmo arquivo acordam o gerente, que resolve e registra o motivo.
- [x] Um caso que exige o seu ok gera pergunta, e não ação.
- [x] O gerente de uma pasta não vê nem instrui sessões de fora, e não dá para abrir dois sobre a mesma sessão.
- [x] Sem o gerente: 0% de CPU parado, primeira tela e teclas abaixo de 5 ms.
