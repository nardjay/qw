# Security notes — what qw does and does not do

qw is a compiler and a local dev tool. This page describes its security
posture honestly so you can decide when it is appropriate to use.

## What qw does by design (and will always do)

- **Compiling and running code is qw's whole job.** `qw run`, `qw build` and
  the playground execute Rust generated from your `.qw` files. Treat .qw
  code the way you treat any software you run: do not run code you do not
  trust. There is no sandbox. A .qw program is a compiled program with the
  permissions of the user running it.

- **`save()`, `append()` write files** anywhere the user can write. This is
  a language feature, not a vulnerability — the same power any scripting
  language has.

## The playground (`qw play`)

- The playground's web server binds **127.0.0.1:4545 — localhost only**.
  Other devices on your network cannot reach it.
- Anything **running on your own machine** can reach a localhost port.
  While `qw play` is running, another local process could send code to
  `/run` and have it compiled and executed as your user. That is inherent
  to a local code-serving tool. If you are in an untrusted-desktop
  environment, don't leave `qw play` running.
- The server hard-caps requests at **10 MB** and answers larger ones with
  HTTP 413. Programs given more than that are rejected, not read into
  memory forever.
- Program output and error text are **HTML-escaped** before the browser
  renders them, so a program's output cannot inject scripts into the page.

## Data handling

- Nothing leaves your machine. No network calls except HTTP requests from
  the browser page on your machine to 127.0.0.1, and the window opener.
- No telemetry, no analytics, no accounts.
- The playground autosaves your code to `playground-last.qw` next to the
  qw executable — plain text, easy to inspect or delete.

## Reporting

Found a real hole (not the by-design powers above)? Open a GitHub issue
with steps to reproduce. Security-relevant reports get triaged first.
