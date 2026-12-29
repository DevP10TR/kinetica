# cli: options of a program: --port 80, --web, --help
keys: cli option options arguments argument argparse flags parameters command line help opcje argumenty parametry komenda
```kin
start
 cli.about("Shows a folder as a page")
 port=parse_int(cli.option("port p","8787","port of the page"))??8787
 web=cli.on("web","open the browser")
 files=cli.rest() # all that is left; call it last
 say port,web,files
```
`kin run main.kin --port 80 --web notes` prints `80 true ["notes"]`. Also `--port=80` and `-p 80`.
cli.option(names, value, help) -> text   the value when it is not given; several names with spaces between
cli.on(names, help) -> flag
cli.rest() -> [text]   answers `--help`, and stops with exit code 2 at an option that you did not name; `--` ends the options
Your own command in the Kinetica terminal: `link NAME = main.kin`, then `NAME --port 80`. `links` shows them, `unlink NAME` removes one. PATH of Windows stays as it is.
