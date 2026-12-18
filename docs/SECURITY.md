# Security

Mail, server answers, URLs, file names and stored settings are untrusted. They are checked where
they are used.

## Credentials

- Passwords and tokens live in the system keyring (Secret Service on Linux, Keychain on macOS,
  Credential Manager on Windows), never in files, argv or logs.
- noirMail's directories and files are owner-only (0700/0600) and replaced atomically.

## Message content

- HTML is sanitized in Rust before it reaches the UI; the UI draws a tree, never markup. Scripts,
  forms, frames and styles that reach outside the message are removed.
- Remote pictures are blocked. When the user allows them for one message, noirMail fetches them
  itself from public addresses (no private or local networks, no cookies, no redirects) and draws
  them as data.
- Sender-controlled names and subjects are shown as plain text on one line.

## Sending

- Every message goes through the outbox, which owns delivery and its undo window. The UI only
  asks; "Undo" succeeds only when the outbox says the message was stopped in time.
- Bcc recipients are removed from the message before SMTP delivery.

## OpenPGP

- noirMail uses the system GnuPG with a fixed argument list; addresses are never passed where
  GnuPG could read them as options.
- Encrypting: every recipient needs a usable key, or the message is not encrypted. Bcc keys are
  added as hidden recipients so the message does not name them.
- Decrypting happens only when the user asks. GnuPG's agent asks for the passphrase in its own
  window; noirMail never sees it. Only GnuPG's status lines are trusted, never its exit code or
  its text.
- A message without integrity protection (no MDC and no AEAD) is refused. So is PGP/MIME whose
  encrypted part sits beside other parts, and inline text around an armoured block is dropped
  (EFAIL).
- Decrypted content lives in memory only and is rendered through the same sanitizer; it is never
  written to a cache.

## Removed from omamail

noirMail does not include omamail's AI assistant (agent workers and MCP server) or its opt-in
usage statistics sender.
