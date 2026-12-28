# The log

Vendetta writes down what it does, so that the cause of a problem can be found afterwards. Users find the log in Settings › Debug, and can
copy it when they report a problem. It stays on the device until the user shares it or sends it to their own computer.

## Writing an entry

An entry has a level, an area and a text in English, which isn't translated:

| | |
|---|---|
| Rust | `self.platform.log_warning(LogArea::Sources, "…")`, or `log_note`, `log_problem` |
| Swift | `Logbook.add(.warning, .sources, "…")` |
| Kotlin | `Logbook.add(LogLevel.WARNING, LogArea.SOURCES, "…")` |

- Prefer the core, so that both apps log the same.
- `problem` is for something that didn't work and that the user probably noticed, `warning` for something that the app can deal with.
  Something expected, such as a request that was canceled, is neither.
- Say what happened and why: "The jobs of … wait for 30 s after failure 2: status 503" instead of "error".
- `log_detail` and `writeLogDetail` are for everything that is only useful for a certain problem. They belong to one of the switches in
  Settings › Debug, which are off by default and turn themselves off after a day.

Entries that repeat are only counted. When the same thing happens suspiciously often, the log says so once.

## Private data

The log must be safe to share. The core removes logins, email addresses, addresses after the host, and hosts in the local network from every
entry. It finds logins in addresses, headers, cookies, JSON, queries and after words such as `password:`, see `redaction.rs`. But it can't
recognize everything:

- Mark titles of series and names of files with `mark_title`. They are only shared if the user wants that.
- Never log what the user typed, such as a search, the name of an account or the address of a server.
- What can't be made safe, such as the contents of a request, only belongs into the private part of a detail (`mark_private`, or
  `privateDetails` in the apps). It is left out when the log is shared, unless the user confirms otherwise.

## Watching the log on a computer

```bash
bun scripts/log-server.ts              # prints the address to enter in Settings › Debug › Send the Log to a Computer
bun scripts/log-server.ts --out FILE   # also adds each entry to a file, as a line of JSON
```

The device has to be in the same network as the computer. Addresses outside of the local network need `https`. While the computer is away,
the app keeps the entries and sends them later. Like the switches for details, it turns itself off after a day.

The app sends `POST /log` with one JSON object per line, whose fields are described in `scripts/log-server.ts`. Before that, it asks with
`GET /log` for a text that names the computer. If that isn't the same as the first time, nothing is sent: in another network, the address can
belong to somebody else. What couldn't be sent to one address is never sent to another one.

A link such as `vendetta://log?server=192.168.1.10` opens the page with the address filled in. The user still has to turn it on.
