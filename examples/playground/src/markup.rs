//! View markup three ways: `view!` written inline, `view_file!` compiled
//! in from a file, and `Markup` read at runtime from text you can edit.
use super::controls::*;
use mue_components::{markup::Markup, *};
use mue_core::prelude::*;
use mue_macroquad::style::{Styleable, StyleableExt};
use std::rc::Rc;

const PAGE: &str = "View markup";

const INLINE_SOURCE: &str = r#"let count = signal(0);
view! {
    hstack(gap = 12., style = { align-items: center; }) {
        button("−", on_activate = move || count.update(|n| *n -= 1))
        text!("{count}")
        button("+", primary = true, on_activate = move || count.update(|n| *n += 1))
        if count.map(|n| n >= 5) {
            badge("Five or more")
        }
    }
}"#;

/// `view!` in place: markup that is Rust, checked by the compiler.
fn inline_card() -> Node {
    let count = signal(0);
    let demo = view! {
        hstack(gap = 12., style = { align-items: center; }) {
            button("−", on_activate = move || count.update(|n| *n -= 1))
            text!("{count}")
            button("+", primary = true, on_activate = move || count.update(|n| *n += 1))
            if count.map(|n| n >= 5) {
                badge("Five or more")
            }
        }
    };
    card(
        "Inline: view!",
        (
            para(
                "Elements call builders, named arguments call their setters, and `if` and `for` \
                 follow signals. Any Rust expression can go in an argument.",
            ),
            demo,
            mono(INLINE_SOURCE),
        ),
    )
}

/// `view_file!`: the same grammar from a file, compiled in.
fn file_card() -> Node {
    let name = "Ada Lovelace";
    let followers = signal(1815_u32);
    let following = signal(false);
    let profile = view_file!("playground/views/profile.view");
    card(
        "From a file: view_file!",
        (
            para(
                "playground/views/profile.view holds the markup; view_file! compiles it where it is \
                 called, so it reads the caller's names (name, followers, following) and the \
                 compiler checks it as if it were inline. Editing the file rebuilds.",
            ),
            profile,
            mono(include_str!("../views/profile.view")),
        ),
    )
}

const LIVE_SOURCE: &str = r#"// Edit me: the preview rebuilds as you type.
vstack(gap = 12, style = { padding: 4px; }) {
    text("Tasks", style = { font-size: 18px; font-weight: 600; })
    "{done} of {total} done"
    progress(value = {progress})
    for task in tasks {
        hstack(gap = 8, style = { align-items: center; }) {
            badge("{task.tag}")
            "{task.title}"
        }
    }
    hstack(gap = 8) {
        button("Add task", primary = true, on_activate = "add")
        button("Finish one", variant = "outline", on_activate = "finish")
        button("Reset", variant = "ghost", on_activate = "reset")
    }
    switch("Show tips", checked = {tips})
    if tips {
        "Tip: misspell a component to see where the error is."
    }
}"#;

/// `Markup`: the grammar read at runtime against registered pieces.
fn live_card() -> Node {
    const TITLES: [&str; 6] = ["Write the brief", "Sketch the layout", "Review fonts", "Ship the build", "Collect feedback", "Plan next week"];
    const TAGS: [&str; 3] = ["design", "build", "team"];
    let total = signal(3_usize);
    let done = signal(1_usize);
    let tips = signal(true);
    let tasks = computed(move |_| -> Rc<[markup::Record]> {
        (0..total.get())
            .map(|i| -> markup::Record {
                Rc::from([
                    (Rc::from("id"), Rc::from(i.to_string())),
                    (Rc::from("title"), Rc::from(TITLES[i % TITLES.len()])),
                    (Rc::from("tag"), Rc::from(if i < done.get() { "done" } else { TAGS[i % TAGS.len()] })),
                ])
            })
            .collect()
    });
    let mut ui = Markup::new();
    ui.display("done", done)
        .display("total", total)
        .number("progress", computed(move |_| 100. * done.get() as f32 / total.get().max(1) as f32))
        .list("tasks", tasks)
        .toggle("tips", tips)
        .action("add", move || total.update(|n| *n = (*n + 1).min(12)))
        .action("finish", move || done.update(|n| *n = (*n + 1).min(total.get_untracked())))
        .action("reset", move || {
            total.set(3);
            done.set(1);
        });
    let source = signal(LIVE_SOURCE.to_string());
    // Each edit is parsed and its names checked; a good one replaces the
    // preview, a bad one leaves the last good preview and shows the error.
    let document = Rc::new(std::cell::RefCell::new(None::<markup::Document>));
    let version = signal(0_u32);
    let problem = signal(None::<Rc<str>>);
    let check = {
        let (ui, document) = (ui.clone(), document.clone());
        move |text: &str| {
            let outcome = ui.parse(text).and_then(|parsed| {
                // Build once, unmounted, to resolve every name now.
                let owner = mue_core::scope::OwnedScope::new();
                owner.run(|| ui.instantiate(&parsed)).map(|_| parsed)
            });
            match outcome {
                Ok(parsed) => {
                    *document.borrow_mut() = Some(parsed);
                    problem.set(None);
                    version.update(|v| *v += 1);
                }
                Err(error) => problem.set(Some(Rc::from(error.to_string()))),
            }
        }
    };
    check(&source.get_clone_untracked());
    watch(*source, move |source| check(&source.get_clone()));
    let preview = keyed(version, move |_| {
        let built = document.borrow().as_ref().map(|parsed| ui.instantiate(parsed));
        match built {
            Some(Ok(node)) => node,
            _ => flexbox().into_node(),
        }
    });
    card(
        "Live: Markup at runtime",
        (
            para(
                "The same grammar read from text at runtime. A source only arranges registered components; the page exposes values (done, total, progress, tasks, tips) and actions (add, finish, reset). Edit the markup: the preview rebuilds, and a mistake shows where it is.",
            ),
            textarea()
                .model(source)
                .rows(14)
                .style(style! { width: 100%; font-family: monospace; font-size: 12px; }),
            mue_macroquad::node::when(problem.map(|p| p.is_some()), move || {
                text(problem.map(|p| p.unwrap_or_default())).style(style! { color: #ef4444; font-family: monospace; })
            }),
            flexbox()
                .style(style! { width: 100%; padding: 12px; border-radius: 10px; border-width: 1px; flex-direction: column; })
                .border_color(border())
                .children(preview),
        ),
    )
}

pub fn page() -> Node {
    page_body((
        inline_card(),
        file_card(),
        live_card(),
        checklist(
            PAGE,
            &[
                "The inline counter counts and shows the badge from five",
                "Follow and Following switch and change the count",
                "Editing the live markup rebuilds the preview",
                "A misspelled component shows its line and column",
            ],
        ),
    ))
}
