//! Input handling tests driven through `Ui` with synthetic events.

use anti_webui_core::Ui;
use anti_webui_core::event::*;
use anti_webui_core::geometry::{PointF, RectI, Scale, SizeI};
use anti_webui_core::platform::PlatformRequest;
use anti_webui_core::prelude::*;
use anti_webui_core::scene::Primitive;
use anti_webui_core::text::selection;
use anti_webui_core::time::Instant;
use anti_webui_core::tree::with_doc;

fn mount<V: IntoView>(scale: Scale, f: impl FnOnce() -> V) -> Ui {
    let mut ui = Ui::new(f);
    ui.handle_event(WindowEvent::Resized {
        size: SizeI::new(600, 400),
        scale,
    });
    ui.handle_event(WindowEvent::Focused(true));
    ui.update();
    ui
}

fn press(ui: &mut Ui, p: PointF, time: u32) {
    ui.handle_event(WindowEvent::PointerButton {
        position: p,
        button: PointerButton::Primary,
        pressed: true,
        modifiers: Modifiers::default(),
        time,
    });
}

fn release(ui: &mut Ui, p: PointF, time: u32) {
    ui.handle_event(WindowEvent::PointerButton {
        position: p,
        button: PointerButton::Primary,
        pressed: false,
        modifiers: Modifiers::default(),
        time,
    });
}

fn move_to(ui: &mut Ui, p: PointF) {
    ui.handle_event(WindowEvent::PointerMoved {
        position: p,
        modifiers: Modifiers::default(),
    });
}

fn key(ui: &mut Ui, key: Key, text: Option<&str>, modifiers: Modifiers) {
    ui.handle_event(WindowEvent::Key(KeyEvent {
        key: key.clone(),
        text: text.map(Into::into),
        modifiers,
        pressed: true,
        repeat: false,
    }));
    ui.handle_event(WindowEvent::Key(KeyEvent {
        key,
        text: None,
        modifiers,
        pressed: false,
        repeat: false,
    }));
    ui.update();
}

fn typ(ui: &mut Ui, s: &str) {
    for c in s.chars() {
        key(
            ui,
            Key::Character(c.to_string()),
            Some(&c.to_string()),
            Modifiers::default(),
        );
    }
}

fn named(ui: &mut Ui, k: NamedKey, modifiers: Modifiers) {
    key(ui, Key::Named(k), None, modifiers);
}

const CTRL: Modifiers = Modifiers::PRIMARY;
const SHIFT: Modifiers = Modifiers {
    shift: true,
    ctrl: false,
    alt: false,
    logo: false,
};

fn at(r: RectI, fx: f32, fy: f32) -> PointF {
    PointF::new(
        r.x as f32 + r.width as f32 * fx,
        r.y as f32 + r.height as f32 * fy,
    )
}

fn selected() -> String {
    with_doc(|d| {
        d.state
            .selection
            .map(|s| selection::selected_text(d, &s))
            .unwrap_or_default()
    })
}

#[test]
fn drag_selects_across_elements() {
    let a = node_ref();
    let b = node_ref();
    let mut ui = mount(Scale(150), move || {
        div()
            .flex()
            .flex_col()
            .gap(20.0)
            .p(10.0)
            .child(div().node_ref(a).child(text("First paragraph here")))
            .child(div().node_ref(b).child(text("Second paragraph there")))
    });
    let (ra, rb) = (a.rect().unwrap(), b.rect().unwrap());
    press(&mut ui, at(ra, 0.0, 0.5), 0);
    // Drag through the gap and past the end of the second paragraph.
    move_to(
        &mut ui,
        PointF::new(ra.x as f32 + 5.0, (ra.bottom() + rb.y) as f32 / 2.0),
    );
    move_to(&mut ui, PointF::new(590.0, rb.y as f32 + 2.0));
    release(&mut ui, PointF::new(590.0, rb.y as f32 + 2.0), 10);
    assert_eq!(selected(), "First paragraph here\nSecond paragraph there");
    let reqs = ui.take_requests();
    assert!(reqs.iter().any(|r| matches!(r, PlatformRequest::SetClipboard { kind: ClipboardKind::Primary, text } if text.starts_with("First"))));

    // Ctrl+C copies to the clipboard.
    key(&mut ui, Key::Character("c".into()), None, CTRL);
    let reqs = ui.take_requests();
    assert!(reqs.iter().any(|r| matches!(
        r,
        PlatformRequest::SetClipboard {
            kind: ClipboardKind::Clipboard,
            ..
        }
    )));

    // Selecting backwards from the middle of the second paragraph into the first works too.
    let in_second = PointF::new(rb.x as f32 + 40.0, rb.y as f32 + rb.height as f32 / 2.0);
    let in_first = PointF::new(ra.x as f32 + 40.0, ra.y as f32 + ra.height as f32 / 2.0);
    // Pressing the selection could drag it, so it's cleared first.
    press(&mut ui, in_second, 1000);
    release(&mut ui, in_second, 1005);
    press(&mut ui, in_second, 2000);
    move_to(&mut ui, in_first);
    release(&mut ui, in_first, 2010);
    let s = selected();
    let (first, second) = s.split_once('\n').expect("selection spans both paragraphs");
    assert!(
        "First paragraph here".ends_with(first) && !first.is_empty() && first.len() < 20,
        "{s:?}"
    );
    assert!(
        "Second paragraph there".starts_with(second) && !second.is_empty() && second.len() < 22,
        "{s:?}"
    );
}

