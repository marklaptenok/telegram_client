use telegram_client::testing::FakeApi;
use telegram_client::{ApiError, Bot, Button, Outgoing};

const TOKEN: &str = "123456:secret-token";

fn bot(api: &FakeApi) -> Bot {
    Bot::new(api.url(), TOKEN)
}

fn pairs(fields: &[(&str, &str)]) -> Vec<(String, String)> {
    fields
        .iter()
        .map(|(key, value)| ((*key).to_owned(), (*value).to_owned()))
        .collect()
}

#[test]
fn a_message_is_posted_to_send_message() {
    let api = FakeApi::start();
    let text = "https://laptenoklabs.com/ru: HTTP 503 & 50% + more, и по-русски";
    bot(&api).send(&Outgoing::new(42, text)).unwrap();
    let requests = api.requests();
    assert_eq!(requests.len(), 1);
    assert_eq!(requests[0].path, format!("/bot{TOKEN}/sendMessage"));
    assert_eq!(requests[0].method, "sendMessage");
    assert_eq!(
        requests[0].form,
        pairs(&[("chat_id", "42"), ("text", text)])
    );
}

#[test]
fn a_topic_and_buttons_go_with_the_message() {
    let api = FakeApi::start();
    let message = Outgoing::new(-100, "Commenters").thread(7).buttons(vec![
        vec![Button::new("Remove Ada", "remove:1")],
        vec![Button::new("Remove Ben", "remove:2")],
    ]);
    bot(&api).send(&message).unwrap();
    assert_eq!(
        api.requests()[0].form,
        pairs(&[
            ("chat_id", "-100"),
            ("message_thread_id", "7"),
            ("text", "Commenters"),
            (
                "reply_markup",
                r#"{"inline_keyboard":[[{"text":"Remove Ada","callback_data":"remove:1"}],[{"text":"Remove Ben","callback_data":"remove:2"}]]}"#
            ),
        ])
    );
}

#[test]
fn a_refusal_is_an_error_without_the_token() {
    let api = FakeApi::start();
    api.reply(
        "sendMessage",
        403,
        r#"{"ok":false,"error_code":403,"description":"Forbidden: bot was blocked by the user"}"#,
    );
    let error = bot(&api).send(&Outgoing::new(42, "hello")).unwrap_err();
    assert!(
        matches!(
            error,
            ApiError::Rejected {
                status: 403,
                retry_after: None,
                ..
            }
        ),
        "{error:?}"
    );
    assert!(error.to_string().contains("blocked"), "{error}");
    assert!(!error.to_string().contains(TOKEN), "{error}");
}

