//! Talking to people through a Telegram bot: the Bot API's calls a program makes to send messages, read updates and
//! answer commands and buttons, over HTTPS with `ureq` and rustls, blocking, and the text helpers such a bot needs. No
//! error this crate gives carries the bot's token, which reads `<bot_token>` wherever it would appear.

use std::{fmt, sync::Arc, time::Duration};

use serde::{Deserialize, Serialize};
use ureq::Agent;
use ureq::tls::{TlsConfig, TlsProvider};

/// A fake Bot API for tests, with the feature `testing`.
#[cfg(feature = "testing")]
pub mod testing;

/// How long a call may take, on top of a long poll's wait.
pub const TIMEOUT: Duration = Duration::from_secs(10);
/// The most characters Telegram takes in one message, after entities are parsed.
pub const MAX_MESSAGE_LENGTH: usize = 4096;
/// The most characters of a deep link's start parameter.
pub const MAX_START_PARAMETER: usize = 64;

/// Why a call to the Bot API failed. None of its texts carries the token.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ApiError {
    /// Telegram answered with a status other than 200.
    Rejected {
        /// The HTTP status.
        status: u16,
        /// The answer's body, Telegram's description of the refusal.
        body: String,
        /// For flood control, the seconds to wait before the call may be repeated.
        retry_after: Option<u64>,
    },
    /// The call did not reach Telegram, or its answer could not be read: the address, the network or a timeout.
    Transport(String),
    /// Telegram answered 200 with a body that is not the JSON expected.
    Invalid(String),
}

/// The refusal's status and body, or the transport's or the parser's error.
impl fmt::Display for ApiError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ApiError::Rejected { status, body, .. } => write!(f, "HTTP {status}: {body}"),
            ApiError::Transport(error) => f.write_str(error),
            ApiError::Invalid(error) => write!(f, "unreadable answer: {error}"),
        }
    }
}

/// An error like any other.
impl std::error::Error for ApiError {}

/// One update from `getUpdates`, with the kinds of content these programs read; another kind leaves them all `None`.
#[derive(Debug, Clone, Deserialize)]
pub struct Update {
    /// The update's number: the next poll's offset is the highest seen plus one.
    pub update_id: i64,
    /// A message to the bot, in a private chat or a group.
    pub message: Option<Message>,
    /// A post in a channel the bot belongs to.
    pub channel_post: Option<Message>,
    /// A change of the bot's own membership, which in a private chat says that the user blocked or unblocked it.
    pub my_chat_member: Option<ChatMemberUpdated>,
    /// A press on a button under one of the bot's messages.
    pub callback_query: Option<CallbackQuery>,
}

/// A message, as far as these programs read one.
#[derive(Debug, Clone, Deserialize)]
pub struct Message {
    /// Its number within its chat.
    #[serde(default)]
    pub message_id: i64,
    /// The chat it was sent in.
    pub chat: Chat,
    /// When it was sent, in Unix seconds.
    pub date: i64,
    /// The forum topic it belongs to, in a group with topics.
    pub message_thread_id: Option<i64>,
    /// Its text, for a text message.
    pub text: Option<String>,
    /// Who sent it; none for a channel's post.
    pub from: Option<User>,
}

/// A chat: a private one with a user, a group or a channel.
#[derive(Debug, Clone, Deserialize)]
pub struct Chat {
    /// Its identifier, which every message to it names.
    pub id: i64,
    /// `private`, `group`, `supergroup` or `channel`.
    #[serde(rename = "type", default)]
    pub kind: String,
}

/// A Telegram user or bot.
#[derive(Debug, Clone, Deserialize)]
pub struct User {
    /// Its identifier.
    pub id: i64,
    /// Whether it is a bot.
    #[serde(default)]
    pub is_bot: bool,
    /// Its first name, as its owner set it, so nothing to trust in a log.
    #[serde(default)]
    pub first_name: String,
    /// Its user name, without the `@`, when it has one.
    pub username: Option<String>,
}

/// A change of a chat member's status.
#[derive(Debug, Clone, Deserialize)]
pub struct ChatMemberUpdated {
    /// The chat it happened in.
    pub chat: Chat,
    /// Who made the change.
    pub from: User,
    /// When, in Unix seconds.
    pub date: i64,
    /// The member as it is now.
    pub new_chat_member: ChatMember,
}