#[test]
fn double_and_triple_click() {
    let a = node_ref();
    let mut ui = mount(Scale(120), move || {
        div()
            .p(10.0)
            .child(div().node_ref(a).child(text("alpha beta gamma")))
    });
    let r = a.rect().unwrap();
    // Inside "beta": the text starts at the left edge of the block.
    let p = PointF::new(r.x as f32 + 52.0, r.y as f32 + r.height as f32 / 2.0);
    press(&mut ui, p, 0);
    release(&mut ui, p, 5);
    press(&mut ui, p, 100);
    release(&mut ui, p, 105);
    assert_eq!(selected().trim(), "beta");
    press(&mut ui, p, 200);
    release(&mut ui, p, 205);
    assert_eq!(selected(), "alpha beta gamma");
}

#[test]
fn japanese_double_click_selects_a_word() {
    let a = node_ref();
    let mut ui = mount(Scale(120), move || {
        div()
            .p(10.0)
            .child(div().node_ref(a).child(text("日本語の文章を選択する")))
    });
    let r = a.rect().unwrap();
    let p = at(r, 0.1, 0.5);
    press(&mut ui, p, 0);
    release(&mut ui, p, 5);
    press(&mut ui, p, 50);
    release(&mut ui, p, 55);
    let s = selected();
    assert!(
        !s.is_empty() && s.chars().count() < 11,
        "dictionary-based word expected, got {s:?}"
    );
}

#[test]
fn text_input_editing() {
    let field = node_ref();
    let value = signal(String::new());
    let submitted = signal(String::new());
    let mut ui = mount(Scale(180), move || {
        div().p(10.0).child(
            text_input()
                .w(300.0)
                .node_ref(field)
                .value(value)
                .on_submit(move |s| submitted.set(s.to_owned())),
        )
    });
    let r = field.rect().unwrap();
    press(&mut ui, at(r, 0.5, 0.5), 0);
    release(&mut ui, at(r, 0.5, 0.5), 5);
    ui.update();
    typ(&mut ui, "hello world");
    assert_eq!(value.get(), "hello world");

    named(&mut ui, NamedKey::Backspace, Modifiers::WORD);
    assert_eq!(value.get(), "hello ");
    named(&mut ui, NamedKey::Home, Modifiers::default());
    typ(&mut ui, ">");
    assert_eq!(value.get(), ">hello ");
    named(&mut ui, NamedKey::End, SHIFT);
    typ(&mut ui, "X");
    assert_eq!(value.get(), ">X");
    key(&mut ui, Key::Character("z".into()), None, CTRL);
    assert_eq!(value.get(), ">hello ");
    key(&mut ui, Key::Character("a".into()), None, CTRL);
    named(&mut ui, NamedKey::Delete, Modifiers::default());
    assert_eq!(value.get(), "");

    // External changes flow back into the field.
    value.set("from signal".into());
    ui.update();
    named(&mut ui, NamedKey::End, Modifiers::default());
    typ(&mut ui, "!");
    assert_eq!(value.get(), "from signal!");
    named(&mut ui, NamedKey::Enter, Modifiers::default());
    assert_eq!(submitted.get(), "from signal!");
}

