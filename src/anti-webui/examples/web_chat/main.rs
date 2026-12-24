//! A chat with itself, as a program in a browser and on the desktop from the same code. See
//! `docs/design/42-platform-web.md`.
//!
//! `src/anti-webui/examples/web_chat/build.sh` makes the page in `target/web/web_chat`, and
//! `cargo run --release -p anti-webui --example web_chat` opens it as a window.

use anti_webui::prelude::*;

const CHANNELS: [&str; 4] = ["general", "雑談", "rust", "random"];

#[derive(Clone, PartialEq)]
struct Message {
    id: usize,
    from: &'static str,
    text: String,
}

/// Something to scroll through.
fn history(channel: usize) -> Vec<Message> {
    let lines = [
        ("Aoi", "おはようございます！今日もよろしくお願いします 🎉"),
        ("Ren", "Good morning! The build is green again ✅"),
        (
            "Aoi",
            "ブラウザでもそのまま動くんですね。インストールしなくて良いのは便利です。",
        ),
        (
            "Mio",
            "The same code draws this page and the window on my desktop 🖥️",
        ),
        (
            "Ren",
            "昨日の件、もう少し調べてみます。長い文章は幅に合わせて折り返されて、途中で English が混ざっても大丈夫です。",
        ),
        ("Mio", "了解です 👍 1, 2, 3… → done"),
    ];
    let message = |id: usize| {
        let (from, text) = lines[(id + channel) % lines.len()];
        let text = text.to_owned();
        Message { id, from, text }
    };
    (0..60).map(message).collect()
}

fn channel_row(i: usize, current: Signal<usize>) -> Div {
    quiet_button(format!("# {}", CHANNELS[i]))
        .justify_start()
        .dyn_style(move |s| {
            if current.get() == i {
                s.bg(theme().selected)
            } else {
                s
            }
        })
        .on_click(move |_| current.set(i))
}

fn message_row(message: Message, messages: Signal<Vec<Message>>) -> Div {
    let id = message.id;
    let quoted = message.text.clone();
    let row = div()
        .flex()
        .flex_row()
        .gap(10.0)
        .px(16.0)
        .py(6.0)
        .child(avatar(message.from))
        .child(
            div()
                .flex()
                .flex_col()
                .flex_1()
                .min_w(0.0)
                .child(text(message.from).font_weight(FontWeight(600)))
                .child(text(message.text)),
        );
    context_menu(
        row,
        vec![
            menu_item("Repeat")
                .on_click(move || say(messages, quoted.clone()))
                .into(),
            menu_separator(),
            menu_item("Delete")
                .on_click(move || messages.update(|m| m.retain(|m| m.id != id)))
                .into(),
        ],
    )
}

fn say(messages: Signal<Vec<Message>>, text: String) {
    messages.update(|m| {
        let id = m.last().map_or(0, |m| m.id + 1);
        let from = "You";
        m.push(Message { id, from, text });
    });
}

fn app() -> Div {
    let current = signal(0usize);
    let channels: Vec<_> = (0..CHANNELS.len()).map(|i| signal(history(i))).collect();
    let messages = move || channels[current.get()];
    let draft = signal(String::new());
    let dark = signal(true);
    let list = node_ref();
    effect(move || {
        set_theme(if dark.get() {
            Theme::dark()
        } else {
            Theme::light()
        })
    });
    // What is new shows.
    effect({
        let messages = messages.clone();
        move || {
            messages().get();
            list.get();
            list.scroll_to_after_layout(0, i32::MAX);
        }
    });
    page().child(
        div()
            .flex()
            .flex_row()
            .size_full()
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(2.0)
                    .p(8.0)
                    .w(180.0)
                    .children((0..CHANNELS.len()).map(move |i| channel_row(i, current)))
                    .child(div().flex_1())
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap(8.0)
                            .child(switch(dark))
                            .child(label("Dark")),
                    ),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_w(0.0)
                    .child(
                        scroll_view()
                            .node_ref(list)
                            .flex_1()
                            .min_h(0.0)
                            .child(for_each(
                                {
                                    let messages = messages.clone();
                                    move || {
                                        let (channel, list) = (current.get(), messages());
                                        let row = |m| (channel, list, m);
                                        list.get().into_iter().map(row).collect()
                                    }
                                },
                                // The numbers alone are the same in every channel, whose rows
                                // would then stay.
                                |(channel, _, m)| (*channel, m.id),
                                |(_, list, m)| message_row(m, list),
                            )),
                    )
                    .child(
                        div().p(12.0).child(
                            text_field(draft).placeholder("Message").w_full().on_submit(
                                move |text| {
                                    if !text.trim().is_empty() {
                                        say(untrack(&messages), text.to_owned());
                                        draft.set(String::new());
                                    }
                                },
                            ),
                        ),
                    ),
            ),
    )
}

fn main() {
    App::new()
        .title("Chat")
        .size(900, 640)
        .web_fonts("fonts/noto-sans-jp/index.css")
        .web_fonts("fonts/noto-sans-mono/index.css")
        .web_fonts("fonts/twemoji/twemoji.css")
        .run(app)
        .unwrap();
}