/// A chat member, as far as its status.
#[derive(Debug, Clone, Deserialize)]
pub struct ChatMember {
    /// `creator`, `administrator`, `member`, `restricted`, `left` or `kicked`, which for the bot in a private chat means
    /// that the user blocked it.
    pub status: String,
}

/// A press on a button under one of the bot's messages, which the bot answers with [`Bot::answer_callback_query`].
#[derive(Debug, Clone, Deserialize)]
pub struct CallbackQuery {
    /// The press's identifier, for the answer.
    pub id: String,
    /// Who pressed.
    pub from: User,
    /// The message the button was under.
    pub message: Option<Message>,
    /// The data of the button pressed.
    pub data: Option<String>,
}

/// A button under a message.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Button {
    /// What the button shows.
    pub text: String,
    /// What a press brings back as [`CallbackQuery::data`].
    pub data: String,
}

/// Making a button.
impl Button {
    /// A button showing `text`, whose press brings `data` back.
    pub fn new(text: impl Into<String>, data: impl Into<String>) -> Button {
        Button {
            text: text.into(),
            data: data.into(),
        }
    }
}

/// A message to send with [`Bot::send`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Outgoing<'a> {
    /// The chat it goes to.
    pub chat_id: i64,
    /// The forum topic it goes to, in a group with topics.
    pub message_thread_id: Option<i64>,
    /// Its text, at most [`MAX_MESSAGE_LENGTH`] characters; [`split`] cuts a longer one.
    pub text: &'a str,
    /// Rows of buttons under it, none by default.
    pub buttons: Vec<Vec<Button>>,
}

/// Making a message.
impl<'a> Outgoing<'a> {
    /// `text` to `chat_id`, with no topic and no buttons.
    pub fn new(chat_id: i64, text: &'a str) -> Outgoing<'a> {
        Outgoing {
            chat_id,
            message_thread_id: None,
            text,
            buttons: Vec::new(),
        }
    }

    /// The same message, to the forum topic `id`.
    pub fn thread(mut self, id: i64) -> Outgoing<'a> {
        self.message_thread_id = Some(id);
        self
    }

    /// The same message, with `rows` of buttons under it.
    pub fn buttons(mut self, rows: Vec<Vec<Button>>) -> Outgoing<'a> {
        self.buttons = rows;
        self
    }
}

/// A command read from a message's text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Command {
    /// Its name, in lower case, without the `/` and without an `@` and the bot's name after it.
    pub name: String,
    /// The words after it.
    pub arguments: Vec<String>,
}

/// Reading a command.
impl Command {
    /// `/start abc`, `/log@example_bot 5` or plain `log 5` as a name and its arguments; none for a text without words or
    /// with only a `/`.
    pub fn parse(text: &str) -> Option<Command> {
        let mut words = text.split_whitespace();
        let first = words.next()?.to_lowercase();
        let name = first.strip_prefix('/').unwrap_or(&first);
        let name = name.split_once('@').map_or(name, |(name, _)| name);
        if name.is_empty() {
            return None;
        }
        Some(Command {
            name: name.to_owned(),
            arguments: words.map(str::to_owned).collect(),
        })
    }
}

/// A bot, named by its API's address and its token; every call opens a connection of its own.
#[derive(Debug, Clone)]
pub struct Bot {
    /// The Bot API's address, `https://api.telegram.org`, or a fake server's in tests.
    api_url: String,
    /// The bot's token, a secret that no error shows.
    token: String,
}

/// The Bot API's calls these programs make.
impl Bot {
    /// The bot with `token` at the API at `api_url`, given without a final `/`.
    pub fn new(api_url: impl Into<String>, token: impl Into<String>) -> Bot {
        Bot {
            api_url: api_url.into(),
            token: token.into(),
        }
    }

    /// `getMe`: the bot's own user, whose `username` makes its links.
    pub fn get_me(&self) -> Result<User, ApiError> {
        let body = self.call("getMe", &[], TIMEOUT)?;
        result(&body)
    }