#[test]
fn ime_preedit_and_commit() {
    let field = node_ref();
    let value = signal(String::from("ab"));
    let mut ui = mount(Scale(150), move || {
        div()
            .p(10.0)
            .child(text_area().w(300.0).node_ref(field).value(value))
    });
    let r = field.rect().unwrap();
    press(&mut ui, at(r, 0.9, 0.2), 0);
    release(&mut ui, at(r, 0.9, 0.2), 5);
    ui.update();
    let reqs = ui.take_requests();
    let ime = reqs.iter().rev().find_map(|r| match r {
        PlatformRequest::SetIme(s) => Some(s.clone()),
        _ => None,
    });
    let ime = ime.expect("IME enabled on focus").expect("state");
    assert_eq!(ime.surrounding, "ab");
    assert_eq!(ime.cursor, 2);
    assert!(ime.multiline);

    ui.handle_event(WindowEvent::Ime(ImeUpdate {
        preedit: Some(("にほん".into(), Some((0, 9)))),
        ..Default::default()
    }));
    ui.update();
    // Pre-edit text is shown but not committed to the value.
    assert_eq!(value.get(), "ab");
    let display = with_doc(|d| {
        d.get(field.get().unwrap())
            .unwrap()
            .edit()
            .unwrap()
            .display_text()
    });
    assert_eq!(display, "abにほん");

    ui.handle_event(WindowEvent::Ime(ImeUpdate {
        commit: Some("日本".into()),
        ..Default::default()
    }));
    ui.update();
    assert_eq!(value.get(), "ab日本");
    let reqs = ui.take_requests();
    let ime = reqs
        .iter()
        .rev()
        .find_map(|r| match r {
            PlatformRequest::SetIme(Some(s)) => Some(s.clone()),
            _ => None,
        })
        .unwrap();
    assert_eq!(ime.cursor, "ab日本".len());

    // Clicking elsewhere blurs the field and disables the IME.
    press(&mut ui, PointF::new(590.0, 390.0), 1000);
    release(&mut ui, PointF::new(590.0, 390.0), 1005);
    ui.update();
    let reqs = ui.take_requests();
    assert!(
        reqs.iter()
            .any(|r| matches!(r, PlatformRequest::SetIme(None)))
    );
}

#[test]
fn a_password_shows_as_dots_edits_by_its_characters_and_isnt_copied() {
    let field = node_ref();
    let value = signal(String::new());
    let mut ui = mount(Scale(120), move || {
        div().p(10.0).child(
            text_input()
                .w(300.0)
                .node_ref(field)
                .value(value)
                .purpose(ImePurpose::Password),
        )
    });
    let r = field.rect().unwrap();
    press(&mut ui, at(r, 0.5, 0.5), 0);
    release(&mut ui, at(r, 0.5, 0.5), 5);
    ui.update();
    typ(&mut ui, "pässwörd");
    assert_eq!(value.get(), "pässwörd");
    let shown = |id: anti_webui_core::tree::NodeId| {
        with_doc(|d| {
            let e = d.get(id).unwrap().edit().unwrap();
            (e.layout.layout.text_len(), e.caret_rect(2).x)
        })
    };
    let id = field.get().unwrap();
    // Laid out as one dot a character, whatever their length.
    assert_eq!(shown(id).0, 8 * '•'.len_utf8());

    // The caret goes by characters, the long ones too.
    named(&mut ui, NamedKey::Home, Modifiers::default());
    let start = shown(id).1;
    named(&mut ui, NamedKey::ArrowRight, Modifiers::default());
    named(&mut ui, NamedKey::ArrowRight, Modifiers::default());
    assert!(shown(id).1 > start);
    typ(&mut ui, "X");
    assert_eq!(value.get(), "päXsswörd");
    named(&mut ui, NamedKey::Backspace, Modifiers::default());
    named(&mut ui, NamedKey::Backspace, Modifiers::default());
    assert_eq!(value.get(), "psswörd");

    // A click at the end puts the caret after the last dot.
    press(&mut ui, at(r, 0.95, 0.5), 400);
    release(&mut ui, at(r, 0.95, 0.5), 405);
    ui.update();
    typ(&mut ui, "!");
    assert_eq!(value.get(), "psswörd!");

    ui.take_requests();
    key(&mut ui, Key::Character("a".into()), None, CTRL);
    key(&mut ui, Key::Character("c".into()), None, CTRL);
    key(&mut ui, Key::Character("x".into()), None, CTRL);
    assert!(
        !ui.take_requests()
            .iter()
            .any(|r| matches!(r, PlatformRequest::SetClipboard { .. }))
    );
    assert_eq!(value.get(), "psswörd!");
}

#[test]
fn paste_and_tab_focus() {
    let f1 = node_ref();
    let f2 = node_ref();
    let v1 = signal(String::new());
    let v2 = signal(String::new());
    let mut ui = mount(Scale(120), move || {
        div()
            .flex()
            .flex_col()
            .gap(8.0)
            .child(text_input().node_ref(f1).value(v1))
            .child(text_input().node_ref(f2).value(v2))
    });
    named(&mut ui, NamedKey::Tab, Modifiers::default());
    typ(&mut ui, "one");
    named(&mut ui, NamedKey::Tab, Modifiers::default());
    key(&mut ui, Key::Character("v".into()), None, CTRL);
    let reqs = ui.take_requests();
    assert!(
        reqs.iter()
            .any(|r| matches!(r, PlatformRequest::Paste(ClipboardKind::Clipboard)))
    );
    ui.handle_event(WindowEvent::Paste {
        kind: ClipboardKind::Clipboard,
        text: "pasted\ntext".into(),
    });
    ui.update();
    assert_eq!(v1.get(), "one");
    // Single-line inputs turn newlines into spaces.
    assert_eq!(v2.get(), "pasted text");
}

