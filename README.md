<p align="center">
  <img src="docs/img/logo.svg" alt="devtator" width="520">
</p>

<p align="center">
  <b>Troque de projeto na velocidade do terminal.</b><br>
  Um comando abre o projeto com a sua IA. O git diff e o shell ficam a uma tecla.<br>
  Mais produtividade, com tudo o que você precisa para desenvolver em um só lugar. Feito em Rust.
</p>

<p align="center">
  <a href="https://github.com/mateusgomst/devtator/releases/latest"><img src="https://img.shields.io/github/v/release/mateusgomst/devtator?label=vers%C3%A3o&color=61afef" alt="Versão"></a>
  <a href="https://github.com/mateusgomst/devtator/actions/workflows/testes.yml"><img src="https://img.shields.io/github/actions/workflow/status/mateusgomst/devtator/testes.yml?branch=main&label=testes" alt="Testes"></a>
  <img src="https://img.shields.io/badge/Linux%20%7C%20Windows-x86__64-8a8e96" alt="Linux e Windows, x86_64">
  <a href="LICENSE"><img src="https://img.shields.io/badge/licen%C3%A7a-MIT-8a8e96" alt="Licença MIT"></a>
</p>

<picture>
  <source media="(prefers-color-scheme: light)" srcset="docs/img/claro.png">
  <img src="docs/img/sessao.png" alt="Sessão do devtator: as abas em cima, o Claude Code à esquerda, o git diff e o terminal à direita">
</picture>

Funciona com o **Claude Code**, o **Codex**, o **Kiro** ou qualquer outro comando de terminal.

## Por que existe

Eu passo o dia no Claude Code, trocando de projeto, e só queria fazer isso rápido. O que testei vinha com telas e recursos demais. Então fiz o devtator só com o que uso todo dia: abrir o projeto, ver o que a IA mudou e seguir trabalhando.

## Instalar

**Linux**

```sh
curl -fsSL https://raw.githubusercontent.com/mateusgomst/devtator/main/install.sh | sh
```

**Windows**, no PowerShell

```powershell
irm https://raw.githubusercontent.com/mateusgomst/devtator/main/install.ps1 | iex
```

Abra com `dev`. Para atualizar, rode o mesmo comando. O pacote `.deb`, como desinstalar e os problemas comuns estão no [guia](docs/guia.md#instalar).

## Recursos

- **Rápido e leve:** abre em milissegundos e usa cerca de 5 MB de memória, fora a IA. É um binário só, de menos de 3 MB.
- **Busca:** digite parte do nome e abra o projeto, mesmo que ele esteja dentro de outras pastas.
- **Abas:** várias sessões na mesma janela, cada uma com os seus terminais e o seu diff.
- **Conversas recentes:** volte para uma conversa do Claude Code com um `Enter`.
- **Git diff ao lado:** veja o que a IA mudou, com o código colorido e o trecho exato em destaque.
- **Terminais divididos:** o seu shell na pasta do projeto, quantos precisar.
- **Uso do Claude à vista:** o contexto da conversa e os limites do plano, com a hora em que zeram.
- **[Gerente de sessões](docs/guia.md#gerente-de-sessões):** com várias conversas do Claude Code abertas, veja o que cada uma faz, quanto falta e qual espera por você.
- **Temas:** seis, em versão escura e clara, que pintam a tela inteira.

| Busca | Terminais divididos |
|---|---|
| ![Busca com as últimas conversas e a lista de projetos](docs/img/busca.png) | ![Terminais divididos ao lado do Claude, com o menu do terminal aberto](docs/img/dividir.png) |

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
| `F8` | Troca a IA pelo editor (Neovim, com o seu LazyVim) e volta |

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
  <a href="docs/guia.md#contribuir"><img src="docs/img/pessoas/_voce.svg" width="132" alt="Você? Veja como contribuir"></a>
</p>
<!-- fim -->

## Licença

[MIT](LICENSE)
