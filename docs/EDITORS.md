# Kinetica in your editor
`kin lsp` speaks the Language Server Protocol over standard input and output. It gives errors while you write, repairs, hints, help over a word, the place where something is defined, a list of what is in the file, and formatting. Nothing has to be installed besides `kin.exe`.

**VS Code**: take `kinetica.vsix` from a [release](https://github.com/DevP10TR/kinetica/releases).

**Neovim** 0.11 or later, in `init.lua`:
```lua
vim.filetype.add({ extension = { kin = "kinetica", kinx = "kinetica" } })
vim.lsp.config("kinetica", { cmd = { "kin", "lsp" }, filetypes = { "kinetica" } })
vim.lsp.enable("kinetica")
```

**Helix**, in `languages.toml`:
```toml
[language-server.kinetica]
command = "kin"
args = ["lsp"]

[[language]]
name = "kinetica"
scope = "source.kinetica"
file-types = ["kin", "kinx"]
language-servers = ["kinetica"]
```

**Sublime Text** with the package LSP, in its settings:
```json
{ "clients": { "kinetica": { "enabled": true, "command": ["kin", "lsp"], "selector": "source.kinetica" } } }
```

**Any other editor**: the command is `kin lsp`, the files are `*.kin` and `*.kinx`. The debugger is `kin debug-server` (Debug Adapter Protocol).

These settings follow the manuals of the editors. If one does not work in your version, tell us in an issue.