#[test]
fn buttons_click_and_keyboard_activation() {
    let count = signal(0);
    let b = node_ref();
    let mut ui = mount(Scale(120), move || {
        div().p(10.0).child(
            div()
                .node_ref(b)
                .w(80.0)
                .h(30.0)
                .focusable()
                .select_none()
                .on_click(move |_| count.update(|c| *c += 1)),
        )
    });
    let r = b.rect().unwrap();
    press(&mut ui, at(r, 0.5, 0.5), 0);
    release(&mut ui, at(r, 0.5, 0.5), 5);
    assert_eq!(count.get(), 1);
    // Released outside: no click.
    press(&mut ui, at(r, 0.5, 0.5), 1000);
    release(&mut ui, PointF::new(500.0, 300.0), 1005);
    assert_eq!(count.get(), 1);
    named(&mut ui, NamedKey::Enter, Modifiers::default());
    assert_eq!(count.get(), 2);
}

#[test]
fn keyed_list_reuses_nodes() {
    let items = signal(vec![1, 2, 3]);
    let mut ui = mount(Scale(120), move || {
        div().child(for_each(
            move || items.get(),
            |i| *i,
            |i| div().child(text(format!("item {i}"))),
        ))
    });
    let node_for = |label: &str| {
        with_doc(|d| {
            d.nodes.iter().find_map(|(id, n)| match &n.kind {
                anti_webui_core::tree::NodeKind::Text(t) if t.text == label => Some(id),
                _ => None,
            })
        })
    };
    let two = node_for("item 2").unwrap();
    items.set(vec![3, 2, 4]);
    ui.update();
    assert_eq!(node_for("item 2"), Some(two));
    assert!(node_for("item 1").is_none());
    assert!(node_for("item 4").is_some());
}

#[test]
fn release_outside_still_reaches_the_pressed_node() {
    let dragging = signal(false);
    let moves = signal(0);
    let s = node_ref();
    let mut ui = mount(Scale(120), move || {
        div().p(10.0).child(
            div()
                .node_ref(s)
                .w(100.0)
                .h(20.0)
                .select_none()
                .on_pointer_down(move |_| dragging.set(true))
                .on_pointer_move(move |_| {
                    if dragging.get_untracked() {
                        moves.update(|m| *m += 1);
                    }
                })
                .on_pointer_up(move |_| dragging.set(false)),
        )
    });
    let r = s.rect().unwrap();
    press(&mut ui, at(r, 0.5, 0.5), 0);
    assert!(dragging.get());
    // Drag far away and release there.
    move_to(&mut ui, PointF::new(500.0, 350.0));
    release(&mut ui, PointF::new(500.0, 350.0), 10);
    assert!(!dragging.get(), "pointer_up must reach the pressed node");
    // Later moves without a press no longer drag.
    let before = moves.get();
    move_to(&mut ui, PointF::new(400.0, 300.0));
    assert_eq!(moves.get(), before);

    // Losing window focus mid-drag also ends it.
    press(&mut ui, at(r, 0.5, 0.5), 1000);
    assert!(dragging.get());
    ui.handle_event(WindowEvent::Focused(false));
    assert!(!dragging.get());
}

#[test]
fn only_the_primary_button_clicks_the_others_aux_click() {
    let clicks = signal(0);
    let aux = signal(Vec::new());
    let b = node_ref();
    let mut ui = mount(Scale(120), move || {
        div().p(10.0).child(
            div()
                .node_ref(b)
                .w(80.0)
                .h(30.0)
                .on_click(move |_| clicks.update(|c| *c += 1))
                .on_aux_click(move |e| aux.update(|a| a.push(e.button))),
        )
    });
    let p = at(b.rect().unwrap(), 0.5, 0.5);
    for (i, button) in [
        PointerButton::Secondary,
        PointerButton::Middle,
        PointerButton::Primary,
    ]
    .into_iter()
    .enumerate()
    {
        for pressed in [true, false] {
            ui.handle_event(WindowEvent::PointerButton {
                position: p,
                button,
                pressed,
                modifiers: Modifiers::default(),
                time: i as u32 * 1000 + if pressed { 0 } else { 5 },
            });
        }
    }
    assert_eq!(clicks.get(), 1);
    assert_eq!(
        aux.get(),
        [Some(PointerButton::Secondary), Some(PointerButton::Middle)]
    );
}

fn middle_press(ui: &mut Ui, p: PointF) {
    ui.handle_event(WindowEvent::PointerButton {
        position: p,
        button: PointerButton::Middle,
        pressed: true,
        modifiers: Modifiers::default(),
        time: 0,
    });
    ui.handle_event(WindowEvent::PointerButton {
        position: p,
        button: PointerButton::Middle,
        pressed: false,
        modifiers: Modifiers::default(),
        time: 5,
    });
    ui.update();
}

