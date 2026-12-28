# Spec 20: Instalar o editor

Status: implementada em 28/12/2026

## Objetivo

O `F8` funciona sem a pessoa instalar nada à mão. Antes, ela precisava de um Neovim mais novo que o do `apt`, do LazyVim e de uma fonte com ícones, e um download interrompido deixava o editor quebrado.

## A pergunta

```
Instalando o devtator
  ✓ devtator 0.10.0 instalado

Editor de texto integrado
  Edite os arquivos do projeto sem sair do devtator, com a tecla F8.
  Inclui o Neovim, o LazyVim e os ícones: cerca de 200 MB.
  Se você já usa o Neovim, a sua configuração não é alterada.

  Deseja instalar o editor? [S/n]

Instalando o editor
  ✓ Pacotes do sistema
  ✓ Neovim 0.13.0
  ⠹ Ícones  ███████░░░░░ 58%
```

- Cada etapa mostra o andamento: a barra do download, quantos plugins chegaram e quantas linguagens estão prontas. Ao terminar, vira uma linha com `✓`. Fora de um terminal, aparece só essa linha.
- A senha do `sudo` é pedida antes da etapa, com o motivo.

- O `install.sh` pergunta depois de instalar o devtator. Se o editor falha, o devtator continua instalado.
- A resposta vem de `/dev/tty`, porque num `curl | sh` a entrada é o próprio script. Sem terminal, não pergunta nem instala.
- `DEVTATOR_COM_EDITOR=1` ou `0` responde sem perguntar.
- Vale o que já foi escolhido: a opção `editor` do `config.toml` ou, sem ela, a resposta anterior, em `~/.config/devtator/editor`. Esse arquivo existe porque criar o `config.toml` pularia a tela de primeira vez.
- `install.sh --editor` instala só o editor.

## O que instala

| Peça | Onde | Se já existe |
|---|---|---|
| Neovim | `~/.local/share/devtator/nvim`, fora do PATH e sem `sudo` | Usa o da pessoa, se for 0.11.2 ou mais novo |
| LazyVim e plugins | `~/.config/devtator-nvim` e `~/.local/share/devtator-nvim` | Com `~/.config/nvim`, usa essa e não instala nada disto |
| Ícones | `~/.local/share/fonts/devtator` | Pula se alguma fonte já tem os símbolos |
| `git`, `gcc`, `ripgrep`, `xz`, `fontconfig` | `apt-get`, só os que faltam | Pula |

- A fonte só tem os símbolos. O terminal procura nela o que falta na da pessoa, que continua a mesma.
- As versões são fixas: Neovim, `tree-sitter` e fonte com o SHA-256 no script, e os plugins no `editor/lazy-lock.json`.
- Os arquivos de `editor/` vão dentro do programa (`--arquivos-do-editor`), e o `install.sh` também. O que se instala é sempre da versão do devtator que está ali. O script não oferece o editor a uma versão que não tem isso.
- As cores de código das linguagens do diff são compiladas na instalação. Sem compilador, ficam só as que vêm com o Neovim.
- A marca `~/.local/share/devtator-nvim/pronto` só existe com tudo no lugar. Sem ela, o devtator não usa a pasta, e a próxima instalação recomeça do zero.

## Como no VS Code

- Entrar num arquivo já deixa escrever: pelas pastas, pela busca ou com um clique. As pastas e as janelas de busca têm as teclas delas.
- `Ctrl+S`, `Ctrl+P`, `Ctrl+B`, `Ctrl+F`, `Ctrl+Z`, `Ctrl+Y`, `Ctrl+C`, `Ctrl+X`, `Ctrl+V`, `Ctrl+A`, `Ctrl+/`, `Shift` + setas e `Alt` + setas fazem o mesmo que lá. A lista está em `docs/guia.md`.
- `Ctrl+E` vai para as pastas e volta. Um clique numa pasta ou num arquivo abre.
- `Esc` continua levando aos comandos do Vim.
- Fica em `editor/init.lua`, então só vale no LazyVim do devtator. Quem tem a sua configuração não perde as suas teclas.
- `Ctrl+W` não fecha o arquivo: no Vim ele comanda as janelas, e alguns terminais usam para apagar a palavra.

## No devtator

- Opção `editor`, na seção harness, desligada por padrão.
- Desligado, o botão some e o `F8` vai para quem está com o teclado. Um editor já aberto continua até fechar.
- Se falta algo, o `F8` abre uma caixa que diz o quê. `Enter` instala num terminal novo ao lado, que depois vira um shell comum. `Esc` deixa para depois.

## Limites

- Só Linux x86_64. No Windows, a caixa diz o que instalar à mão, e o `install.ps1` não muda.
- Fora do Debian e derivados, o script diz quais pacotes faltam, e não instala.
- O Neovim oficial não roda no Alpine. Lá, vale o da distro.
- Um terminal que não procura símbolos em outras fontes, como o `xterm`, mostra quadrados.

## Critérios de aceite

- [x] Instala no Debian 12, no Ubuntu 22.04, no 24.04, no Fedora com os pacotes e num usuário sem `sudo`. No Fedora e no Alpine sem os pacotes, avisa e mantém o devtator.
- [x] Responder não, não ter terminal e rodar de novo fazem o esperado, e a pergunta não se repete.
- [x] Interrompida no meio, a próxima instalação termina certo.
- [x] `~/.config/nvim` fica igual, e um Neovim antigo no PATH não atrapalha.
- [x] Arquivo que não confere com o SHA-256 não é instalado.
- [x] O editor instalado abre com as pastas, os ícones e as cores de código.
- [x] Desligado, `F8` chega ao harness. Ligar vale na hora.
- [x] As teclas do VS Code funcionam no editor instalado, abrindo pelas pastas, pela busca e com o mouse.
- [ ] Os ícones aparecem num terminal sem Nerd Font, visto na tela.
