# Guia do devtator

[Instalar](#instalar) · [Teclas](#teclas) · [Configurar](#configurar) · [Compilar do código](#compilar-do-código) · [Contribuir](#contribuir)

## Instalar

Os comandos de instalação estão no [README](../README.md#instalar). Rodar de novo atualiza.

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

Com o mouse, clique nos botões, role o diff e arraste as divisões. Arrastar no código do diff também seleciona.

Numa pasta sem git, o diff abre o repositório de dentro que mudou por último. Um clique no caminho escolhe outro: digite o começo do nome e `Tab` completa.

## Configurar

Tudo muda em `F2` → `options` e é salvo na hora em `~/.config/devtator/config.toml`, um arquivo comentado que você também pode editar à mão. No Windows, escreva os caminhos com `/` (`C:/Users/voce`) e salve em UTF-8.

`Tab` pula de seção, `/` procura uma opção e `r` volta ela ao padrão. A miniatura ao lado mostra como fica.

- **Pastas ocultas:** não aparecem na lista nem na busca. Se precisar delas, ligue em `options`.
- **Permissão:** a IA pede permissão antes de agir. Em `options` você pode abrir sem pedir, por sua conta: assim ela muda arquivos e roda comandos sozinha.
- **Outra IA:** escreva o comando dela em `comando`. Se o caminho do programa tiver espaços, ponha entre aspas.
- **Temas:** são 6. A `luz` automática segue o fundo do seu terminal. O tema `terminal` usa as cores dele, inclusive com fundo transparente. Para criar o seu, copie um de [`themes/`](../themes) para `~/.config/devtator/themes/` e mude as 10 cores.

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
