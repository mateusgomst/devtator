<p align="center">
  <img src="docs/img/logo.svg" alt="devtator" width="520">
</p>

<p align="center">
  <b>Troque de projeto na velocidade do terminal.</b><br>
  Um comando abre o projeto com a sua IA. O git diff, o shell e o editor ficam a uma tecla.<br>
  Mais produtividade, com tudo o que você precisa para desenvolver em um só lugar. Feito em Rust.
</p>

<p align="center">
  <a href="https://github.com/mateusgomst/devtator/releases/latest"><img src="https://img.shields.io/github/v/release/mateusgomst/devtator?label=vers%C3%A3o&color=61afef" alt="Versão"></a>
  <a href="https://github.com/mateusgomst/devtator/actions/workflows/testes.yml"><img src="https://img.shields.io/github/actions/workflow/status/mateusgomst/devtator/testes.yml?branch=main&label=testes" alt="Testes"></a>
  <img src="https://img.shields.io/badge/Linux%20%7C%20Windows-x86__64-8a8e96" alt="Linux e Windows, x86_64">
  <a href="LICENSE"><img src="https://img.shields.io/badge/licen%C3%A7a-MIT-8a8e96" alt="Licença MIT"></a>
</p>

<p align="center">
  <a href="#instalar">Instalar</a> ·
  <a href="#primeiros-passos">Primeiros passos</a> ·
  <a href="#recursos">Recursos</a> ·
  <a href="#teclas">Teclas</a> ·
  <a href="docs/guia.md">Guia completo</a>
</p>

<picture>
  <source media="(prefers-color-scheme: light)" srcset="docs/img/claro.png">
  <img src="docs/img/sessao.png" alt="Sessão do devtator: as abas em cima, o Claude Code à esquerda, o git diff e o terminal à direita">
</picture>

## Em resumo

- **Abra qualquer projeto em segundos:** digite `dev`, parte do nome e `Enter`.
- **Analise o que a IA mudou:** o git diff fica ao lado da conversa, com o trecho exato em destaque.
- **Edite sem sair dali:** `F8` troca a IA por um editor de texto, com as teclas do VS Code.
- **Trabalhe em vários projetos na mesma janela:** cada aba tem a sua IA, os seus terminais e o seu diff.
- **Saiba qual sessão espera por você:** o gerente acompanha todas as conversas do Claude Code e leva recados entre elas.
- **Sem peso:** um binário de menos de 3 MB, que abre em milissegundos e usa cerca de 7 MB de memória com 5 abas, fora a IA.

