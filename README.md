# telegram-client

A small Rust library for talking to people through a Telegram bot. It calls the Bot API over HTTPS with `ureq` and rustls, with rustls's `ring` provider and the web PKI's roots from `webpki-roots`, so that it brings no aws-lc-rs, blocking, so an async program runs it on a thread of its own or with `spawn_blocking`. Rust links it statically into each program, as any library crate.

## What it offers

| Item | Does |
|---|---|
| `Bot::new(api_url, token)` | a bot at `https://api.telegram.org`, or at a fake server's address in tests |
| `bot.get_me()` | the bot's own `User`, with its `username` for links |
| `bot.send(&Outgoing::new(chat_id, text))` | `sendMessage`; `.thread(id)` adds a forum topic, `.buttons(rows)` a keyboard of `Button::new(text, data)` under the message |
| `bot.updates(offset, wait_seconds, &allowed)` | `getUpdates` by long polling from `offset`, for the update kinds in `allowed`, such as `["message", "my_chat_member", "callback_query"]`; the request waits `wait_seconds` plus `TIMEOUT` |
| `bot.answer_callback_query(id, text)` | the answer to a button press |
| `bot.set_my_commands(&[(command, description)], chat_id)` | the command menu, for every chat or for one |
| `Update`, `Message`, `Chat`, `User`, `ChatMemberUpdated`, `CallbackQuery` | the parts of an update the programs read; `my_chat_member` with `new_chat_member.status` `kicked` says the bot was blocked |
| `ApiError` | `Rejected { status, body, retry_after }`, `Transport` or `Invalid`; no error carries the token, which reads `<bot_token>` |
| `Command::parse(text)` | `/start abc`, `/log@bot 5` or `log 5` as a lower-case name and its arguments |
| `split(text, MAX_MESSAGE_LENGTH)` | a text in pieces of at most 4,096 characters, cut at line ends, then at spaces, then anywhere |
| `deep_link(bot_username, parameter)` | `https://t.me/<bot>?start=<parameter>`, or none for a parameter Telegram refuses: up to 64 characters of `A-Z`, `a-z`, `0-9`, `_` and `-` |
| `testing::FakeApi`, with the feature `testing` | a fake Bot API on `127.0.0.1` for tests: standing and queued answers per method, and every request with its method and form |

## Using it

```toml
[dependencies]
telegram-client = { git = "https://github.com/marklaptenok/telegram_client", rev = "<commit>" }

[dev-dependencies]
telegram-client = { git = "https://github.com/marklaptenok/telegram_client", rev = "<commit>", features = ["testing"] }
```

`rev` pins the library's commit, so that a program's release builds always take the same code. A checkout beside the program can be used with `path = "<path to>/telegram_client"` instead.

## Testing

```sh
cargo test --features testing
cargo clippy --all-targets --features testing -- -D warnings
cargo clippy --lib --features testing -- -D warnings -D missing_docs -D clippy::missing_docs_in_private_items
cargo tree -i aws-lc-rs
```
The last one must find no such package.
Every item, private ones included, carries rustdoc.
