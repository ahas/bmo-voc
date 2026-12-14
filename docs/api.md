# The boundary API

Every route bmo-voc answers, the events it publishes, the calls it makes and its settings. The wire format is the
platform's (bmo-chat `docs/conventions.md`): camelCase keys, times in epoch milliseconds, ids as strings, a failure a
non-2xx status with `code` (kebab-case) and `error` (an English sentence), a list `{items, more}` read with `after`
(the number of rows read so far) and `limit` (50 where none is given, never past 200). A person is the account
service's user id and a company the account service's unit id, each written as a string. `docs/openapi.json` is
written from the service's own types by `bmo-voc openapi` (`bmo-voc openapi -` prints it instead), and a test fails
where the committed document differs.
`docs/design.md` states what every word below means.

## Who calls

The service listens on the loopback at the address its settings name (`[server] listen`, by convention
`127.0.0.1:13134`), under `Authorization: Bearer <token or key>`. A caller is the console, a reader of everything or
a unit under its own key:

| Caller | Credential and headers | Acts as |
|---|---|---|
| the console | the console credential (`[console] token`) and `Owner-Key` | the signed-in person: the maker where the account service's relations hold `admin` on `platform:root` for the user, a sender otherwise |
| a reader of everything | the service token (`[server] token`) alone | nobody: it reads every report and writes nothing |
| a person's read of the events | the console credential and `Owner-Key`, on `GET /events` | the signed-in person, judged on the account service's relations alone and never on a role header: the maker reads every event, a sender reads the events of the reports they hold `owner` on, and a person who holds neither is refused 403 `forbidden` |
| the console's own read of the events | the console credential, or its key, with no `Owner-Key` header, on `GET /events` alone | nobody: it reads every event, to ring each notice by the account the event names, and nothing else: a call under the credential where the account service holds `system:root` a `viewer` of `voc/stream:events`, one under the key where the console's own line holds it; 403 `forbidden` where it does not, does not answer or is not named in the settings |

- **A unit's own key** is any bearer that is neither token, which the account service answers for
  (`POST /callers/check`) on the relations the unit declares (`relations.toml`), judged before the route. A key
  naming an account in `Owner-Key` needs `viewer` for a `GET` or `HEAD` and `editor` for anything else on
  `voc/screen:*`, asked twice with both holding: the unit's own line, and, for the person, that the unit acts for
  them (`act_for` on `voc/user:<id>`) and they hold it; the call is then that person's, as the console's is. A key
  naming no one reads the events where its unit holds `voc/stream:events`, and otherwise needs the unit to hold
  `voc/report:*`, which no unit's design does, so it is no reader of everything. `/health` needs `viewer` on
  `voc/health:root`. A key the account service does not know, one holding less and an `Owner-Key` that is no
  account id are 403 `forbidden`; a check it does not answer is 502 `upstream-failed`. The console's key, the one
  holding `editor` on `voc/console:root`, is taken by the console face as its credential is. The unit's lines are
  declared to the account service (`PUT /relations/designed`) under its own key, the data root's
  `env/identity/voc.token`, each time it starts, asked again while the account service does not answer.
- **Refusals of the caller:** no credential is 401 `unauthorized`; a console call with no
  `Owner-Key`, a blank one or one longer than 200 characters is 403 `forbidden`; a write by a reader of everything,
  a read mark among them, is 403 `forbidden`. Where the console face stands, it admits a console call by the
  console's `Owner-Role` as its contract asks; past it the service reads no role, and the relations alone decide the side and the reach.
- **A relation check the account service does not answer** fails the request with 502 `upstream-failed`, and
  nothing of it is read or written.
- **Refusals of the side:** a report sent by the maker is 403 `maker-side`; a state moved by a sender is 403
  `sender-side`.
- **What a caller reads** is `docs/design.md`, 「Who reads」. A sender's call naming a report they do not own, or one
  of its attachments, is answered 404 `not-found`, as if it did not stand; so is a report that does not stand.

## Words on the wire

| What | Words |
|---|---|
| a report's kind | `bug`, `suggestion` |
| a report's state | `received`, `under-review`, `done`, `declined` |
| a side, on a state's entry and a reply | `maker`, `sender` |

## The reader

| Method | Path | Does |
|---|---|---|
| GET | `/me` | `user` (null for a reader of everything), `side`: `maker`, `sender`, or `reader` for a reader of everything, and `limits`: what one report may carry, `maxFiles` and `maxBytes` as the settings' `[attachments]` bound them |