#[test]
fn a_token_echoed_in_an_answer_is_hidden() {
    let api = FakeApi::start();
    api.reply(
        "sendMessage",
        401,
        &format!(r#"{{"ok":false,"error_code":401,"description":"Unauthorized: bot{TOKEN}"}}"#),
    );
    let error = bot(&api).send(&Outgoing::new(42, "hello")).unwrap_err();
    assert!(!error.to_string().contains(TOKEN), "{error}");
    assert!(error.to_string().contains("bot<bot_token>"), "{error}");
}

#[test]
fn flood_control_says_how_long_to_wait() {
    let api = FakeApi::start();
    api.reply(
        "sendMessage",
        429,
        r#"{"ok":false,"error_code":429,"description":"Too Many Requests: retry after 7","parameters":{"retry_after":7}}"#,
    );
    let error = bot(&api).send(&Outgoing::new(42, "hello")).unwrap_err();
    assert!(
        matches!(
            error,
            ApiError::Rejected {
                status: 429,
                retry_after: Some(7),
                ..
            }
        ),
        "{error:?}"
    );
}

#[test]
fn an_unreachable_api_is_an_error_without_the_token() {
    let address = {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        listener.local_addr().unwrap()
    };
    let error = Bot::new(format!("http://{address}"), TOKEN)
        .send(&Outgoing::new(42, "hello"))
        .unwrap_err();
    assert!(matches!(error, ApiError::Transport(_)), "{error:?}");
    assert!(!error.to_string().contains(TOKEN), "{error}");
}

#[test]
fn a_malformed_api_url_is_an_error_without_the_token() {
    let error = Bot::new("not a url", TOKEN)
        .send(&Outgoing::new(42, "hello"))
        .unwrap_err();
    assert!(matches!(error, ApiError::Transport(_)), "{error:?}");
    assert!(!error.to_string().contains(TOKEN), "{error}");
}

#[test]
fn updates_are_fetched_from_the_offset_by_long_polling() {
    let api = FakeApi::start();
    api.reply(
        "getUpdates",
        200,
        r#"{"ok":true,"result":[
            {"update_id":10,"message":{"message_id":1,"chat":{"id":42,"type":"supergroup"},"date":1000000005,"message_thread_id":7,"text":"log 2","from":{"id":5,"is_bot":false,"first_name":"Mark","username":"marklaptenok"}}},
            {"update_id":11,"channel_post":{"message_id":2,"chat":{"id":-100,"type":"channel"},"date":1000000006,"text":"log 1"}},
            {"update_id":12,"edited_message":{"message_id":1,"chat":{"id":42,"type":"supergroup"},"date":1000000005,"text":"log 3"}},
            {"update_id":13,"my_chat_member":{"chat":{"id":77,"type":"private"},"from":{"id":77,"is_bot":false,"first_name":"Ada"},"date":1000000007,"old_chat_member":{"status":"member","user":{"id":1,"is_bot":true,"first_name":"Bot"}},"new_chat_member":{"status":"kicked","user":{"id":1,"is_bot":true,"first_name":"Bot"}}}},
            {"update_id":14,"callback_query":{"id":"cb1","from":{"id":5,"is_bot":false,"first_name":"Mark"},"message":{"message_id":9,"chat":{"id":42,"type":"private"},"date":1000000008,"text":"Commenters"},"data":"remove:1"}}
        ]}"#,
    );
    let received = bot(&api)
        .updates(
            9,
            0,
            &[
                "message",
                "channel_post",
                "my_chat_member",
                "callback_query",
            ],
        )
        .unwrap();
    assert_eq!(
        received
            .iter()
            .map(|update| update.update_id)
            .collect::<Vec<_>>(),
        [10, 11, 12, 13, 14]
    );
    let message = received[0].message.as_ref().unwrap();
    assert_eq!(
        (message.message_id, message.chat.id, message.date),
        (1, 42, 1_000_000_005)
    );
    assert_eq!(message.message_thread_id, Some(7));
    assert_eq!(message.text.as_deref(), Some("log 2"));
    let from = message.from.as_ref().unwrap();
    assert_eq!(
        (from.id, from.username.as_deref()),
        (5, Some("marklaptenok"))
    );
    let post = received[1].channel_post.as_ref().unwrap();
    assert_eq!((post.chat.id, post.from.is_none()), (-100, true));
    assert!(received[2].message.is_none() && received[2].channel_post.is_none());
    let member = received[3].my_chat_member.as_ref().unwrap();
    assert_eq!(
        (member.chat.id, member.new_chat_member.status.as_str()),
        (77, "kicked")
    );
    let pressed = received[4].callback_query.as_ref().unwrap();
    assert_eq!(
        (pressed.id.as_str(), pressed.data.as_deref()),
        ("cb1", Some("remove:1"))
    );
    assert_eq!(
        pressed.message.as_ref().map(|message| message.chat.id),
        Some(42)
    );
    let request = &api.requests()[0];
    assert_eq!(request.path, format!("/bot{TOKEN}/getUpdates"));
    assert_eq!(
        request.form,
        pairs(&[
            ("offset", "9"),
            ("timeout", "0"),
            (
                "allowed_updates",
                r#"["message","channel_post","my_chat_member","callback_query"]"#
            ),
        ])
    );
}

