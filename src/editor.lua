-- O que o devtator pede ao Neovim que ele abre: as cores do tema e as pastas à vista.
-- Vale só nesta janela. Nada é gravado, e a configuração da pessoa continua como está.
local c = vim.json.decode(vim.env.DEVTATOR_THEME)
vim.env.DEVTATOR_THEME, vim.env.DEVTATOR_EDITOR = nil, nil

-- Pausar não faz sentido aqui: não há shell para voltar.
vim.keymap.set({ "n", "x" }, "<C-z>", "<Nop>")

local groups = {
  Normal = { fg = c.fg, bg = c.bg },
  NormalFloat = { fg = c.fg, bg = c.bg },
  FloatBorder = { fg = c.line, bg = c.bg },
  FloatTitle = { fg = c.accent, bg = c.bg, bold = true },
  WinSeparator = { fg = c.line },
  Title = { fg = c.accent, bold = true },
  Directory = { fg = c.fg, bold = true },
  LineNr = { fg = c.faint },
  CursorLineNr = { fg = c.accent, bold = true },
  CursorLine = { bg = c.select },
  ColorColumn = { bg = c.select },
  SignColumn = { fg = c.line },
  FoldColumn = { fg = c.line },
  Folded = { fg = c.muted, bg = c.select },
  EndOfBuffer = { fg = c.line },
  NonText = { fg = c.line },
  Whitespace = { fg = c.line },
  Conceal = { fg = c.muted },
  Visual = { bg = c.marked },
  MatchParen = { fg = c.accent, bg = c.line, bold = true },
  Search = { fg = c.paper, bg = c.usage_high },
  IncSearch = { fg = c.paper, bg = c.accent },
  CurSearch = { link = "IncSearch" },
  Substitute = { link = "IncSearch" },
  StatusLine = { fg = c.fg, bg = c.select },
  StatusLineNC = { fg = c.muted, bg = c.select },
  TabLine = { fg = c.muted, bg = c.bg },
  TabLineSel = { fg = c.accent, bg = c.select, bold = true },
  TabLineFill = { bg = c.bg },
  WinBar = { fg = c.fg },
  WinBarNC = { fg = c.muted },
  Pmenu = { fg = c.fg, bg = c.select },
  PmenuSel = { fg = c.accent, bg = c.line, bold = true },
  PmenuSbar = { bg = c.select },
  PmenuThumb = { bg = c.line },
  WildMenu = { link = "PmenuSel" },
  QuickFixLine = { bg = c.select, bold = true },
  ErrorMsg = { fg = c.removed },
  WarningMsg = { fg = c.usage_high },
  ModeMsg = { fg = c.fg },
  MoreMsg = { fg = c.accent },
  Question = { fg = c.accent },

  Comment = { fg = c.comment },
  SpecialComment = { link = "Comment" },
  ["@comment.documentation"] = { link = "Comment" },
  Constant = { fg = c.number },
  String = { fg = c.string },
  Character = { fg = c.string },
  Number = { fg = c.number },
  Boolean = { fg = c.keyword },
  Identifier = { fg = c.variable },
  Function = { fg = c["function"] },
  Statement = { fg = c.control },
  Keyword = { fg = c.keyword },
  Operator = { fg = c.fg },
  PreProc = { fg = c.control },
  Type = { fg = c.type },
  StorageClass = { fg = c.keyword },
  Structure = { fg = c.keyword },
  Special = { fg = c.keyword },
  Delimiter = { fg = c.fg },
  Underlined = { underline = true },
  Error = { fg = c.removed },
  Todo = { fg = c.usage_high, bold = true },
  ["@variable"] = { fg = c.variable },
  ["@variable.builtin"] = { fg = c.keyword },
  ["@property"] = { fg = c.variable },
  ["@constant"] = { fg = c.variable },
  ["@constant.builtin"] = { fg = c.keyword },
  ["@constructor"] = { fg = c.type },
  ["@module"] = { fg = c.type },
  ["@type.builtin"] = { fg = c.type },
  ["@function.builtin"] = { fg = c["function"] },
  ["@keyword.conditional"] = { fg = c.control },
  ["@keyword.repeat"] = { fg = c.control },
  ["@keyword.return"] = { fg = c.control },
  ["@keyword.import"] = { fg = c.control },
  ["@keyword.exception"] = { fg = c.control },
  ["@punctuation"] = { fg = c.fg },
  ["@tag"] = { fg = c.keyword },
  ["@tag.attribute"] = { fg = c.variable },

  Added = { fg = c.added },
  Changed = { fg = c.usage_high },
  Removed = { fg = c.removed },
  DiffAdd = { bg = c.added_line },
  DiffChange = { bg = c.select },
  DiffDelete = { bg = c.removed_line },
  DiffText = { bg = c.added_text },
  DiagnosticError = { fg = c.removed },
  DiagnosticWarn = { fg = c.usage_high },
  DiagnosticInfo = { fg = c.keyword },
  DiagnosticHint = { fg = c.muted },
  DiagnosticOk = { fg = c.added },
  DiagnosticUnderlineError = { undercurl = true, sp = c.removed },
  DiagnosticUnderlineWarn = { undercurl = true, sp = c.usage_high },
  DiagnosticUnderlineInfo = { undercurl = true, sp = c.keyword },
  DiagnosticUnderlineHint = { undercurl = true, sp = c.muted },

  SnacksDashboardHeader = { fg = c.accent },
  SnacksDashboardIcon = { fg = c.keyword },
  SnacksDashboardDesc = { fg = c.fg },
  SnacksDashboardKey = { fg = c.usage_high, bold = true },
  SnacksDashboardFooter = { fg = c.muted },
  SnacksDashboardSpecial = { fg = c.muted },
  SnacksPickerTree = { fg = c.line },
  SnacksPickerDirectory = { fg = c.fg, bold = true },
  SnacksPickerGitStatusModified = { fg = c.usage_high },
  SnacksPickerGitStatusUntracked = { fg = c.added },
  SnacksPickerListCursorLine = { bg = c.line },
  SnacksIndent = { fg = c.select },
  SnacksIndentScope = { fg = c.line },
  MiniIconsAzure = { fg = c.keyword },
  MiniIconsBlue = { fg = c.keyword },
  MiniIconsCyan = { fg = c.type },
  MiniIconsGreen = { fg = c.added },
  MiniIconsGrey = { fg = c.muted },
  MiniIconsOrange = { fg = c.string },
  MiniIconsPurple = { fg = c.control },
  MiniIconsRed = { fg = c.removed },
  MiniIconsYellow = { fg = c.usage_high },
}

