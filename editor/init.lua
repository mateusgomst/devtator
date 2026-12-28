-- O LazyVim que o devtator instala para o F8. Fica separado do seu Neovim (NVIM_APPNAME=devtator-nvim).
-- Atualizar o devtator refaz este arquivo: para ter a sua configuração, crie ~/.config/nvim, que o devtator usa
-- no lugar desta.
vim.opt.rtp:prepend(vim.fn.stdpath("data") .. "/lazy/lazy.nvim")

require("lazy").setup({
  spec = {
    { "LazyVim/LazyVim", import = "lazyvim.plugins", opts = { news = { lazyvim = false, neovim = false } } },
    {
      "nvim-treesitter/nvim-treesitter",
      opts = function(_, opts)
        -- as linguagens que o diff do devtator já pinta
        vim.list_extend(opts.ensure_installed, { "css", "dart", "go", "php", "rust", "scss", "vue" })
        -- sem compilador ficam só as que vêm com o Neovim, e sem um erro a cada abertura
        if vim.fn.executable("cc") == 0 then
          opts.ensure_installed = {}
        end
      end,
    },
    -- nada baixa sozinho enquanto a pessoa edita. O que ela quiser, instala pelo :Mason
    {
      "mason-org/mason.nvim",
      opts = function(_, opts)
        opts.ensure_installed = {}
      end,
    },
    { "neovim/nvim-lspconfig", opts = { servers = { lua_ls = { enabled = false } } } },
    -- estes usariam as teclas do VS Code, que estão no fim deste arquivo, para outras coisas
    { "folke/noice.nvim", keys = { { "<c-f>", false, mode = { "i", "n", "s" } }, { "<c-b>", false, mode = { "i", "n", "s" } } } },
    { "saghen/blink.cmp", opts = { keymap = { ["<C-p>"] = false, ["<C-b>"] = false, ["<C-f>"] = false, ["<C-y>"] = false } } },
    {
      "folke/snacks.nvim",
      opts = {
        picker = {
          sources = {
            explorer = {
              win = {
                list = {
                  keys = {
                    ["<c-b>"] = "close",
                    ["<c-p>"] = function()
                      LazyVim.pick("files")()
                    end,
                  },
                },
              },
            },
          },
        },
      },
    },
  },
  defaults = { lazy = false, version = false },
  install = { colorscheme = { "habamax" } },
  checker = { enabled = false },
  change_detection = { notify = false },
  performance = { rtp = { disabled_plugins = { "gzip", "tarPlugin", "tohtml", "tutor", "zipPlugin" } } },
})

-- ---- como no VS Code ----
-- O arquivo já abre pronto para escrever, com as teclas de lá. `Esc` continua levando aos comandos do Vim.

-- Shift+setas seleciona, e escrever por cima troca o que está selecionado
vim.opt.keymodel = { "startsel", "stopsel" }
vim.opt.selectmode = { "mouse", "key" }
vim.opt.relativenumber = false

local function write_mode()
  vim.schedule(function()
    -- só em arquivos: as pastas, a tela inicial e as janelas de aviso têm as teclas delas
    if vim.bo.buftype == "" and vim.bo.modifiable and vim.api.nvim_get_mode().mode == "n" then
      vim.cmd.startinsert()
    end
  end)
end

local function vscode_keys()
  local map = function(modes, keys, action, desc)
    vim.keymap.set(modes, keys, action, { desc = desc, silent = true })
  end
  map({ "n", "i", "x", "s" }, "<C-s>", "<cmd>w<cr>", "Salvar")
  -- a lista do autocompletar ficaria por cima, e o Enter seria dela
  local open = function(action)
    return function()
      require("blink.cmp").hide()
      vim.schedule(action)
    end
  end
  map({ "n", "i", "x", "s" }, "<C-p>", open(LazyVim.pick("files")), "Buscar arquivo")
  map({ "n", "i", "x", "s" }, "<C-b>", open(function()
    Snacks.explorer()
  end), "Mostrar ou esconder as pastas")
  map({ "n", "i", "x", "s" }, "<C-f>", open(function()
    Snacks.picker.lines()
  end), "Buscar no arquivo")
  map({ "n", "i" }, "<C-z>", "<cmd>undo<cr>", "Desfazer")
  map({ "x", "s" }, "<C-z>", "<esc><cmd>undo<cr>", "Desfazer")
  map({ "n", "i" }, "<C-y>", "<cmd>redo<cr>", "Refazer")
  map({ "n", "i" }, "<C-a>", "<esc>gg0vG$<C-g>", "Selecionar tudo")
  -- sem seleção, vale para a linha inteira
  map("x", "<C-c>", '"+ygv<C-g>', "Copiar")
  map("s", "<C-c>", '<C-g>"+ygv<C-g>', "Copiar")
  map({ "n", "i" }, "<C-c>", "<cmd>yank +<cr>", "Copiar a linha")
  map("x", "<C-x>", '"+c', "Recortar")
  map("s", "<C-x>", '<C-g>"+c', "Recortar")
  map({ "n", "i" }, "<C-x>", "<cmd>delete +<cr>", "Recortar a linha")
  map("i", "<C-v>", "<C-r><C-o>+", "Colar")
  map("n", "<C-v>", '"+gP', "Colar")
  map("x", "<C-v>", '"_c<C-r><C-o>+', "Colar")
  map("s", "<C-v>", '<C-g>"_c<C-r><C-o>+', "Colar")
  map("i", "<C-h>", "<C-w>", "Apagar a palavra") -- é o que o terminal manda no Ctrl+Backspace
  -- o terminal manda Ctrl+/ de um jeito ou de outro
  for _, keys in ipairs({ "<C-/>", "<C-_>" }) do
    vim.keymap.set("n", keys, "gcc", { remap = true, desc = "Comentar" })
    vim.keymap.set("i", keys, "<C-o>gcc", { remap = true, desc = "Comentar" })
    vim.keymap.set("x", keys, "gc", { remap = true, desc = "Comentar" })
    vim.keymap.set("s", keys, "<C-g>gc", { remap = true, desc = "Comentar" })
  end
  for key, to in pairs({ Down = "+1", Up = "-2" }) do
    map({ "n", "i" }, "<A-" .. key .. ">", "<cmd>silent! move " .. to .. "<cr>", "Mover a linha")
  end
  vim.keymap.set("n", "<LeftRelease>", function()
    write_mode()
    return "<LeftRelease>"
  end, { expr = true, desc = "Escrever onde clicou" })
end

-- depois do LazyVim, que põe as teclas dele nesta mesma hora
vim.api.nvim_create_autocmd("User", { pattern = "VeryLazy", once = true, callback = vscode_keys })
vim.api.nvim_create_autocmd("BufEnter", { callback = write_mode })
