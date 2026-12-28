-- Roda sem tela, no install.sh: põe os plugins nas versões do lazy-lock.json e compila as cores de código.
-- Sai com erro se faltar algo, para a instalação não ser dada como pronta.
local function run()
  require("lazy").restore({ wait = true, show = false })
  for name, plugin in pairs(require("lazy.core.config").plugins) do
    assert(vim.uv.fs_stat(plugin.dir .. "/.git/HEAD"), "faltou o plugin " .. name)
  end
  require("lazy").load({ plugins = { "nvim-treesitter" } })
  local langs = LazyVim.opts("nvim-treesitter").ensure_installed
  local ts = require("nvim-treesitter")
  ts.install(langs):wait(600000)
  local have = {}
  for _, lang in ipairs(ts.get_installed("parsers")) do
    have[lang] = true
  end
  local missing = vim.tbl_filter(function(lang)
    return not have[lang]
  end, langs)
  -- o autocompletar baixa a parte compilada ao carregar. Sem ela, ele funciona, só mais devagar
  require("lazy").load({ plugins = { "blink.cmp" } })
  vim.wait(60000, function()
    return vim.uv.fs_stat(vim.fn.stdpath("data") .. "/lazy/blink.cmp/target/release/version") ~= nil
  end, 200)
  assert(#missing == 0, "faltaram as cores de: " .. table.concat(missing, ", "))
end

local ok, err = xpcall(run, debug.traceback)
if not ok then
  io.stderr:write("\n" .. err .. "\n")
end
vim.cmd(ok and "qa!" or "cq")
