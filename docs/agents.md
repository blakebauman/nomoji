# Agents

An agent reads notes, asks for a turn, changes notes, and ends the turn with a memo. You review the turn, and can revert it as a whole. An agent either runs in NOMOJI on a model you choose, or is another program that connects over [MCP](https://modelcontextprotocol.io).

## Add an agent

Open **Agents** in the sidebar (<kbd>⇧⌘A</kbd>, or <kbd>Ctrl+Shift+A</kbd>) and choose **New agent**. A new agent can read every note and change none, so fill in **Notes it can change**, with one pattern on each line:

| Pattern       | Notes                                      |
| ------------- | ------------------------------------------ |
| `**`          | Every note                                 |
| `Projects/**` | Everything in `Projects`, however deep     |
| `Projects/*`  | Only what is directly in `Projects`        |
| `Inbox.md`    | One note                                   |

The other settings:

- **Ask you before** says what waits for your approval. By default that is deleting a note the turn didn't create, moving more than three notes, and changing or removing lines that a person may have written. Waiting doesn't keep you from editing, and doesn't use up the turn's time.
- **The most for one turn** ends or refuses whatever goes over. Tokens count only for agents that run in NOMOJI, without those the provider had cached.

- **It can use tools that plugins add** is off at first. A [plugin](plugins.md) decides what its tools do, so switch this on only if you trust your plugins to keep to what the agent may do.

Changes to these take effect at once. The limits and what to ask about are fixed when a turn begins.

## Run one in NOMOJI

1. Choose a provider and a model. For a model on your computer, choose **Another, or this computer** and give the address of its OpenAI-compatible API, such as `http://localhost:11434/v1` for Ollama. The model must be able to use tools.
2. Add the agent, then give it the provider's key. NOMOJI keeps it in your system's keychain.
3. Say what it should do, and choose **Start**.

You see each step as it happens, including each request to the model and where it went. When it is done, **Review what it did** shows its memo and changes.

## Connect Claude Code

1. Add an agent that runs in **Another program**.
2. Choose **Connect a program**, and copy the command for Claude Code. It looks like this:

   ```sh
   claude mcp add nomoji -- /Applications/NOMOJI.app/Contents/MacOS/nomoji-desktop mcp --vault ~/Notes --agent researcher
   ```

3. Run it in a terminal, in the folder you use Claude Code in.

## Connect Claude Desktop

Choose **Connect a program** as above, and copy the configuration for Claude Desktop. In Claude Desktop, open Settings > Developer > Edit Config, add it, and restart Claude Desktop.

## Connect anything else

Programs that can run a command use the one above. For those that use MCP's streamable HTTP, **Connect a program** shows the address and the header to send. The port stays the same unless something else has taken it.

A program can connect only while the vault is open in NOMOJI. **Disconnect** keeps any program from connecting as that agent, and gives it a new token next time.

## Tools

| Tool | What it does |
| ---- | ------------ |
| `search`, `list_notes`, `read_note` | Find and read notes |
| `get_backlinks`, `get_outgoing_links`, `get_tags` | Follow links and tags |
| `read_turn_log`, `read_memo` | See what was done before, and your replies |
| `request_turn`, `complete_turn`, `abandon_turn` | Begin and end a turn |
| `check_request` | Wait for an approval, or for another agent to finish |
| `create_note`, `edit_note`, `rename_note`, `move_note`, `delete_note` | Change notes |
| `add_link`, `set_frontmatter` | Change part of a note |

All but the first three rows and `check_request` change something. Changing notes needs a turn. When a tool fails, it returns `{"error": "…", "message": "…"}`. These are the errors worth handling:

| Error            | What to do                                                               |
| ---------------- | ------------------------------------------------------------------------ |
| `noTurn`         | Call `request_turn`                                                      |
| `outOfScope`     | Nothing. Only the user can widen what the agent may do                   |
| `overBudget`     | Complete the turn                                                        |
| `leaseHeld`      | The user has the note open. Work on something else, or try later         |
| `stale`          | Read the note again                                                      |
| `changedByOther` | Complete the turn and ask for another                                    |
| `pluginFailed`   | A plugin's tool didn't work                                              |
| `denied`         | The user said no                                                         |

A result of `{"waiting": 3}` isn't an error. Call `check_request` with that number until it is settled.