#[test]
fn an_unreadable_answer_is_invalid() {
    let api = FakeApi::start();
    api.reply("getUpdates", 200, "not json");
    let error = bot(&api).updates(0, 0, &["message"]).unwrap_err();
    assert!(matches!(error, ApiError::Invalid(_)), "{error:?}");
}

#[test]
fn a_conflicting_poll_is_refused_without_the_token() {
    let api = FakeApi::start();
    api.reply(
        "getUpdates",
        409,
        r#"{"ok":false,"error_code":409,"description":"Conflict: can't use getUpdates method while webhook is active"}"#,
    );
    let error = bot(&api).updates(0, 0, &["message"]).unwrap_err();
    assert!(
        matches!(error, ApiError::Rejected { status: 409, .. }),
        "{error:?}"
    );
    assert!(error.to_string().contains("webhook"), "{error}");
    assert!(!error.to_string().contains(TOKEN), "{error}");
}

#[test]
fn queued_answers_come_before_the_standing_one() {
    let api = FakeApi::start();
    api.queue(
        "getUpdates",
        200,
        r#"{"ok":true,"result":[{"update_id":1}]}"#,
    );
    let bot = bot(&api);
    assert_eq!(bot.updates(0, 0, &["message"]).unwrap().len(), 1);
    assert!(bot.updates(2, 0, &["message"]).unwrap().is_empty());
}

#[test]
fn the_bot_knows_its_name() {
    let api = FakeApi::start();
    api.reply(
        "getMe",
        200,
        r#"{"ok":true,"result":{"id":1,"is_bot":true,"first_name":"Digests","username":"collaboartive_bot"}}"#,
    );
    let me = bot(&api).get_me().unwrap();
    assert_eq!(
        (me.id, me.is_bot, me.username.as_deref()),
        (1, true, Some("collaboartive_bot"))
    );
    assert_eq!(api.requests()[0].method, "getMe");
}

#[test]
fn a_button_press_is_answered() {
    let api = FakeApi::start();
    bot(&api)
        .answer_callback_query("cb1", Some("Removed"))
        .unwrap();
    let request = &api.requests()[0];
    assert_eq!(request.method, "answerCallbackQuery");
    assert_eq!(
        request.form,
        pairs(&[("callback_query_id", "cb1"), ("text", "Removed")])
    );
}

#[test]
fn commands_are_set_for_one_chat_or_for_all() {
    let api = FakeApi::start();
    let bot = bot(&api);
    bot.set_my_commands(&[("stop", "End the digests")], None)
        .unwrap();
    bot.set_my_commands(
        &[
            ("stop", "End the digests"),
            ("commenters", "Who gets digests"),
        ],
        Some(42),
    )
    .unwrap();
    let requests = api.requests();
    assert_eq!(requests[0].method, "setMyCommands");
    assert_eq!(
        requests[0].form,
        pairs(&[(
            "commands",
            r#"[{"command":"stop","description":"End the digests"}]"#
        )])
    );
    assert_eq!(
        requests[1].form,
        pairs(&[
            (
                "commands",
                r#"[{"command":"stop","description":"End the digests"},{"command":"commenters","description":"Who gets digests"}]"#
            ),
            ("scope", r#"{"type":"chat","chat_id":42}"#),
        ])
    );
}

#[test]
fn an_https_call_reaches_tls_with_a_provider() {
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let address = listener.local_addr().unwrap();
    std::thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            drop(stream);
        }
    });
    let bot = Bot::new(format!("https://{address}"), "123:secret");
    let answer = std::panic::catch_unwind(|| bot.get_me());
    match answer {
        Ok(Err(ApiError::Transport(error))) => {
            assert!(!error.contains("CryptoProvider"), "{error}");
            assert!(!error.contains("123:secret"), "{error}");
        }
        Ok(other) => panic!("not a transport error: {other:?}"),
        Err(_) => panic!("the call panicked, as without a TLS provider"),
    }
}