fn has_primary_paste(requests: &[PlatformRequest]) -> bool {
    requests
        .iter()
        .any(|request| matches!(request, PlatformRequest::Paste(ClipboardKind::Primary)))
}

fn editor_fixture_with(
    scale: Scale,
    on_down: impl Fn(&PointerEvent) + 'static,
) -> (Ui, EditorRef, NodeRef, NodeRef) {
    let value = signal("hello world".to_owned());
    let other_value = signal("other".to_owned());
    let editor = editor_ref();
    let host = node_ref();
    let other = node_ref();
    let mut ui = mount(scale, move || {
        let editor_widget = text_editor()
            .value(value)
            .editor_ref(editor)
            .node_ref(host)
            .w_full()
            .on_pointer_down(on_down);
        div()
            .w_full()
            .h_full()
            .flex()
            .flex_col()
            .child(text_input().value(other_value).node_ref(other).w_full())
            .child(editor_widget)
    });
    other.focus();
    ui.update();
    assert_eq!(
        with_doc(|d| d.state.focused),
        other.get(),
        "the other field starts focused"
    );
    (ui, editor, host, other)
}

fn editor_fixture(scale: Scale, claim: Option<PointerButton>) -> (Ui, EditorRef, NodeRef, NodeRef) {
    editor_fixture_with(scale, move |event| {
        if claim.is_some_and(|button| event.button == Some(button)) {
            event.prevent_default();
        }
    })
}

fn edit_fixture(claim: Option<PointerButton>) -> (Ui, NodeRef, NodeRef) {
    let value = signal("hello world".to_owned());
    let other_value = signal("other".to_owned());
    let field = node_ref();
    let other = node_ref();
    let mut ui = mount(Scale(120), move || {
        div()
            .w_full()
            .h_full()
            .flex()
            .flex_col()
            .child(text_input().value(other_value).node_ref(other).w_full())
            .child(
                text_input()
                    .value(value)
                    .node_ref(field)
                    .w_full()
                    .on_pointer_down(move |event| {
                        if claim.is_some_and(|button| event.button == Some(button)) {
                            event.prevent_default();
                        }
                    }),
            )
    });
    other.focus();
    ui.update();
    assert_eq!(
        with_doc(|d| d.state.focused),
        other.get(),
        "the other field starts focused"
    );
    (ui, field, other)
}

fn point_whose_drag_crosses_a_character(
    editor: &EditorRef,
    rect: RectI,
    drag: f32,
) -> (PointF, usize, usize) {
    let y = rect.y as f32 + rect.height as f32 / 2.0;
    let mut x = rect.x as f32 + 1.0;
    while x + drag < rect.x as f32 + rect.width as f32 {
        let from = editor.offset_at(PointF::new(x, y));
        let to = editor.offset_at(PointF::new(x + drag, y));
        if let (Some(from), Some(to)) = (from, to)
            && from != to
        {
            return (PointF::new(x, y), from, to);
        }
        x += 1.0;
    }
    panic!("no drag of {drag} pixels crosses a character");
}

#[test]
fn a_prevented_middle_press_on_an_editor_keeps_the_caret_focus_and_clipboard() {
    let (mut ui, editor, host, other) = editor_fixture(Scale(120), Some(PointerButton::Middle));
    editor.select(1, 3);
    ui.update();
    let before = editor.with(|data| (data.anchor, data.focus));
    assert_eq!(before, Some((1, 3)));
    let _ = ui.take_requests();

    middle_press(&mut ui, at(host.rect().unwrap(), 0.5, 0.5));

    assert_eq!(
        editor.with(|data| (data.anchor, data.focus)),
        before,
        "a claimed middle press does not move the caret or collapse the selection"
    );
    assert_eq!(
        with_doc(|d| d.state.focused),
        other.get(),
        "a claimed middle press does not move focus"
    );
    assert!(
        !has_primary_paste(&ui.take_requests()),
        "a claimed middle press does not ask to paste the primary selection"
    );
}

#[test]
fn a_plain_middle_press_on_an_editor_places_the_caret_and_pastes_primary() {
    let (mut ui, editor, host, _other) = editor_fixture(Scale(120), None);
    editor.select(0, 0);
    ui.update();
    let _ = ui.take_requests();

    middle_press(&mut ui, at(host.rect().unwrap(), 0.5, 0.5));

    assert_ne!(
        editor.with(|data| (data.anchor, data.focus)),
        Some((0, 0)),
        "a plain middle press still places the caret"
    );
    assert_eq!(
        with_doc(|d| d.state.focused),
        host.get(),
        "a plain middle press still focuses the editor"
    );
    assert!(
        has_primary_paste(&ui.take_requests()),
        "a plain middle press still asks to paste the primary selection"
    );
}

