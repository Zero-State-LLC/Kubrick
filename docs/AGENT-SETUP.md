# Run Kubrick from a film project

Use Python 3.10 or newer in an environment with the base requirements installed.
The following command works in PowerShell, Bash and zsh. Run it from the candidate
checkout. Set the project to the folder you want the coding agent to open.

```sh
python -m pip install -r requirements.txt
python tools/first_film.py --project "My Film" --host codex
```

Open the printed `review/index.html`. The first shot establishes who holds the
cracked badge. The crossing needs a new board because a second badge makes
ownership ambiguous. The final take calls for a local repair at 2.00 to 3.75
seconds. Its take observations are controlled fixtures. Adding `--otio` also
writes an editorial timeline when OpenTimelineIO is installed. Keep the
`media` directory alongside the HTML, JSON and optional timeline when moving it.

## Choose your client

Substitute the profile below for `codex` in the first-run command. Open the
project in the named client and load its project skills. Ask: “Use Kubrick to
compile the authority-transfer brief in the new scene directory. Create a new
output directory, open its review, and identify the shot that needs a new board.”
Check for the new compile receipt, three shot IDs and the review. A profile's
presence proves its files were installed. Record the installed client version,
OS and result of an actual invocation before claiming client support.

| Client surface | Profile | Discovery or invocation |
|---|---|---|
| OpenAI Codex | `codex` | Open the film project and select the Kubrick skill. [Skills](https://developers.openai.com/codex/skills/) |
| Claude Code | `claude` | Load the project skill or configure the local MCP command printed by doctor. [Skills](https://code.claude.com/docs/en/skills) |
| GitHub Copilot in VS Code or CLI | `copilot` | Use the project skill. Qualify the editor and terminal separately. [VS Code](https://code.visualstudio.com/docs/agents/reference/agent-skills-reference) and [Copilot CLI](https://docs.github.com/en/copilot/how-tos/copilot-cli/customize-copilot/add-skills) |
| Cursor / Agents Window | `cursor` | Load the editor's project skills and select Kubrick. [Discovery](https://docs.grok.com/build/agents-window/skills) |
| Gemini CLI | `gemini` | Open the trusted project, check `/skills list`, then activate Kubrick. [Skills](https://geminicli.com/docs/cli/skills/) |
| Hermes | `hermes` | Use a Git workspace trusted by Hermes. Run `hermes skills trust` for that workspace and check its skill list. The existing native installer supports an isolated Hermes home. [Hermes discovery](https://hermesagent.com/docs/user-guide/features/skills#project-local-skills) |
| Grok coding terminal | `grok` | Load the terminal-specific project skill. Record terminal and editor separately. [Terminal and editor paths](https://docs.grok.com/build/agents-window/skills) |
| Windsurf / Devin Local | `windsurf` | Load the project skill. Check discovery in the installed version. [Local customization](https://docs.devin.ai/desktop/devin-local/customizations) |
| Cline | `cline` | Enable the workspace skill in the Skills panel or configure local stdio. [Skills](https://docs.cline.bot/customization/skills) |
| OpenCode | `opencode` | Open the film project and request its Kubrick skill. [Skills](https://opencode.ai/docs/skills/) |
| JetBrains Junie | `junie` | Select Kubrick from the project's skill list. [Skills](https://junie.jetbrains.com/docs/agent-skills.html) |
| Kiro | `kiro` | Open the workspace and inspect its skills. Check CLI and IDE separately. [Skills](https://kiro.dev/docs/cli/skills/) |
| Aider | `aider` | Read the generated guide with `aider --read .kubrick/AIDER.md` and use its installed CLI command. [Read-only instructions](https://aider.chat/docs/usage/conventions.html) |
| OpenClaw | Separate edition | Follow the permanent branch’s installation, external state and overlay workflow. Verify the feature set at that branch's revision. [OpenClaw instructions](OPENCLAW.md) |

## Existing projects and editors

To attach Kubrick to an existing film project without creating the sample, run
the installer directly. Preview first to see the destinations. Doctor prints
the selected interpreter, project, installed payload and stdio argument vector.
Pass each MCP argument separately in the client configuration.

```sh
python scripts/install_host.py preview --project "My Film" --host claude
python scripts/install_host.py install --project "My Film" --host claude
python scripts/install_host.py doctor --project "My Film"
python scripts/install_host.py update --project "My Film" --host codex
python scripts/install_host.py rollback --project "My Film"
python scripts/install_host.py uninstall --project "My Film"
```

Each project has one managed discovery profile. The update above switches
from Claude to Codex. Rollback restores the previous profile after a change.
A repeat install of identical content keeps the same active revision.
When retiring a revision, Kubrick removes it only if the entire directory still
matches its installation inventory. A locally edited revision or one installed
before inventories were recorded stays at its original path. The installer
prints that path on stderr so you can recover your files.
Use `--python` during installation to select a prepared interpreter. Use
`--venv --wheelhouse PATH` for a managed environment with local dependency wheels. The
filmmaker demo needs PyYAML and jsonschema. For measured frames, install
FFmpeg and FFprobe on PATH. For timeline export, install OpenTimelineIO in
the selected interpreter. GPU models are optional. If a renderer reports
missing weights, use its actual loader inventory to locate the requested
weights before queuing the job.

For the review action, pass `--previous-review <prior bundle>/review.json`
with a fresh output directory to compare boards. Append an editorial proposal
with `--decision frame-002 repair "Remove the duplicate badge"`. The history
records whether each proposal still matches the current shot. For the compile
action, `--previous-review` takes the earlier compiler's `shot-review.json`.
These files serve different stages. See the [filmmaker workflow](LOCAL-FILMMAKER-WORKFLOW.md)
and the [contributor verification commands](../CONTRIBUTING.md).
