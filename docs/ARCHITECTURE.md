# Architecture

noirMail is one native process: the GPUI application (`app/`) links the mail engine
(`core/`, crate `noirmail-core`) in process. There is no server, no subprocess bridge and no
web view.

```
app/ (noirmail)            windows, interaction state, Turkish strings
  │  Backend::request(method, params)  — JSON-RPC frames over channels
  ▼
core/ (noirmail-core)      Session: providers, cache, outbox, reader, OpenPGP
noir-ui/                   controls and design tokens every window is drawn with
```

## The app (`app/src`)

| File | Role |
| --- | --- |
| `main.rs` | Sets noirMail's identity (its own directories and keychain service), starts the backend, opens the mail window |
| `backend.rs` | Runs `noirmail_core::backend::Session` on its own Tokio runtime; `request` sends one JSON-RPC frame |
| `mail_window.rs` | The viewer: sidebar, message list, reader, toolbar and shortcuts |
| `message_window.rs` | A message in its own window (double click, Ctrl+O) |
| `compose.rs` | New message, reply and forward windows; recipient key lookup for PGP |
| `outgoing.rs` | The sending notice: countdown, Undo, and how the send ended |
| `sealed.rs` | Decrypting an encrypted message on request, and its signature line |
| `remote.rs` | Loading a message's remote pictures after the user allows it |
| `html.rs` | Draws the sanitized message tree from the core as GPUI elements |
| `settings.rs`, `prefs.rs` | The Settings window and the preferences file |
| `setup.rs` | Adding an account |
| `cache.rs`, `photos.rs` | Cache-first lists and local contact photos |
| `model.rs`, `tr.rs` | Parsed backend data, and every user-facing string |

The app never touches the network, the keyring or mail files itself: everything goes through
`Backend::request`.

## The engine (`core/src`)

| Module | Role |
| --- | --- |
| `backend` | The JSON-RPC `Session` and its method table (`backend-api.json` lists every method) |
| `providers` | Gmail, IMAP/SMTP (with Proton Bridge), JMAP, Microsoft 365 and HEY adapters |
| `account`, `credentials`, `auth` | The account registry, secrets in the system keyring, OAuth |
| `cache` | Lists, bodies and resources on disk, owner-only |
| `outbox` | Durable sending with a short undo window; delivery happens here, never in the UI |
| `message` | MIME parsing, composing, and the HTML sanitizer |
| `pgp` | OpenPGP through the system GnuPG: key lookup, sealing (PGP/MIME) and decryption |
| `public_http` | Fetches from public hosts only (remote pictures, unsubscribe), with no cookies |
| `platform` | Directories, private files, IPC, DNS |
| `cli` | `noirmail-cli`, a command line over the same `Session`, used by the integration tests |

## noir-ui

A small GPUI component set in the style of macOS 26/27: buttons, segmented controls, switches,
menus, fields, sidebars, avatars, a spinner, window chrome and motion (`Tween`). Colours come
only from `Theme`; `Theme::install` also hands them to the text fields GPUI Base draws.