    /// `sendMessage`, with the form's fields `chat_id`, `message_thread_id` when set, `text`, and `reply_markup` when the
    /// message has buttons, in that order.
    pub fn send(&self, message: &Outgoing<'_>) -> Result<(), ApiError> {
        let chat_id = message.chat_id.to_string();
        let thread_id = message.message_thread_id.map(|id| id.to_string());
        let markup = (!message.buttons.is_empty()).then(|| {
            let keyboard = Keyboard {
                inline_keyboard: message
                    .buttons
                    .iter()
                    .map(|row| {
                        row.iter()
                            .map(|button| KeyboardButton {
                                text: &button.text,
                                callback_data: &button.data,
                            })
                            .collect()
                    })
                    .collect(),
            };
            json(&keyboard)
        });
        let mut form = vec![("chat_id", chat_id.as_str())];
        if let Some(thread_id) = &thread_id {
            form.push(("message_thread_id", thread_id));
        }
        form.push(("text", message.text));
        if let Some(markup) = &markup {
            form.push(("reply_markup", markup));
        }
        self.call("sendMessage", &form, TIMEOUT).map(|_| ())
    }

    /// `getUpdates` by long polling: the updates from `offset` on, of the kinds in `allowed`, waiting up to
    /// `wait_seconds` for one, so that the call may take that plus [`TIMEOUT`]. An offset confirms every earlier update.
    pub fn updates(
        &self,
        offset: i64,
        wait_seconds: u64,
        allowed: &[&str],
    ) -> Result<Vec<Update>, ApiError> {
        let offset = offset.to_string();
        let wait = wait_seconds.to_string();
        let allowed = json(&allowed);
        let form = [
            ("offset", offset.as_str()),
            ("timeout", wait.as_str()),
            ("allowed_updates", allowed.as_str()),
        ];
        let timeout = TIMEOUT + Duration::from_secs(wait_seconds);
        let body = self.call("getUpdates", &form, timeout)?;
        result(&body)
    }

    /// `answerCallbackQuery`: ends a button press's waiting, showing `text` when given.
    pub fn answer_callback_query(&self, id: &str, text: Option<&str>) -> Result<(), ApiError> {
        let mut form = vec![("callback_query_id", id)];
        if let Some(text) = text {
            form.push(("text", text));
        }
        self.call("answerCallbackQuery", &form, TIMEOUT).map(|_| ())
    }

    /// `setMyCommands`: the menu of `(command, description)` pairs, for every chat, or for the chat `chat_id` alone.
    pub fn set_my_commands(
        &self,
        commands: &[(&str, &str)],
        chat_id: Option<i64>,
    ) -> Result<(), ApiError> {
        let commands = json(
            &commands
                .iter()
                .map(|(command, description)| BotCommand {
                    command,
                    description,
                })
                .collect::<Vec<_>>(),
        );
        let scope = chat_id.map(|chat_id| {
            json(&Scope {
                kind: "chat",
                chat_id,
            })
        });
        let mut form = vec![("commands", commands.as_str())];
        if let Some(scope) = &scope {
            form.push(("scope", scope));
        }
        self.call("setMyCommands", &form, TIMEOUT).map(|_| ())
    }

    /// Posts `form` to `method` and gives the body of a 200 answer, waiting at most `timeout`; the token is taken out of
    /// every error, an echo of it in a refusal's body included. TLS is rustls with its `ring` provider, given to ureq
    /// here, so that no program using this crate needs aws-lc-rs.
    fn call(
        &self,
        method: &str,
        form: &[(&str, &str)],
        timeout: Duration,
    ) -> Result<String, ApiError> {
        let tls = TlsConfig::builder()
            .provider(TlsProvider::Rustls)
            .unversioned_rustls_crypto_provider(Arc::new(rustls::crypto::ring::default_provider()))
            .build();
        let agent: Agent = Agent::config_builder()
            .timeout_global(Some(timeout))
            .http_status_as_error(false)
            .tls_config(tls)
            .build()
            .into();
        let url = format!("{}/bot{}/{method}", self.api_url, self.token);
        let hide_token = |error: String| error.replace(&self.token, "<bot_token>");
        let mut response = agent
            .post(&url)
            .send_form(form.iter().copied())
            .map_err(|error| ApiError::Transport(hide_token(error.to_string())))?;
        let status = response.status().as_u16();
        let body = response.body_mut().read_to_string();
        match (status, body) {
            (200, Ok(body)) => Ok(body),
            (200, Err(error)) => Err(ApiError::Transport(hide_token(error.to_string()))),
            (status, body) => {
                let body = hide_token(body.unwrap_or_default());
                let retry_after = serde_json::from_str::<Refusal>(&body)
                    .ok()
                    .and_then(|refusal| refusal.parameters)
                    .and_then(|parameters| parameters.retry_after);
                Err(ApiError::Rejected {
                    status,
                    body,
                    retry_after,
                })
            }
        }
    }
}

