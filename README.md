<p align="center">
  <img src="docs/img/logo.svg" alt="devtator" width="560">
</p>

<p align="center">
  Digite <code>dev</code>, escolha o projeto e comece a trabalhar com a sua IA de terminal,<br>
  com o git diff e um shell ao lado.
</p>

<p align="center">
  <a href="https://github.com/mateusgomst/devtator/releases/latest"><img src="https://img.shields.io/github/v/release/mateusgomst/devtator?label=vers%C3%A3o&color=61afef" alt="Versão"></a>
  <img src="https://img.shields.io/badge/linux-x86__64-98c379" alt="Linux x86_64">
  <img src="https://img.shields.io/badge/windows-x86__64-98c379" alt="Windows x86_64">
  <a href="LICENSE"><img src="https://img.shields.io/badge/licen%C3%A7a-MIT-8a8e96" alt="Licença MIT"></a>
</p>

![Sessão do devtator: o Claude Code à esquerda, o git diff e o terminal à direita](docs/img/sessao.png)

O devtator é um launcher de terminal para o **Claude Code**, o **Codex**, o **Kiro** ou qualquer outro comando, no **Linux** e no **Windows**. Ele nasceu da minha necessidade, e da de outros desenvolvedores, de trocar de projeto o dia todo sem `cd`, sem perder a conversa e sem abrir outra janela para ver o que mudou.

## Instalar

**Linux** (x86_64):

```sh
curl -fsSL https://raw.githubusercontent.com/mateusgomst/devtator/main/install.sh | sh
```

**Windows** 10 (1809 ou mais novo) e 11, no PowerShell:

```powershell
irm https://raw.githubusercontent.com/mateusgomst/devtator/main/install.ps1 | iex
```

Depois é só abrir com `dev`. Para atualizar, rode o mesmo comando.

<details>
<summary><b>Linux:</b> onde ele fica, instalar o <code>.deb</code> à mão e desinstalar</summary>

<br>

O script instala o `.deb` no Debian, no Ubuntu e derivados. Nas outras distros, põe o binário em `~/.local/bin`.

O link do `.deb` é sempre o da última versão:

```sh
curl -fLO https://github.com/mateusgomst/devtator/releases/latest/download/devtator_amd64.deb
sudo dpkg -i devtator_amd64.deb
```

Para desinstalar:

```sh
sudo dpkg -r devtator                      # Debian, Ubuntu e derivados
rm ~/.local/bin/devtator ~/.local/bin/dev  # outras distros
```

</details>

<details>
<summary><b>Windows:</b> onde ele fica, o que fazer se o <code>dev</code> não abrir e desinstalar</summary>

<br>

O script põe o programa em `%LOCALAPPDATA%\Programs\devtator` e essa pasta no PATH do seu usuário. Não pede administrador. Prefira abrir pelo Windows Terminal.

| O que acontece | O que fazer |
|---|---|
| `dev` não é reconhecido | Feche todos os terminais e abra um novo: os que já estavam abertos não enxergam o PATH novo. No VS Code, feche e abra o VS Code |
| Abre outro programa | Você já tinha um `dev`, e o instalador não mexe nele. Use `devtator` |
| `este terminal não é um console do Windows` | Acontece em alguns terminais do Git Bash. Use o Windows Terminal, ou `winpty devtator` |
| `não encontrado no PATH`, embaixo da busca | Falta instalar a IA, ou o comando dela é outro: mude em `F2` → `options` |

Para pôr a pasta no PATH à mão, aperte `Win+R` e abra `rundll32 sysdm.cpl,EditEnvironmentVariables`. Em `Path`, na lista de cima, acrescente `%USERPROFILE%\AppData\Local\Programs\devtator`.

Para desinstalar, tire essa linha do `Path` e apague a pasta:

```powershell
Remove-Item -Recurse "$env:LOCALAPPDATA\Programs\devtator"
```

</details>

## O que ele faz

- **Acha o projeto na hora.** Digite parte do nome: a busca olha até 3 níveis de pastas.
- **Continua de onde você parou.** As últimas conversas do Claude Code ficam no topo da lista.
- **Mostra o que a IA mudou.** O git diff fica ao lado, com o código colorido e o trecho exato em destaque.
- **Mostra quanto você já usou.** O contexto da conversa e os limites do plano do Claude Code, com o tempo que falta para zerar.
- **Tem um terminal junto.** O seu shell, já na pasta do projeto, sem sair da conversa. Divida quando precisar de mais de um.
- **Diz onde você está.** Cada projeto tem uma cor, a mesma em qualquer janela.
- **Veste a tela inteira.** O tema vale para a busca, o diff, o terminal e a IA. Escuro ou claro, sempre legível.
- **É leve.** Um binário só, de menos de 2 MB, feito em Rust.

## Telas