Funciona com o **Claude Code**, o **Codex**, o **Kiro** ou [qualquer outro comando de terminal](#com-qual-ia-funciona).

## Por que existe

Eu passo o dia no Claude Code, trocando de projeto, e só queria fazer isso rápido. O que testei vinha com telas e recursos demais. Então fiz o devtator só com o que uso todo dia: abrir o projeto, analisar o que a IA mudou e seguir trabalhando.

## Instalar

**Linux**

```sh
curl -fsSL https://raw.githubusercontent.com/mateusgomst/devtator/main/install.sh | sh
```

**Windows**, no PowerShell

```powershell
irm https://raw.githubusercontent.com/mateusgomst/devtator/main/install.ps1 | iex
```

No Linux, ele pergunta se você quer também o [editor de texto](#editor-de-texto). Abra com `dev`. Quando sai uma versão nova, a busca avisa e `F9` atualiza. O pacote `.deb`, como desinstalar e os problemas comuns estão no [guia](docs/guia.md#instalar).

## Primeiros passos

1. Rode `dev`. Na primeira vez, ele pergunta onde ficam os seus projetos e qual IA você usa.
2. Digite parte do nome do projeto e aperte `Enter`. A IA abre na pasta dele.
3. Peça uma mudança e aperte `F3` para ver o diff. `F4` abre um terminal ao lado.
4. Para mexer você mesmo no código, `F8` abre o editor no lugar da IA. De novo, ela volta.
5. Clique no `+`, em cima, para abrir outro projeto sem fechar este.

Da próxima vez, `dev` e `Enter` voltam para a sua última conversa do Claude Code. A IA pede permissão antes de agir, e isso [pode ser mudado](docs/guia.md#configurar).

## Recursos

### Busca e conversas recentes

Digite parte do nome e o projeto aparece, mesmo que esteja dentro de outras pastas. Em cima da lista ficam as 5 últimas conversas do Claude Code, com o nome, a pasta e há quanto tempo você mexeu nelas. Elas voltam mesmo depois de fechar a janela ou desligar a máquina.

![Busca com as últimas conversas e a lista de projetos](docs/img/busca.png)

### Git diff ao lado

`F3` mostra os arquivos que mudaram e, embaixo, o arquivo escolhido inteiro, com as mudanças no lugar delas.

- O código sai colorido em 13 linguagens, e o pedaço exato que mudou fica mais forte.
- O antigo e o novo podem ficar em sequência ou lado a lado.
- Se a pasta tem vários repositórios dentro, `Shift+F3` escolhe de qual ver o diff.

### Terminais divididos

`F4` abre o seu shell na pasta do projeto. Divida na vertical ou na horizontal, quantas vezes couber: um para o servidor, outro para os testes. Arrastar o mouse seleciona e copia. O botão direito, ou `F6`, abre o menu.

![Terminais divididos ao lado do Claude, com o menu do terminal aberto](docs/img/dividir.png)

### Abas

Cada sessão fica numa aba, na cor do projeto, e continua trabalhando quando você vai para outra. O `+` abre mais uma, e o `×` pergunta antes de fechar. [Mais sobre as abas](docs/guia.md#abas).

### Editor de texto

`F8` troca a IA por um editor completo, na mesma pasta e nas cores do tema, e volta sem fechar nenhum dos dois. Com o `F3`, você edita de um lado e vê o git diff do outro.

![Editor à esquerda, com as pastas e o arquivo aberto, e o git diff à direita](docs/img/editor.png)

- **Já vem pronto no Linux:** o instalador pergunta e cuida do Neovim, do LazyVim e dos ícones. No Windows, o Neovim é instalado à parte.
- **Teclas do VS Code:** o arquivo abre pronto para escrever. `Ctrl+S` salva, `Ctrl+P` busca um arquivo e `Ctrl+B` mostra as pastas.
- **Não mexe no seu Neovim:** se você já tem uma configuração, é ela que abre, com as suas teclas.

Vem desligado para quem não escolheu na instalação: ligue em `F2` → `options` → `editor`. [Mais sobre o editor](docs/guia.md#editor).

### Gerente de sessões

Com várias conversas do Claude Code abertas, é fácil perder de vista qual terminou e qual parou numa pergunta. O gerente é uma sessão a mais, que acompanha as outras: `F7` mostra o que cada uma faz, quantas etapas faltam e qual espera por você.

![Gerente: a conversa com ele à esquerda e as sessões abertas à direita, com estado, etapas e próxima ação](docs/img/gerente.png)

- **Peça a ele:** "peça para a loja parar depois dos testes" ou "avise a API que o contrato mudou".
- **Ele avisa** quando duas sessões mexem no mesmo arquivo e decide qual segue.
- **Ele não edita** os seus projetos nem encerra sessões, e é instruído a perguntar antes de mudar um objetivo ou mandar fazer commit.

Ele é uma sessão do Claude, então usa o seu plano. [Como ele funciona](docs/guia.md#gerente-de-sessões).

### Uso do Claude à vista

Embaixo da caixa de texto ficam o contexto da conversa e os limites de 5 horas e de 7 dias, com a hora em que cada um zera. A porcentagem fica amarela a partir de 75% e vermelha a partir de 90%.

### Temas

São seis: `devtator`, `brasa`, `floresta`, `oceano`, `meia-noite` e `terminal`, que usa as cores do seu. Os outros cinco têm versão escura e clara e pintam a tela inteira. Você também pode [criar o seu](docs/guia.md#configurar).

![Tema brasa na versão clara](docs/img/claro.png)

### Abrir direto

Um atalho, um script ou outro programa pode abrir o devtator já no projeto, sem passar pela busca:

```sh
devtator --abrir ~/projetos/loja --com 'codex --yolo'
```

## Com qual IA funciona

| | Claude Code | Codex, Kiro e outros comandos |
|---|:---:|:---:|
| Busca, abas, git diff, terminais, editor e temas | ✓ | ✓ |
| Conversas recentes | ✓ | |
| Uso do plano e do contexto | ✓ | |
| Gerente de sessões | ✓ | |

Para trocar, abra `F2` → `options` e mude o `comando`. O gerente ainda não foi testado no Windows.

## Teclas

| Tecla | O que faz |
|---|---|
| `Enter` | Abre o projeto ou continua a conversa |
| `F2` | Menu, com as opções e a ajuda |
| `F3` | Git diff |
| `F4` | Terminal |
| `F5` | Troca o teclado entre a esquerda (IA ou editor) e o terminal |
| `F6` | Divide, copia, cola, amplia e fecha o terminal |
| `F7` | Gerente de sessões |
| `F8` | Troca a IA pelo editor e volta |
| `Shift+F3` | Escolhe a pasta do diff |
| `Shift+F5` | Próximo terminal |

O mouse também funciona. A lista completa e as opções estão no [guia](docs/guia.md#teclas).

## Contribuir

Achou um problema ou tem uma ideia? [Abra uma issue](https://github.com/mateusgomst/devtator/issues). Para mudar o código, veja [como contribuir](docs/guia.md#contribuir).

## Contribuidores

<p align="center">O devtator fica melhor com a ajuda destas pessoas. Obrigado!</p>

<!-- contribuidores: gerado por scripts/contribuidores.sh -->
<p align="center">
  <a href="https://github.com/mateusgomst"><img src="docs/img/pessoas/mateusgomst.svg" width="132" alt="Mateus Gomes"></a>
  <a href="https://github.com/Ron1cBR"><img src="docs/img/pessoas/Ron1cBR.svg" width="132" alt="Ronaldo"></a>
  <a href="https://github.com/victornoleto"><img src="docs/img/pessoas/victornoleto.svg" width="132" alt="Victor Hugo Noleto Camargo"></a>
  <a href="https://github.com/huguerra1"><img src="docs/img/pessoas/huguerra1.svg" width="132" alt="Hugo Fonseca Mourão"></a>
  <a href="https://github.com/HENQ42"><img src="docs/img/pessoas/HENQ42.svg" width="132" alt="Henrique Macedo"></a>
  <a href="docs/guia.md#contribuir"><img src="docs/img/pessoas/_voce.svg" width="132" alt="Você? Veja como contribuir"></a>
</p>
<!-- fim -->

## Licença

[MIT](LICENSE)