/// A successful answer's envelope.
#[derive(Deserialize)]
struct Answer<T> {
    /// What the call gives.
    result: T,
}

/// A refusal's envelope, as far as its parameters.
#[derive(Deserialize)]
struct Refusal {
    /// What Telegram adds to some refusals.
    parameters: Option<RefusalParameters>,
}

/// The parameters of a refusal.
#[derive(Deserialize)]
struct RefusalParameters {
    /// For flood control, the seconds to wait.
    retry_after: Option<u64>,
}

/// `reply_markup`'s inline keyboard.
#[derive(Serialize)]
struct Keyboard<'a> {
    /// Its rows of buttons.
    inline_keyboard: Vec<Vec<KeyboardButton<'a>>>,
}

/// One button of an inline keyboard.
#[derive(Serialize)]
struct KeyboardButton<'a> {
    /// What it shows.
    text: &'a str,
    /// What its press brings back.
    callback_data: &'a str,
}

/// One entry of a command menu.
#[derive(Serialize)]
struct BotCommand<'a> {
    /// The command, without the `/`.
    command: &'a str,
    /// What the menu says of it.
    description: &'a str,
}

/// The chats a command menu is for.
#[derive(Serialize)]
struct Scope<'a> {
    /// Telegram's type of scope, `chat` here.
    #[serde(rename = "type")]
    kind: &'a str,
    /// The chat.
    chat_id: i64,
}

/// The `result` of a successful answer's body, or [`ApiError::Invalid`].
fn result<T: for<'de> Deserialize<'de>>(body: &str) -> Result<T, ApiError> {
    serde_json::from_str::<Answer<T>>(body)
        .map(|answer| answer.result)
        .map_err(|error| ApiError::Invalid(error.to_string()))
}

/// `value` as JSON, for a form's field.
fn json<T: Serialize + ?Sized>(value: &T) -> String {
    serde_json::to_string(value).unwrap_or_default()
}

/// `text` in pieces of at most `limit` characters, not bytes: each cut at the last line end within the limit, else at the
/// last space, else after `limit` characters. The line end or space at a cut is dropped, and nothing else is.
pub fn split(text: &str, limit: usize) -> Vec<String> {
    let limit = limit.max(1);
    let mut pieces = Vec::new();
    let mut rest = text;
    while !rest.is_empty() {
        let Some((end, _)) = rest.char_indices().nth(limit) else {
            pieces.push(rest.to_owned());
            break;
        };
        let window = &rest[..end];
        let separator = window
            .rfind('\n')
            .filter(|&at| at > 0)
            .or_else(|| window.rfind(' ').filter(|&at| at > 0));
        match separator {
            Some(at) => {
                pieces.push(rest[..at].to_owned());
                rest = &rest[at + 1..];
            }
            None => {
                pieces.push(window.to_owned());
                rest = &rest[end..];
            }
        }
    }
    pieces
}

/// `https://t.me/<bot_username>?start=<parameter>`, which sends the bot `/start <parameter>` from the chat of whoever
/// opens it; none when `parameter` is empty, longer than [`MAX_START_PARAMETER`] or holds a character other than
/// `A-Z`, `a-z`, `0-9`, `_` and `-`, which Telegram refuses, or when `bot_username` is no user name.
pub fn deep_link(bot_username: &str, parameter: &str) -> Option<String> {
    let name = |c: char| c.is_ascii_alphanumeric() || c == '_';
    let start = |c: char| c.is_ascii_alphanumeric() || c == '_' || c == '-';
    let valid_bot = !bot_username.is_empty() && bot_username.chars().all(name);
    let valid_parameter = !parameter.is_empty()
        && parameter.len() <= MAX_START_PARAMETER
        && parameter.chars().all(start);
    (valid_bot && valid_parameter).then(|| format!("https://t.me/{bot_username}?start={parameter}"))
}