#[test]
fn a_prevented_middle_press_on_an_edit_keeps_the_caret_focus_and_clipboard() {
    let (mut ui, field, other) = edit_fixture(Some(PointerButton::Middle));
    let id = field.get().expect("field node");
    with_doc(|d| {
        let edit = d.get_mut(id).unwrap().edit_mut().unwrap();
        edit.select_range(1, 3);
    });
    ui.update();
    let _ = ui.take_requests();

    middle_press(&mut ui, at(field.rect().unwrap(), 0.5, 0.5));

    let after = with_doc(|d| {
        let edit = d.get(id)?.edit()?;
        Some((edit.anchor, edit.focus))
    });
    assert_eq!(after, Some((1, 3)), "the selection stays as it was");
    assert_eq!(
        with_doc(|d| d.state.focused),
        other.get(),
        "a claimed middle press does not move focus"
    );
    assert!(
        !has_primary_paste(&ui.take_requests()),
        "a claimed middle press does not ask to paste the primary selection"
    );
}

#[test]
fn a_plain_middle_press_on_an_edit_places_the_caret_and_pastes_primary() {
    let (mut ui, field, _other) = edit_fixture(None);
    let id = field.get().expect("field node");
    with_doc(|d| {
        let edit = d.get_mut(id).unwrap().edit_mut().unwrap();
        edit.select_range(0, 0);
    });
    ui.update();
    let _ = ui.take_requests();

    middle_press(&mut ui, at(field.rect().unwrap(), 0.5, 0.5));

    let after = with_doc(|d| {
        let edit = d.get(id)?.edit()?;
        Some((edit.anchor, edit.focus))
    });
    assert_ne!(
        after,
        Some((0, 0)),
        "a plain middle press still places the caret"
    );
    assert_eq!(
        with_doc(|d| d.state.focused),
        field.get(),
        "a plain middle press still focuses the field"
    );
    assert!(
        has_primary_paste(&ui.take_requests()),
        "a plain middle press still asks to paste the primary selection"
    );
}

#[test]
fn a_prevented_primary_press_on_an_editor_waits_for_a_four_logical_pixel_drag() {
    let scale = Scale(240);
    let (mut ui, editor, host, other) = editor_fixture(scale, Some(PointerButton::Primary));
    editor.select(1, 3);
    ui.update();
    let before = editor.with(|data| (data.anchor, data.focus));
    assert_eq!(before, Some((1, 3)));
    let rect = host.rect().unwrap();
    let drag = scale.pxf(4.0);
    let (start, from, to) = point_whose_drag_crosses_a_character(&editor, rect, drag);
    assert_ne!(from, to);

    press(&mut ui, start, 0);
    assert_eq!(
        with_doc(|d| d.state.focused),
        other.get(),
        "a claimed primary press does not move focus"
    );
    assert_eq!(
        editor.with(|data| (data.anchor, data.focus)),
        before,
        "a claimed primary press does not place the caret"
    );

    let under = PointF::new(start.x + scale.pxf(3.0), start.y);
    move_to(&mut ui, under);
    assert_eq!(
        with_doc(|d| d.state.focused),
        other.get(),
        "moving less than 4 logical pixels does not move focus"
    );
    assert_eq!(
        editor.with(|data| (data.anchor, data.focus)),
        before,
        "moving less than 4 logical pixels does not place the caret"
    );

    let over = PointF::new(start.x + drag, start.y);
    move_to(&mut ui, over);
    assert_eq!(
        with_doc(|d| d.state.focused),
        host.get(),
        "a 4 logical pixel drag starts the editor gesture"
    );
    assert_eq!(
        editor.with(|data| (data.anchor, data.focus)),
        Some((from, to)),
        "a 4 logical pixel drag selects from the pressed character to the one under the pointer"
    );
    release(&mut ui, over, 10);
    ui.update();
}

#[test]
fn a_prevented_primary_click_on_an_editor_leaves_the_caret_alone() {
    let (mut ui, editor, host, other) = editor_fixture(Scale(120), Some(PointerButton::Primary));
    editor.select(1, 3);
    ui.update();
    let before = editor.with(|data| (data.anchor, data.focus));
    assert_eq!(before, Some((1, 3)));
    let p = at(host.rect().unwrap(), 0.5, 0.5);

    press(&mut ui, p, 0);
    release(&mut ui, p, 5);
    ui.update();

    assert_eq!(
        editor.with(|data| (data.anchor, data.focus)),
        before,
        "a claimed primary click leaves the caret where it was"
    );
    assert_eq!(
        with_doc(|d| d.state.focused),
        other.get(),
        "a claimed primary click does not move focus"
    );
}

