
## Download

- `kinetica-…-windows-x64.zip`: `kin.exe` with the examples and the licenses. Unpack it and open `kin.exe`.
- `kin.exe`: only the program.
- `kinetica.vsix`: the extension for VS Code (Extensions, `...`, "Install from VSIX").

This is a **demo** for Windows x86-64, not a finished language. Windows does not know the author, so it may warn at the first start. They are built by [GitHub Actions](https://github.com/DevP10TR/Kinetica/actions) from the source of this tag; `SHA256SUMS.txt` holds their sums (`certutil -hashfile kin.exe SHA256`), `SHA256SUMS.sig` the signature of the author, which `kin update` checks.