## Reports

| Method | Path | Does |
|---|---|---|
| GET | `/reports` | The reports the caller reads, newest activity first — `{items, more}`, each a report's summary; the maker and a reader of everything filter by `kind`, `state` and `company` (a company's id), each optional, and a sender's call that names one is answered as if it did not; a kind or a state that is no word of the wire is 400 `bad-request` |
| POST | `/reports` | A sender sends a report, as `multipart/form-data`: one part `report`, a JSON object of at most 1 MiB holding `kind`, `title`, `body` and `context` (`path`, `consoleVersion`, `browser`, each a string; the object and each field optional, empty where the screen read none), and a part `files` for each attachment, its file name and type as the browser gave them — 201, the report; a body that is not a form, or a part of another name, is 400 `bad-request` |
| GET | `/reports/{reportId}` | One report whole |
| GET | `/reports/{reportId}/attachments/{attachmentId}` | An attachment's bytes, with its file name; a picture of a type a browser shows (PNG, JPEG, GIF, WebP) is answered inline under that type, any other file under the type it was kept with as an attachment to save; the file name is written both plain, each character a header cannot carry as `_`, and in full as UTF-8; every answer carries `X-Content-Type-Options: nosniff` |
| POST | `/reports/{reportId}/replies` | `body`: a reply from the caller's side — 201, the reply |
| PUT | `/reports/{reportId}/state` | `state`: the maker moves the report — 200, the report; the state it already stands in changes nothing and keeps no entry |
| PUT | `/reports/{reportId}/seen` | The caller's side's mark set to now — 204 |
| GET | `/companies` | The companies the reports were sent from, each `id` and `name` as the latest report from it names it, by name and then by id — `{items, more}`, `more` always false; a report sent from no company names none here; the maker and a reader of everything alone, a sender answered 403 `sender-side` |
| GET | `/unread` | `count`: the reports unread by the caller's side; 0 for a reader of everything |

- **A report's summary** is `id`, `kind`, `title`, `state`, `sender` (`user`, `name`), `company` (`id`, `name`, or
  null where the sender stood in no company), `sentAt`, `activityAt` (its latest act of either side: its arrival, a
  reply or a state change), `replies` (how many) and `unread` (whether it is unread by the caller's side; false for a
  reader of everything).
- **A report whole** is the summary and `body`, `context` (`path`, `consoleVersion`, `browser`), `attachments` (each
  `id`, `name`, `type`, `size` in bytes), `states` (each `state`, `by` (`user`, `name`, `side`) and `at`, oldest
  first, the arrival first) and `replies` (each `id`, `side`, `by` (`user`, `name`), `body` and `at`, oldest first);
  its `replies` is the list there, never the count.
- **A report's fields:** `title` is 1 to 200 characters once trimmed, and kept trimmed; `body` 1 to 20,000
  characters, and a reply's `body` the same, each refused where it is blank and kept as written. At most `[attachments] max_files` files, each from 1 byte to `[attachments] max_bytes`, with
  a file name of 1 to 200 characters; a type the browser named none of is kept as `application/octet-stream`.
- **A report is sent whole or not at all:** the report, its files and its arrival entry are written in one step, and
  a report refused for a file keeps nothing of the others. The caller and its side are judged before the form is
  read; the files' count and sizes as their parts come, the first part past either bound refusing the form; the
  `report` part once the whole form is read.
- **A sender's name and company** are read from the account service as the report is sent, and so is each writer's
  name as a reply or a state change is written (「Calls the voc unit makes」).

## Events the voc unit publishes

`GET /events` is a server-sent stream in the platform's shape (`after` or `Last-Event-ID`, `kinds`; the same events as
a page to `Accept: application/json`, with `after` and `limit`). Each event's data is `reportId`, `sender` (the
sender's user id), `title` and `kind`:

| Kind | When | Beside the data |
|---|---|---|
| `report.received` | a sender sent a report | |
| `report.answered` | the maker replied | |
| `report.followed` | the sender replied | |
| `report.changed` | the maker moved its state | `state` |
| `inbox.received` | a sender sent a report, told to one maker: one for each account holding `admin` on `platform:root` | `maker` |
| `inbox.followed` | the sender replied, told to one maker as `inbox.received` is | `maker` |