#[test]
fn a_claimed_primary_click_still_fires_on_click() {
    let clicks = signal(0);
    let link = node_ref();
    let mut ui = mount(Scale(120), move || {
        div().p(10.0_f32).child(
            div()
                .node_ref(link)
                .w(80.0_f32)
                .h(30.0_f32)
                .on_pointer_down(|event| {
                    if event.button == Some(PointerButton::Primary) {
                        event.prevent_default();
                    }
                })
                .on_click(move |_| clicks.update(|c| *c += 1)),
        )
    });
    let p = at(link.rect().unwrap(), 0.5, 0.5);
    press(&mut ui, p, 0);
    release(&mut ui, p, 5);
    assert_eq!(clicks.get(), 1, "a claimed press still dispatches click");
}

#[test]
fn a_childs_claim_is_visible_to_the_parent_as_default_prevented() {
    let child_saw = signal(None::<bool>);
    let parent_saw = signal(None::<bool>);
    let child = node_ref();
    let mut ui = mount(Scale(120), move || {
        div()
            .w(100.0_f32)
            .h(100.0_f32)
            .on_pointer_down(move |event| {
                if event.button == Some(PointerButton::Primary) {
                    parent_saw.set(Some(event.is_default_prevented()));
                }
            })
            .child(
                div()
                    .node_ref(child)
                    .w(50.0_f32)
                    .h(50.0_f32)
                    .on_pointer_down(move |event| {
                        if event.button == Some(PointerButton::Primary) {
                            child_saw.set(Some(event.is_default_prevented()));
                            event.prevent_default();
                        }
                    }),
            )
    });
    let p = at(child.rect().unwrap(), 0.5, 0.5);
    press(&mut ui, p, 0);
    assert_eq!(
        child_saw.get(),
        Some(false),
        "the child sees its own event before claiming"
    );
    assert_eq!(
        parent_saw.get(),
        Some(true),
        "the parent sees the child's claim"
    );
    release(&mut ui, p, 5);
    ui.update();
}

#[test]
fn stop_propagation_does_not_prevent_focus_or_primary_paste() {
    let (mut ui, editor, host, _other) = editor_fixture_with(Scale(120), |event| {
        event.stop_propagation();
    });
    editor.select(1, 3);
    ui.update();
    let start = at(host.rect().unwrap(), 0.5, 0.5);
    press(&mut ui, start, 0);
    assert_eq!(
        with_doc(|d| d.state.focused),
        host.get(),
        "focus still follows a stopped press"
    );
    release(&mut ui, start, 5);
    ui.update();
    editor.select(0, 0);
    ui.update();
    let _ = ui.take_requests();
    middle_press(&mut ui, at(host.rect().unwrap(), 0.5, 0.5));
    assert!(
        has_primary_paste(&ui.take_requests()),
        "middle-click still pastes the primary selection"
    );
}

#[test]
fn a_claimed_editor_press_still_drags_the_scrollbar_around_it() {
    const BAR: Color = rgb(0x12_34_56);
    let claimed = signal(false);
    let scroller = node_ref();
    let value = signal("hello world".to_owned());
    let editor = editor_ref();
    let mut ui = mount(Scale(120), move || {
        div().w_full().h_full().child(
            div()
                .absolute()
                .left(10.0_f32)
                .top(20.0_f32)
                .w(300.0_f32)
                .h(200.0_f32)
                .overflow_y_scroll()
                .scrollbar_color(BAR)
                .node_ref(scroller)
                .child(
                    text_editor()
                        .value(value)
                        .editor_ref(editor)
                        .w_full()
                        .h(1000.0_f32)
                        .on_pointer_down(move |event| {
                            if event.button == Some(PointerButton::Primary) {
                                claimed.set(true);
                                event.prevent_default();
                            }
                        }),
                ),
        )
    });
    let thumb = ui
        .paint(Instant::now())
        .primitives
        .iter()
        .find_map(|p| match p {
            Primitive::Quad(q) if q.background == BAR => Some(q.rect),
            _ => None,
        })
        .expect("a scrollbar thumb");
    let start = PointF::new(thumb.x as f32 + 2.0, thumb.y as f32 + 5.0);
    press(&mut ui, start, 0);
    assert!(
        claimed.get(),
        "the editor's pointer_down listener claimed the press"
    );
    let target = PointF::new(start.x, start.y + 50.0);
    move_to(&mut ui, target);
    release(&mut ui, target, 10);
    ui.update();
    assert!(
        scroller.scroll_offset().y > 0.0,
        "the scrollbar still drags when the editor claims the press"
    );
}

