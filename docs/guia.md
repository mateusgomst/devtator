# Guia do devtator

[Instalar](#instalar) · [Teclas](#teclas) · [Editor](#editor) · [Abas](#abas) · [Gerente de sessões](#gerente-de-sessões) · [Configurar](#configurar) · [Compilar do código](#compilar-do-código) · [Contribuir](#contribuir)

## Instalar

Os comandos de instalação estão no [README](../README.md#instalar).

Ao abrir, o devtator procura no GitHub se há versão nova. Se há, a busca avisa, e `F9` roda o instalador e sai: abra de novo com `dev`. Rodar o comando de instalação também atualiza. Até a 0.10.0 não há aviso, e só o comando atualiza.

### Linux

Precisa de um processador x86_64. O script instala o `.deb` no Debian, no Ubuntu e derivados. Nas outras distros, põe o binário em `~/.local/bin`.

Para instalar o `.deb` à mão, o link é sempre o da última versão:

```sh
curl -fLO https://github.com/mateusgomst/devtator/releases/latest/download/devtator_amd64.deb
sudo dpkg -i devtator_amd64.deb
```

Para copiar, o devtator usa o `xclip` (X11) ou o `wl-clipboard` (Wayland).

Para desinstalar:

```sh
sudo dpkg -r devtator                      # Debian, Ubuntu e derivados
rm ~/.local/bin/devtator ~/.local/bin/dev  # outras distros
```

E o editor, se você instalou. Nada disto é do seu Neovim:

```sh
rm -rf ~/.config/devtator-nvim ~/.local/share/devtator ~/.local/share/devtator-nvim \
    ~/.local/state/devtator-nvim ~/.cache/devtator-nvim ~/.local/share/fonts/devtator
```

### Windows

Precisa do Windows 10 (1809 ou mais novo) ou 11, x86_64. O script põe o programa em `%LOCALAPPDATA%\Programs\devtator` e essa pasta no PATH do seu usuário, sem pedir administrador. Prefira abrir pelo Windows Terminal.

O terminal da sessão é o PowerShell, ou o Git Bash se você abriu o devtator por ele. Para usar outro, defina a variável `SHELL` (ex.: `cmd`).

| Problema | Solução |
|---|---|
| `dev` não é reconhecido | Feche todos os terminais e abra um novo: os que já estavam abertos não enxergam o PATH novo. No VS Code, feche e abra o VS Code |
| `dev` abre outro programa | Você já tinha um `dev`, e o instalador não mexe nele. Use `devtator` |
| `este terminal não é um console do Windows` | Acontece em alguns terminais do Git Bash. Use o Windows Terminal, ou `winpty devtator` |
| `não encontrado no PATH`, embaixo da busca | Falta instalar a IA, ou o comando dela é outro: mude em `F2` → `options` |

Para pôr a pasta no PATH à mão, aperte `Win+R` e abra `rundll32 sysdm.cpl,EditEnvironmentVariables`. Em `Path`, na lista de cima, acrescente `%USERPROFILE%\AppData\Local\Programs\devtator`.

Para desinstalar, tire essa linha do `Path` e apague a pasta:

```powershell
Remove-Item -Recurse "$env:LOCALAPPDATA\Programs\devtator"
```

## Teclas

`F2` → `help` mostra as teclas dentro do devtator.

| Na busca | |
|---|---|
| Digitar | Filtra as pastas |
| `Enter` | Abre o projeto ou continua a conversa |
| `F7` | Abre o gerente da pasta mostrada |
| `F9` | Atualiza o devtator, quando há versão nova |
| `→` `←` | Entra na pasta e volta |
| `Esc` | Limpa a busca ou abre o menu |

| Dentro do projeto | |
|---|---|
| `F2` | Menu |
| `F3` | Git diff |
| `F4` | Terminal |
| `F5` | Troca o teclado entre a esquerda (IA ou editor) e o terminal |
| `F7` | Vai para o gerente e volta |
| `F8` | Troca a IA pelo editor e volta, sem fechar nenhum, se ele está ligado |
| `Shift+F3` | Escolhe a pasta do diff |
| `Ctrl+C` no diff | Copia a seleção. Setas e `PgDn` rolam |
| `Ctrl+Backspace` | Apaga a palavra inteira, na IA e no terminal |

| No terminal | |
|---|---|
| Arrastar | Seleciona e copia ao soltar. Cole com `Ctrl+Shift+V` |
| Botão direito ou `F6` | Copiar, colar, dividir, ampliar e fechar |
| `Shift+F5` | Próximo terminal |

| No gerente | |
|---|---|
| `F3` | Lista de sessões |
| `F5` | Leva o teclado para a lista. `↑` `↓` escolhe, `Enter` vai até a sessão se ela está nesta janela |
| `Shift+F3` | Mensagens que ele mandou, com o motivo |
| `F7` | Volta para o projeto |

Com o mouse, clique nos botões, role o diff e arraste as divisões. Arrastar no código do diff também seleciona.

Numa pasta sem git, o diff abre o repositório de dentro que mudou por último. Um clique no caminho escolhe outro: digite o começo do nome e `Tab` completa.

## Editor

`F8`, ou o botão `editor`, abre o Neovim no lugar da IA, na pasta do projeto e nas cores do tema. Os dois continuam abertos, e cada aba tem o seu.

**Instalar.** No Linux, o `install.sh` pergunta se você quer o editor. Se respondeu não, ligue em `F2` → `options` → `editor` e aperte `F8`: o devtator diz o que falta, e `Enter` instala. São uns 200 MB:

| | |
|---|---|
| Neovim | Em `~/.local/share/devtator`, fora do PATH. Se o seu é o 0.11.2 ou mais novo, usa ele |
| [LazyVim](https://www.lazyvim.org) | Em `~/.config/devtator-nvim`, com as pastas à vista ao abrir |
| Ícones | Uma fonte só com os símbolos. O terminal procura nela o que falta na sua, que continua a mesma. Feche e abra o terminal depois |
| `git`, `gcc`, `ripgrep` e `xz` | Pelo `apt`, só os que faltam. Em outras distros, o script diz quais são |

**Teclas.** Com o LazyVim do devtator, o arquivo já abre pronto para escrever, com as teclas do VS Code:

| | |
|---|---|
| `Ctrl+S` | Salva |
| `Ctrl+P` | Busca um arquivo pelo nome |
| `Ctrl+B` | Mostra e esconde as pastas |
| `Ctrl+E` | Vai para as pastas e volta ao arquivo. Com o mouse, um clique abre |
| `Ctrl+F` | Busca no arquivo |
| `Ctrl+Z` `Ctrl+Y` | Desfaz e refaz |
| `Ctrl+C` `Ctrl+X` `Ctrl+V` | Copia, recorta e cola. Sem seleção, a linha inteira |
| `Ctrl+A` | Seleciona tudo |
| `Shift` + setas | Seleciona |
| `Ctrl+/` | Comenta a linha |
| `Alt+↑` `Alt+↓` | Move a linha |

`Esc` leva aos comandos do Vim, como `:q`, que fecha o editor. Um clique ou `i` volta a escrever.

**Quem já usa o Neovim** continua com a sua configuração e as suas teclas: se existe `~/.config/nvim`, é ela que abre, e o LazyVim não é instalado. Para ter a sua própria, crie essa pasta. As mudanças feitas em `~/.config/devtator-nvim` se perdem ao atualizar.

**No Windows**, instale à mão, com `winget install Neovim.Neovim`, e ligue em `options`.

| Problema | Solução |
|---|---|
| Quadrados no lugar dos ícones | Feche todas as janelas do terminal e abra de novo. Se continuar, escolha uma Nerd Font nas opções dele |
| A instalação parou no meio | Aperte `F8` e instale de novo: ela recomeça sozinha |
| `o Neovim oficial não roda neste sistema` | Acontece no Alpine e em distros antigas. Instale o Neovim pela sua distro |

Num script, `DEVTATOR_COM_EDITOR=1` ou `0` responde à pergunta do `install.sh`.

## Abas

Cada sessão fica numa aba, em cima à esquerda, com a IA, os terminais e o diff dela. A que está à vista tem o fundo cheio, e as outras continuam trabalhando. O gerente, depois de aberto, é a primeira.

| Com o mouse | |
|---|---|
| `+` | Abre outra sessão: escolha uma pasta ou uma conversa. `Esc` desiste |
| Clique na aba | Vai até ela |
| `×` | Fecha a que está à vista, depois de perguntar |
| Botão direito na aba | Troca a cor do projeto |

A janela é uma só: se o terminal fechar, fecham todas. As conversas do Claude Code voltam pela lista `continuar` da busca, que mostra as 5 últimas. O que rodava nos terminais se perde.

## Gerente de sessões

![Gerente: a conversa com ele à esquerda e as sessões abertas à direita, com estado, etapas e próxima ação](img/gerente.png)

Com várias sessões do Claude Code abertas, o gerente é uma sessão a mais, que acompanha as outras. Abra pela linha `gerente` da busca ou com `F7`. A lista ao lado mostra o estado de cada uma, em qualquer terminal, com o objetivo, as etapas e a próxima ação. As que esperam por você ficam em cima.

- **Peça a ele:** "peça para a loja parar depois dos testes", "avise a API que o contrato mudou", "o que falta no painel?".
- **Sozinho,** ele lembra o objetivo de cada sessão, leva informação de uma a outra e decide quem segue quando duas mexem no mesmo arquivo.
- **Pergunta antes** de mudar um objetivo, descartar trabalho, mandar fazer commit ou push, ou gastar. Não edita os seus projetos nem encerra sessões.
- **Vale para a pasta** em que você abriu e tudo o que está dentro dela. Cada sessão tem um gerente só.

Ele usa o seu plano do Claude quando algo acontece nas sessões e, se alguma estiver trabalhando, a cada 15 minutos. Funciona só com o Claude Code (testado na versão 2.1.358).

## Configurar

Tudo muda em `F2` → `options` e é salvo na hora em `~/.config/devtator/config.toml`, um arquivo comentado que você também pode editar à mão. No Windows, escreva os caminhos com `/` (`C:/Users/voce`) e salve em UTF-8.

`Tab` pula de seção, `/` procura uma opção e `r` volta ela ao padrão. A miniatura ao lado mostra como fica.

- **Pastas ocultas:** não aparecem na lista nem na busca. Se precisar delas, ligue em `options`.
- **Permissão:** a IA pede permissão antes de agir. Em `options` você pode abrir sem pedir, por sua conta: assim ela muda arquivos e roda comandos sozinha.
- **Gerente:** o modelo dele (`opus`), se ele pede o seu ok a cada mensagem e outras pastas de configuração do Claude, para quem usa mais de uma conta. Se as suas sessões abrem sem pedir permissão, deixe o gerente igual: entre uma que pede e outra que não pede, o Claude segura a mensagem até você aprovar.
- **Outra IA:** escreva o comando dela em `comando`. Se o caminho do programa tiver espaços, ponha entre aspas.
- **Temas:** são 6. A `luz` automática segue o fundo do seu terminal. O tema `terminal` usa as cores dele, inclusive com fundo transparente. Para criar o seu, copie um de [`themes/`](../themes) para `~/.config/devtator/themes/` e mude as 10 cores.

### Abrir direto

Para um atalho, um script ou outro programa abrir o devtator sem passar pela busca:

```sh
devtator --abrir ~/projetos/loja --com 'codex --yolo'
```

Os dois argumentos andam juntos, e o comando segue as mesmas regras do `comando` das opções.

## Compilar do código

Precisa do [Git](https://git-scm.com) e do [Rust](https://rustup.rs) estável. No Windows, o instalador do Rust oferece também as ferramentas de C++ da Microsoft, que são necessárias.

```sh
git clone https://github.com/mateusgomst/devtator
cd devtator
cargo run --release
```

## Contribuir

1. Combine a ideia numa [issue](https://github.com/mateusgomst/devtator/issues). Funcionalidade nova começa por uma spec curta em [`docs/specs/`](specs).
2. Rode `cargo test` antes de abrir o pull request. O GitHub repete os testes no Linux e no Windows.
3. Ponha o seu cartão no README com `scripts/contribuidores.sh <seu usuário do GitHub>`. Ele precisa do [`gh`](https://cli.github.com) conectado. Se preferir, a gente põe.

A visão do projeto está em [`visao.md`](visao.md) e as telas em [`ui.md`](ui.md).