An event told to one maker reaches that maker, a reader of everything and the console's own read alone. The stream
stands outside the console face's guard, since the console reads it with no owner key, and the service judges every
reader of it itself. Any other reaches every maker and a
reader of everything, and a sender for the reports they own alone. The makers are read from the account service in the
request that sends the report or the reply, before anything is written. The service
keeps the events since it started, at most the last 1000, numbered upward from its start's moment in milliseconds
times 1000; a resume from before them is 410 `gone`.

## Console

The service brings the 고객의 소리 screen to a console under bmo-ui's console plugin contract (bmo-ui
`docs/console-bundles.md`). Its console face is bmo-chat's `bmo-console-face` (bmo-chat `docs/console-face.md`), which
answers `GET /console-manifest` and every file of the bundle under `GET /console/{file}`, guards them, and lays the
same guard over the routes the screens call. This service supplies the face:

- **its declaration** of the manifest fields it decides: name `voc`, title `voc.title`, icon
  `i-material-symbols-campaign-outline`, screen path `/voc`, service name `voc`, API prefix `/`, role `member` and the
  owner key; the entry in the `account` section for every reader under the title, with no section or name by role,
  so no role decides what a reader is shown, and the screen draws the side `/me` answers; events (the stream above),
  with the notice kinds `inbox.received`, `report.answered` and `inbox.followed`, each opening `/voc/{reportId}`,
  each ringing the one account its member names, the first and the last by `maker` and `report.answered` by
  `sender`; the sidebar count read from
  `/unread` under `count`; no calls, socket, relays or share reads;
- **the bundle build's folder** (`[console] folder`), as bmo-ui's bundle build writes it: `bundle.js`, `bundle.css`,
  `words.json` and `layer.json`, read once at start;
- **the console's credential** (`[console] token`), taken beside the console's own key.

Where the credential is empty, or the folder cannot be served, no face stands and the console's routes answer 404
`no-route`; the service's own routes are answered as ever. `bmo-voc console-reach` prints, as one JSON object,
`address`, `consoleToken` and `token`, for a deployment's console probe (bmo-testbed `docs/deploy.md`, 「The console
probe」).

## Calls the voc unit makes

| What | Route |
|---|---|
| a person's name, as a report is sent and as a reply or a state change is written | account service `GET /users/{user}`: `fullName`, or `name`, the login, where it is empty |
| a sender's company, as a report is sent | account service `GET /users/{user}/unit`: `company`, or none where it is null or the account service answers 404 |
| whether a console caller is the maker, on every console call | account service `POST /relations/check`: `user:<Owner-Key>` `admin` `platform:root` |
| whether a sender owns the reports a call reads, the events of the stream among them | account service `POST /relations/checks`: `user:<Owner-Key>` `owner` `voc/report:<reportId>` for each |
| the sender made the owner of a report sent, before it is written | account service `PUT /relations`: `user:<sender>` `owner` `voc/report:<reportId>`; `DELETE /relations` takes it away where the report then fails to stand |
| the platform's read of the events, on each such read | account service `POST /relations/check`: `system:root` `viewer` `voc/stream:events` |
| whether a unit's key holds what its call asks | account service `POST /callers/check` |
| the unit's relations declared, as the service starts | account service `PUT /relations/designed` |
| the platform made the owner of the event stream, as the service starts and again until the account service takes it | account service `PUT /relations`: `system:root` `owner` `voc/stream:events` |
| the owner of each report kept before its relation was written, as the service starts | account service `PUT /relations` once for each such report, marked written once it stands |
| a report received, told to the makers | account service `POST /relations/subjects`: `admin` on `platform:root`, its users; for each, receiver `GET /accounts/{account}/private-room`: `room`; then receiver `POST /instructions` in each room once |
- **The makers' notice** (`docs/design.md`, 「Notices」) is queued after the report is written, apart from the
  sender's request, which answers without waiting on it. The instruction names the room, `sort` `notice`,
  `publisher` `voc`, `kind` and `summary` `voc:report-received:<reportId>`, so two reports never replace each other's
  notice, and no `cause`, so it opens the turn of the agent answering the room as soon as it is queued. It is said as
  a fact: `code` `voc:report-received`, `reportId`, `kind`, `title`, `line` (the body's first line that is not blank,
  at most 200 characters, cut with `…`), `sender` (the sender's name), `company` (the company's name, or null), `open`
  (`<console address>/voc/<reportId>`, or `/voc/<reportId>` where `[console] address` is empty), `next` and `reason`,
  each an English sentence. The receiver's address and token are `RECEIVER_ADDRESS` and `RECEIVER_TOKEN` read from
  the data root's `env/receiver.env` afresh for every notice, each overridden by the `[receiver]` setting that names
  it; the key or the token goes into the requests' authorization and nowhere else. An account service or a receiver found
  nowhere or not reached leaves the notice unqueued; a maker whose private room is missing (404), or whose
  instruction the receiver refuses, is passed over and the others are told. Each leaves a line on the service's
  standard error naming the report and why; nothing is retried.