| Busca | Terminais divididos |
|---|---|
| ![Busca com as últimas conversas e a lista de projetos](docs/img/busca.png) | ![Terminais divididos ao lado do Claude, com o menu de copiar, colar, dividir, ampliar e fechar](docs/img/dividir.png) |

| Primeira vez: duas perguntas e está pronto | Menu |
|---|---|
| ![Primeira vez: onde ficam os projetos e com o que abrir](docs/img/primeira-vez.png) | ![Menu com options, help e quit](docs/img/menu.png) |

| Tema claro, aqui o `brasa` |
|---|
| ![A sessão no tema brasa, na versão clara](docs/img/claro.png) |

## Teclas

| Na busca | |
|---|---|
| Digitar | Filtra as pastas |
| `Enter` | Abre o projeto ou continua a conversa |
| `→` `←` | Entra na pasta e volta |
| `Esc` | Limpa a busca ou abre o menu |

| Dentro do projeto | |
|---|---|
| `F2` | Menu |
| `F3` | Git diff |
| `F4` | Terminal |
| `F5` | Troca o teclado entre a IA e o terminal |
| `Shift+F3` | Escolhe a pasta do diff |
| `Ctrl+C` no diff | Copia a seleção. Setas e `PgDn` rolam |
| `Ctrl+Backspace` | Apaga a palavra inteira, na IA e no terminal |

| No terminal | |
|---|---|
| Arrastar | Seleciona e copia ao soltar. Cole com `Ctrl+Shift+V` |
| Botão direito ou `F6` | Copiar, colar, dividir, ampliar e fechar |
| `Shift+F5` | Próximo terminal |

O mouse também funciona: clique nos botões, role o diff e arraste as divisões. Numa pasta sem git, o diff abre o repositório de dentro que mudou por último, e um clique no caminho escolhe outro: digite o começo do nome e `Tab` completa. Arrastar no terminal ou no código do diff seleciona e copia.

<details>
<summary>O que muda em cada sistema</summary>

<br>

- **Linux:** para copiar, o devtator usa o `xclip` (X11) ou o `wl-clipboard` (Wayland).
- **Windows:** copiar não precisa de nada. O terminal da sessão é o PowerShell, ou o Git Bash se você abriu o devtator por ele. Para usar outro, defina a variável `SHELL` (ex.: `cmd`).

</details>

## Configurar

Tudo muda em `F2` → `options` e é salvo na hora em `~/.config/devtator/config.toml`, um arquivo comentado que você também pode editar à mão. No Windows, escreva os caminhos com `/` (`C:/Users/voce`) e salve em UTF-8.

- **Permissão:** a IA pede permissão antes de agir. Em `options` você pode abrir sem pedir, por sua conta: assim ela muda arquivos e roda comandos sozinha.
- **Outro harness:** escreva o seu em `comando`. Se o caminho do programa tiver espaços, ponha entre aspas.
- **Temas:** são 6, cada um com versão escura e clara. A `luz` automática segue o fundo do seu terminal. O tema `terminal` usa as cores dele, inclusive com fundo transparente. Para criar o seu, copie um de [`themes/`](themes) para `~/.config/devtator/themes/` e mude as 10 cores.

## Compilar do código

Precisa do [Git](https://git-scm.com) e do [Rust](https://rustup.rs) estável. No Windows, o instalador do Rust oferece também as ferramentas de C++ da Microsoft, que são necessárias.

```sh
git clone https://github.com/mateusgomst/devtator
cd devtator
cargo run --release
```

## Contribuir

Achou um problema ou tem uma ideia? [Abra uma issue](https://github.com/mateusgomst/devtator/issues). Para mudar o código:

1. Combine a ideia numa issue. Funcionalidade nova começa por uma spec curta em [`docs/specs/`](docs/specs).
2. Rode `cargo test` antes de abrir o pull request. O GitHub repete os testes no Linux e no Windows.

A visão do projeto está em [`docs/visao.md`](docs/visao.md) e as telas em [`docs/ui.md`](docs/ui.md).

## Quem faz

<table>
  <tr>
    <td align="center" width="240">
      <a href="https://github.com/mateusgomst"><img src="https://github.com/mateusgomst.png?size=160" width="80" alt="Foto de Mateus Gomes"><br><b>Mateus Gomes</b></a><br>
      <sub>Criou o devtator e cuida dele</sub>
    </td>
    <td align="center" width="240">
      <a href="https://github.com/Ron1cBR"><img src="https://github.com/Ron1cBR.png?size=160" width="80" alt="Foto de Ronaldo"><br><b>Ronaldo</b></a><br>
      <sub>Trouxe o devtator para o <a href="https://github.com/mateusgomst/devtator/pull/2">Windows</a></sub>
    </td>
  </tr>
</table>

Obrigado a cada pessoa que ajuda. A próxima pode ser você: veja [como contribuir](#contribuir).

## Licença

[MIT](LICENSE)
