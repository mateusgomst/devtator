# Spec 09: Publicação

Status: implementada em 22/12/2026

## Objetivo

Qualquer pessoa instala a última versão com uma linha, e publicar uma versão nova não dá trabalho.

## Instalar

- `install.sh`, na raiz, baixa a última versão, confere o SHA-256 e instala. No Debian e derivados usa o `.deb`. Nas outras distros, ou sem `sudo`, põe o binário e o link `dev` em `~/.local/bin`.
- No fim, pergunta se a pessoa quer o editor. Ver `20-instalar-editor.md`.
- O `.deb` também tem um link fixo: `releases/latest/download/devtator_amd64.deb`. Por isso os nomes dos arquivos não levam a versão.
- O binário é estático (musl), então não depende da glibc de quem instala.
- Quem já instalou recebe o aviso da versão nova na busca, e `F9` roda o instalador. Ver `21-atualizar.md`.
- No Windows é o `install.ps1`. Ver `13-windows.md`.

## Publicar uma versão

1. Mudar `version` no `Cargo.toml` e rodar `cargo build`, que atualiza o `Cargo.lock`, e `scripts/telas.sh`, que refaz as imagens com a versão nova.
2. Commit e push na `main`.
3. `git tag -a v0.2.0 -m "O que mudou"` e `git push origin v0.2.0`.

O `.github/workflows/release.yml` roda os testes, gera os pacotes com `scripts/build-deb.sh`, e o `.zip` do Windows numa máquina Windows, e cria a versão no GitHub, com a mensagem da tag como texto. Se os testes falharem num dos dois, nada é publicado. Tag diferente do `Cargo.toml` é recusada.

A cada PR, o `.github/workflows/testes.yml` já roda os mesmos testes nos dois sistemas, e instala no Windows com o `install.ps1`.

### Atualizar o editor

As versões do Neovim, do `tree-sitter` e da fonte ficam no começo do `install.sh`, cada uma com o SHA-256, que o GitHub mostra na página de cada versão. As dos plugins, em `editor/lazy-lock.json`: atualize com `:Lazy update` no editor instalado pelo devtator e copie o `~/.config/devtator-nvim/lazy-lock.json` para lá. Quem já instalou recebe as novas ao rodar o `install.sh` de novo.

O `.deb` não entra no git: fica na página de versões, com as antigas junto.

## Permissão

Quem instala não conhece o devtator, então o harness abre pedindo permissão. A opção `permissão`, em options, troca para abrir sem pedir. Ela só muda o comando salvo em `harness`.

## README e guia

O README é a vitrine: um resumo no topo, como instalar, os primeiros passos, cada recurso explicado em poucas linhas, com qual IA funciona e as teclas principais. O resto fica em [`docs/guia.md`](../guia.md): problemas na instalação, desinstalar, todas as teclas, opções e como contribuir. Quem contribui ganha um cartão em "Contribuidores", com a foto e o nome: `scripts/contribuidores.sh <usuário>`.

`scripts/telas.sh` gera `docs/img/*.png` a partir da prévia, com o Firefox e a versão do `Cargo.toml`. Rode ao mudar a versão. São telas de exemplo, sem projeto real.

## Critérios de aceite

- [x] `install.sh` instala no Debian 12, no Ubuntu 22.04, no Fedora e no Alpine.
- [x] Rodar de novo atualiza. Arquivo que não confere com o SHA-256 não é instalado.
- [x] A tag `v0.1.0` publica a versão, e o link fixo baixa o `.deb`.

## Fora desta versão

ARM, macOS, repositório apt e README em inglês.
