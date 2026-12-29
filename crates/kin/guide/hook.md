# agents: connecting an AI coding tool, running commands from it
keys: command commands edit replace short nice background job bash agent agents hook claude live stream ai
`kin hook` reads the tool's JSON on input, checks the edited `.kin` file, prints nothing when it is fine and exits with 2 and the errors when it is not. For Claude Code, in `.claude/settings.json`:

{"hooks": {"PostToolUse": [{"matcher": "Write|Edit", "hooks": [{"type": "command", "command": "kin hook"}]}]}}

`kin do COMMAND` replaces bash and PowerShell: any command of cmd, PowerShell or Kinetica, or several lines with `kin do -`. Output is cleaned and at most 60 lines, the exit code is kept, and only an error is printed, never a help text.
After 100 seconds (`-t N` changes it) it returns and the command goes on as a bg:
kin bg npm run dev   start; gives 1    kin wait 1    wait for it; prints only what is new
kin out 1 error      lines with a word kin stop 1    end it and all that it started     kin bg

`kin edit FILE` with one function as input replaces that function (or adds it) and prints `OK` or errors: no need to send the whole file. `kin edit FILE drop NAME` removes it, `kin read FILE [NAME]` shows it. `kin short FILE -w` writes a program with the fewest tokens, `kin nice FILE` shows it to a person.

An agent that sees the model's output as it arrives can send it to `kin live --stream FILE`: errors come back while the text is still being written.