#[test]
fn a_claimed_double_click_then_drag_selects_the_word() {
    let scale = Scale(120);
    let (mut ui, editor, host, _other) = editor_fixture(scale, Some(PointerButton::Primary));
    editor.select(1, 3);
    ui.update();
    let rect = host.rect().unwrap();
    let start = PointF::new(
        rect.x as f32 + 1.0,
        rect.y as f32 + rect.height as f32 / 2.0,
    );
    let over = PointF::new(start.x + scale.pxf(4.0), start.y);
    assert!(editor.offset_at(start).unwrap() < 5);
    assert!(editor.offset_at(over).unwrap() < 5);
    press(&mut ui, start, 0);
    release(&mut ui, start, 5);
    press(&mut ui, start, 100);
    move_to(&mut ui, over);
    assert_eq!(
        editor.with(|data| (data.anchor, data.focus)),
        Some((0, 5)),
        "a claimed double-click drag selects the word under the press"
    );
    release(&mut ui, over, 105);
    ui.update();
}

#[test]
fn a_pending_editor_press_is_dropped_when_the_editor_disappears() {
    let present = signal(true);
    let value = signal("hello world".to_owned());
    let other_value = signal("other".to_owned());
    let editor = editor_ref();
    let host = node_ref();
    let other = node_ref();
    let mut ui = mount(Scale(120), move || {
        div()
            .w_full()
            .h_full()
            .flex()
            .flex_col()
            .child(text_input().value(other_value).node_ref(other).w_full())
            .child(show(
                move || present.get(),
                move || {
                    text_editor()
                        .value(value)
                        .editor_ref(editor)
                        .node_ref(host)
                        .w_full()
                        .on_pointer_down(|event| {
                            if event.button == Some(PointerButton::Primary) {
                                event.prevent_default();
                            }
                        })
                },
            ))
    });
    other.focus();
    ui.update();
    let start = at(host.rect().unwrap(), 0.5, 0.5);
    press(&mut ui, start, 0);
    assert_eq!(with_doc(|d| d.state.focused), other.get());
    let id = host.get().expect("editor node");
    present.set(false);
    ui.update();
    assert!(with_doc(|d| d.get(id).is_none()), "the editor node is gone");
    let over = PointF::new(start.x + 4.0, start.y);
    move_to(&mut ui, over);
    assert_eq!(
        with_doc(|d| d.state.focused),
        other.get(),
        "a pending press whose editor disappeared does not focus the dead node"
    );
    release(&mut ui, over, 10);
    ui.update();
}

#[test]
fn a_cancelled_pending_editor_press_does_not_move_focus() {
    let (mut ui, editor, host, other) = editor_fixture(Scale(120), Some(PointerButton::Primary));
    editor.select(1, 3);
    ui.update();
    let before = editor.with(|data| (data.anchor, data.focus));
    let start = at(host.rect().unwrap(), 0.5, 0.5);
    press(&mut ui, start, 0);
    ui.handle_event(WindowEvent::Focused(false));
    let over = PointF::new(start.x + 4.0, start.y);
    move_to(&mut ui, over);
    assert_eq!(
        editor.with(|data| (data.anchor, data.focus)),
        before,
        "a cancelled pending press leaves the caret alone"
    );
    assert_eq!(
        with_doc(|d| d.state.focused),
        other.get(),
        "a cancelled pending press leaves focus alone"
    );
    release(&mut ui, over, 10);
    ui.update();
}

#[test]
fn a_prevented_primary_press_on_an_edit_keeps_focus_and_caret_without_drag_recovery() {
    let (mut ui, field, other) = edit_fixture(Some(PointerButton::Primary));
    let id = field.get().expect("field node");
    with_doc(|d| {
        let edit = d.get_mut(id).unwrap().edit_mut().unwrap();
        edit.select_range(1, 3);
    });
    ui.update();
    let before = with_doc(|d| {
        let edit = d.get(id)?.edit()?;
        Some((edit.anchor, edit.focus))
    });
    assert_eq!(before, Some((1, 3)));
    let start = at(field.rect().unwrap(), 0.5, 0.5);
    press(&mut ui, start, 0);
    assert_eq!(
        with_doc(|d| d.state.focused),
        other.get(),
        "a claimed primary press on a text_input does not move focus"
    );
    assert_eq!(
        with_doc(|d| {
            let edit = d.get(id)?.edit()?;
            Some((edit.anchor, edit.focus))
        }),
        before,
        "a claimed primary press on a text_input does not move the caret"
    );
    let over = PointF::new(start.x + 4.0, start.y);
    move_to(&mut ui, over);
    assert_eq!(
        with_doc(|d| d.state.focused),
        other.get(),
        "a claimed text_input press has no drag recovery"
    );
    assert_eq!(
        with_doc(|d| {
            let edit = d.get(id)?.edit()?;
            Some((edit.anchor, edit.focus))
        }),
        before,
        "dragging after a claimed text_input press leaves the caret alone"
    );
    release(&mut ui, over, 10);
    ui.update();
}
