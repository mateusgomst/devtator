<p align="center">
  <img src="docs/img/logo.svg" alt="devtator" width="520">
</p>

<p align="center">
  <b>Seus projetos e a sua IA de terminal, na mesma janela.</b><br>
  Digite <code>dev</code>, escolha o projeto e comece, com o git diff e um shell ao lado.
</p>

<p align="center">
  <a href="https://github.com/mateusgomst/devtator/releases/latest"><img src="https://img.shields.io/github/v/release/mateusgomst/devtator?label=vers%C3%A3o&color=61afef" alt="Versão"></a>
  <a href="https://github.com/mateusgomst/devtator/actions/workflows/testes.yml"><img src="https://img.shields.io/github/actions/workflow/status/mateusgomst/devtator/testes.yml?branch=main&label=testes" alt="Testes"></a>
  <img src="https://img.shields.io/badge/Linux%20%7C%20Windows-x86__64-8a8e96" alt="Linux e Windows, x86_64">
  <a href="LICENSE"><img src="https://img.shields.io/badge/licen%C3%A7a-MIT-8a8e96" alt="Licença MIT"></a>
</p>

<picture>
  <source media="(prefers-color-scheme: light)" srcset="docs/img/claro.png">
  <img src="docs/img/sessao.png" alt="Sessão do devtator: o Claude Code à esquerda, o git diff e o terminal à direita">
</picture>

Funciona com o **Claude Code**, o **Codex**, o **Kiro** ou qualquer outro comando de terminal.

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

- **Busca:** digite parte do nome e abra o projeto, mesmo que ele esteja dentro de outras pastas.
- **Conversas recentes:** volte para uma conversa do Claude Code com um `Enter`.
- **Git diff ao lado:** veja o que a IA mudou, com o código colorido e o trecho exato em destaque.
- **Terminais divididos:** o seu shell na pasta do projeto, quantos precisar.
- **Uso do Claude à vista:** o contexto da conversa e os limites do plano, com a hora em que zeram.
- **Temas:** seis, em versão escura e clara, que pintam a tela inteira.
- **Leve:** um binário de menos de 2 MB, feito em Rust.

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
| `F5` | Troca o teclado entre a IA e o terminal |
| `F6` | Divide, copia, cola, amplia e fecha o terminal |

O mouse também funciona. A lista completa e as opções estão no [guia](docs/guia.md#teclas).

## Contribuir

Achou um problema ou tem uma ideia? [Abra uma issue](https://github.com/mateusgomst/devtator/issues). Para mudar o código, veja [como contribuir](docs/guia.md#contribuir).

## Contribuidores

<!-- Pessoa nova: mais uma linha igual, com o usuário do GitHub e o nome. Até 6 por <p>. -->
<p>
  <a href="https://github.com/mateusgomst"><img src="https://github.com/mateusgomst.png?size=64" width="28" height="28" align="center" alt="">&nbsp;Mateus Gomes</a>&emsp;
  <a href="https://github.com/Ron1cBR"><img src="https://github.com/Ron1cBR.png?size=64" width="28" height="28" align="center" alt="">&nbsp;Ronaldo</a>&emsp;
</p>

## Licença

[MIT](LICENSE)
