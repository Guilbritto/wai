# <img src="icon.png" width="32"> Escritório

A shared office map inside wai: walk your avatar, see who is around and whose agents are working

![The office map: three avatars in a room, two with a status above them](docs/map.png)

## What it does

A shared virtual office for wai. Everyone on the team who runs this extension walks around the same pixel-art map, sees who is nearby, and shows a coarse status: **Focused** (one of your agents is working) or **Needs you** (one needs your input). Nothing else about your sessions leaves your machine: no agent names, session ids or titles.

It adds an **Office** panel to the sidebar (the people list), an **Office** panel in the main area (the map) and an **Office** item on the bottom bar.

## How to use it

### Join an office

On first run the sidebar shows a setup form: name (1 to 32 characters), server address (`ws://` or `wss://`), team token and avatar (8 to pick from). The setup is saved in the extension data directory with mode 0600. After saving, the token is never shown again: **Change setup** prefills name, server and avatar and leaves the token empty; submit with the token empty to keep the saved one.

![The Change setup sheet with name, server address, team token and avatar](docs/setup.png)

Click **Enter office** to open the map pane. Closing the pane keeps you in the office.

### Walk and see who is around

Click the map once so it has keyboard focus, then walk with the arrow keys or W A S D. The map follows your avatar.

![The Office panel in the sidebar: three people, one marked Nearby](docs/people.png)

The sidebar lists everyone in the office with their status. A person within 3 tiles of you gets a **Nearby** badge. The bottom bar item reads `Office 5 here` and is hidden while you are offline; its tooltip lists who is nearby.

### Presence and the agents-working indicator

Your avatar shows **Needs you** when any of your open sessions needs you, **Focused** when none does but at least one agent is working, and nothing otherwise. Only that status is sent to the server.

### Run the server

The server is not shipped with the extension; run it yourself, on a machine your team can reach.

```
go build -o wai-escritorio-server ./server
./wai-escritorio-server -config office.json
```

`office.json`:

```json
{
  "listen": "0.0.0.0:8443",
  "token": "at-least-32-characters-of-shared-secret",
  "tls_cert": "/etc/office/cert.pem",
  "tls_key": "/etc/office/key.pem",
  "map": ""
}
```

- `token`: shared team secret, at least 32 characters. The server refuses to start with a shorter one.
- `tls_cert` and `tls_key`: set both to serve `wss://`. Clients refuse plain `ws://` to any host that is not on the local computer, so use TLS for anything remote.
- `map`: path to a custom map file; empty uses the built-in office.
- `listen`: use `127.0.0.1:0` to pick a free port; the bound address is printed on stderr as `listening on <addr>`.

Self-signed certificate: the client verifies the certificate normally, so a self-signed one is rejected ("Cannot reach <address>"). Either use a certificate from a CA the machine trusts, or add your own CA to the system trust store on every client.

### Build and test

```
cd extensions/wai-escritorio
go build -o bin/wai-escritorio .
go test ./...
```

Then install the folder as a wai extension.

## Requirements

- Go, to build `bin/wai-escritorio` (the manifest expects the binary there).
- A running office server and its team token (see above).

## Permissions

- `process`: runs the `bin/wai-escritorio` program.
- `panels`: shows the Office panels in the sidebar and the main area.
- `sessions:read`: reads whether your sessions are working or need you, to set your status. Nothing else about them is read.
- `network`: connects to the office server you configure.
- `bar`: adds the Office item to the bottom bar.