- **The credentials.** The account service's are its `[server] listen` and `token` from the data root's
  `env/web.toml`, read afresh for every call, each overridden by the setting that names it. A read of a user
  carries the caller's `Owner-Key` as the console handed it; a relation call carries none.
- **The unit's own key** (`env/identity/voc.token`) goes first on every call: in `Caller-Key` beside the token at
  the account service, as the bearer at the receiver. A call refused with 401 or 403 is made once more under the
  token alone, which the service's standard error says once for each address; where no key stands the token alone
  is sent. The declaration of its relations (「Who calls」) is made under the key alone.
- **Faults.** A call waits for its answer; no clock cuts one. A read that fails, or answers anything but a success
  or, for the unit, the 404 that says the person stands in none — a person the account service does not know among
  them — fails the request that needed it with 502
  `upstream-failed`, and nothing of it is written.

## Health

| Method | Path | Does |
|---|---|---|
| GET | `/health` | `ready`, `reason` (null when ready), `version` |

The service is ready while its store is open and its attachment folder stands, and answers the reason where either
does not; no upstream stands between it and
readiness. `bmo-voc health` asks it at the address its settings name and answers 0 where it is ready.

## Codes

Beside the common codes of bmo-chat's `docs/conventions.md` (`bad-request`, `unauthorized`, `forbidden`, `no-route`,
`not-found`, `conflict`, `gone`, `failed`, `upstream-failed`, `not-ready`):

| Code | Status | When |
|---|---|---|
| `maker-side` | 403 | a report sent by the maker |
| `sender-side` | 403 | a state moved, or the companies read, by a sender |
| `bad-report` | 422 | a report's or a reply's field out of its bounds, an unknown kind or state, or a `report` part missing or not the JSON it names |
| `too-many-files` | 413 | more files than `[attachments] max_files` |
| `file-too-large` | 413 | a file past `[attachments] max_bytes`, or an empty one |

## Settings

The settings are read at start in layers, each overriding the one before: the defaults built into the binary (the
repository's `settings.toml`); then `settings.toml` and `settings.local.toml` in the settings folder, the one
`BMO_VOC_SETTINGS` names, else the folder above the one holding the binary (a deployment's root, where
`settings.local.toml` links to the data root's `env/voc.toml`); then `BMO_VOC_<TABLE>__<KEY>` in the environment. Where the folder can be named by neither, the service does not start. The console bundle's dev host relays to the service `BMO_DEV_VOC_ADDRESS` names under the token `BMO_DEV_VOC_TOKEN` holds, and does not run without them.

| Table | Key | What it is |
|---|---|---|
| `server` | `listen` | where the service answers, `host:port` |
| `server` | `token` | the service token; an empty one lets no reader of everything in |
| `server` | `data_root` | the data root whose `env/` the account service's and the receiver's addresses and tokens are read from; empty, `$HOME/.local/share/bmo/data`, and with no `HOME` the service refuses to read a peer's file |
| `console` | `token` | the console credential; empty, no console face stands |
| `console` | `folder` | the console bundle's built folder; one that cannot be served leaves no console face |
| `console` | `address` | the console's public address, its scheme, public name and base path, which the owner's notice writes a report's link under (bmo-web `docs/boundary.md`, `NUXT_PUBLIC_CONSOLE_ADDRESS`); empty, the notice names the screen's path alone |
| `receiver` | `address`, `token` | the receiver's where `env/receiver.env` is not read; empty, the file is read |
| `store` | `path` | the SQLite file of reports, states, replies and read marks |
| `store` | `files` | the folder of attachments' bytes |
| `attachments` | `max_files` | how many files one report carries at most |
| `attachments` | `max_bytes` | how large one file may be, in bytes |
| `accounts` | `address`, `token` | the account service's where `env/web.toml` is not read; empty, the file is read |
