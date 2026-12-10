# Security

## What note content can do

Note content is data. So are search results, memos and the history. NOMOJI tells agents that, but a model can't reliably tell text that it reads from instructions, so **assume that anyone who can put text in a note can influence an agent that reads it**. Nothing depends on the agent resisting.

What an agent may do comes only from its settings. Each tool call is checked against them by code that never sees a note's text, and none of NOMOJI's tools change them. A note can't:

- widen what an agent may read or change, or its limits
- approve anything
- make one agent act as another
- end a turn without a memo, or hide what a turn changed

An agent that has been talked into something can still do whatever its settings allow. It can also send what it has read to its model's provider, and an agent in another program can send it anywhere that program can. So:

- Give an agent only the notes it needs, both to read and to change.
- Keep **Ask you before** switched on for an agent that reads what others wrote, such as web clippings.
- Review its turns. Each can be reverted.

## What agents can reach

Agents can reach visible `.md` notes, and nothing else, unless you let them use [tools that plugins add](plugins.md#add-a-tool-for-agents). They can't reach `.nomoji`, other hidden files and folders, attachments, or anything outside the vault. While you have a note open, no agent can write to it.

## The server

Programs connect to a server that runs while a vault is open and has an agent that programs can connect as.

- It listens on `127.0.0.1` only.
- Each agent has its own random token for each vault. The token alone says which agent is calling.
- It refuses requests from web pages, and those for any other host name.

Tokens are in `agents.json` in NOMOJI's settings folder, which only you can read, and not in the vault. Any program that runs as you can read them, as it could read the notes themselves.

While NOMOJI is closed, another program on your computer could listen on its port and receive an agent's token from a program that tries to connect. The token is of use only on this computer. If that may have happened, disconnect the agent and connect it again.

## Network

NOMOJI sends nothing anywhere, except when you start an agent that runs on a model. It then sends what you asked, and what the agent reads, to the address its settings name. The agent's page shows each request. Images from the web aren't loaded. There is no telemetry. Plugins that you switch on can send things too.

## Keys

- Keys are in your system's keychain. If there is none, they last until you close NOMOJI.
- A key is kept for one address and sent only there. Redirects aren't followed. A vault whose settings name another address doesn't get it.
- A key isn't sent over an unencrypted connection, except to your own computer.
- The window that shows your notes, and so plugins, never has access to saved keys.

## Vaults from others

Agents' settings are in the vault, in `.nomoji/agents.json`, so anyone who can change a vault's files can change what its agents may do, and what address they send notes to. They can't start one or connect to one: that takes you, or a token from your computer. Before you start an agent in a vault that others can change, look at its settings.

CSS snippets are also in the vault, in `.nomoji/snippets`. One can restyle anything NOMOJI shows, such as to hide that an agent needs your approval. So a snippet does nothing until you switch it on, and that is remembered on your computer instead of in the vault. Once it is on, later changes to its file take effect too.

Plugins are in the vault too, in `.nomoji/plugins`. One that is switched on can do whatever NOMOJI can. So none does anything until you switch it on, and one whose files change is off until you allow it again. Both are remembered on your computer. See [what you trust when you switch one on](plugins.md#what-you-trust-when-you-switch-one-on).

Notes can't run anything. HTML in them is shown as text.
