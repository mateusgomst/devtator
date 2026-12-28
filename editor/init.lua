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
  },
  defaults = { lazy = false, version = false },
  install = { colorscheme = { "habamax" } },
  checker = { enabled = false },
  change_detection = { notify = false },
  performance = { rtp = { disabled_plugins = { "gzip", "tarPlugin", "tohtml", "tutor", "zipPlugin" } } },
})