local function paint()
  vim.o.termguicolors = true
  vim.cmd("highlight clear")
  vim.g.colors_name = "devtator"
  for name, look in pairs(groups) do
    vim.api.nvim_set_hl(0, name, look)
  end
end

-- A barra de baixo do LazyVim tem cores próprias.
local function paint_bar()
  local ok, bar = pcall(require, "lualine")
  if not ok then
    return
  end
  local function mode(color)
    return {
      a = { fg = c.paper, bg = color, gui = "bold" },
      b = { fg = c.muted, bg = c.select },
      c = { fg = c.fg, bg = c.select },
    }
  end
  local config = bar.get_config()
  config.options.theme = {
    normal = mode(c.accent),
    insert = mode(c.added),
    visual = mode(c.control),
    replace = mode(c.removed),
    command = mode(c.usage_high),
    inactive = mode(c.muted),
  }
  bar.setup(config)
end

-- Em espaço apertado, com o diff ou o terminal ao lado, sobra mais para o código.
local function folders_width()
  return vim.o.columns >= 100 and 40 or math.max(20, math.min(30, math.floor(vim.o.columns / 2)))
end

local function fit_folders()
  for _, picker in ipairs(Snacks.picker.get({ source = "explorer" })) do
    vim.api.nvim_win_set_width(picker.layout.root.win, folders_width())
  end
end

-- `:q` na última janela de código fecha o editor. Sem isto, as pastas ficariam sozinhas na tela.
local function close_folders()
  local current = vim.api.nvim_get_current_win()
  local function is_code(win)
    local kind = vim.bo[vim.api.nvim_win_get_buf(win)].filetype
    return vim.api.nvim_win_get_config(win).relative == "" and not kind:find("^snacks_")
  end
  if #vim.api.nvim_list_tabpages() > 1 or not is_code(current) then
    return
  end
  for _, win in ipairs(vim.api.nvim_tabpage_list_wins(0)) do
    if win ~= current and is_code(win) then
      return
    end
  end
  for _, picker in ipairs(Snacks.picker.get({ source = "explorer" })) do
    vim.api.nvim_win_close(picker.layout.root.win, true)
  end
end

-- As pastas, pelo explorer do LazyVim. Outro explorer abre pelo atalho dele.
local function open_folders()
  local snacks = rawget(_G, "Snacks")
  if snacks and vim.tbl_get(snacks, "config", "explorer", "enabled") then
    local width = folders_width()
    snacks.explorer({ layout = { layout = { width = width, min_width = width } } })
    vim.api.nvim_create_autocmd("VimResized", {
      callback = function()
        vim.schedule(function()
          pcall(fit_folders)
        end)
      end,
    })
    vim.api.nvim_create_autocmd("QuitPre", {
      callback = function()
        pcall(close_folders)
      end,
    })
  else
    local keys = (vim.g.mapleader or "\\") .. "E"
    if vim.fn.maparg(keys, "n") ~= "" then
      vim.api.nvim_feedkeys(keys, "m", false)
    end
  end
end

vim.api.nvim_create_autocmd("VimEnter", {
  once = true,
  callback = function()
    vim.o.background = c.light and "light" or "dark"
    paint()
    -- os plugins refazem as cores que ligam nas de cima
    vim.api.nvim_exec_autocmds("ColorScheme", { pattern = "devtator", modeline = false })
  end,
})
vim.api.nvim_create_autocmd("User", {
  pattern = "VeryLazy",
  once = true,
  callback = function()
    vim.schedule(function()
      pcall(paint_bar)
      pcall(open_folders)
    end)
  end,
})
