# View markup

[Reference contents][guide-reference]

`view!` writes a tree of builders as markup, `text!` and `rstr!` format text
that follows signals, and `hover { .. }` and the other state blocks of
`style!` restyle a node while it is hovered, pressed, or focused. They all
lower to the same builders as hand-written code, so the two styles mix
freely.

- [The view macro](#the-view-macro)
- [Reactive text](#reactive-text)
- [State styles](#state-styles)
- [Markup files](#markup-files)
- [Markup at runtime](#markup-at-runtime)

## The view macro

An element calls a builder function with its positional arguments, then a
method for each named argument, then `.children(..)` with the nodes in its
braces:

```rust
use mue::{components::badge, prelude::*};

#[component]
fn counter() -> impl Component {
    let count = signal(0);
    view! {
        vstack(gap = 12., style = { align-items: center; padding: 16px; }) {
            text!("Clicked {count} times")
            hstack(gap = 8.) {
                button("Add", primary = true, on_activate = move || count.update(|n| *n += 1))
                button("Reset", on_activate = move || count.set(0))
            }
            if count.map(|n| n >= 10) {
                badge("Ten or more")
            }
        }
    }
}
```

| Markup | Becomes |
| --- | --- |
| `vstack(gap = 12.) { a b }` | `vstack().gap(12.).children((a, b))` |
| `button("Add", primary = true)` | `button("Add").primary(true)` |
| `style = { padding: 16px; }` | `.style(style! { padding: 16px; })` |
| `"Plain text"` | `text("Plain text")` |
| `text!("{count} items")` | Any macro call is a child as written. |
| `{expression}` | Any `IntoChildren` value: a builder, a `Node`, a `Vec`, `map_keyed(..)`. |
| `if cond { a } else { b }` | `keyed(cond, ..)`: builds the branch for the current value. |
| `if cond { a }` | `when(cond, ..)`: builds `a` while `cond` holds, nothing otherwise. |
| `for row in rows; key = row.id { .. }` | `map_keyed(rows, ..)` |

Positional arguments come before named ones. A named argument is any
builder method that takes one value, so components' own setters, event
handlers (`on_activate = ..`), and style setters (`gap = 8.`) all work. A
condition is a `bool`, a signal, or any `Prop<bool>`; a `for` list is an
`Rc<[T]>` signal or value, and the pattern binds a reference to each item:

```rust
use mue::prelude::*;
use std::rc::Rc;

#[derive(Clone, PartialEq)]
struct Task {
    id: u32,
    title: Rc<str>,
}

#[component]
fn task_list(tasks: Rc<[Task]>) -> impl Component {
    let show_done = signal(false);
    view! {
        stack(style = { gap: 4px; }) {
            for task in tasks; key = task.id {
                text(task.title.clone())
            }
            if show_done {
                "All done"
            } else {
                button("Show summary", on_activate = move || show_done.set(true))
            }
        }
    }
}
```

The result is the root builder, so it can be styled further or returned from
a component. Several roots return a tuple of children. `if` and `for` move
their branch code into a closure that runs each time the branch is built:
captured signals are `Copy`; clone other values into it.

## Reactive text

`rstr!` is `format!` for a value that follows signals: it returns a
`Prop<Rc<str>>` that formats again when a signal it reads changes. Signals,
read signals, and props implement `Display` with their current value, so
they can be named inline with the usual format options. `text!` is
`text(rstr!(..))`:

```rust
use mue::prelude::*;

let seconds = signal(75_u32);
let minutes = seconds.map(|s| s / 60);
let label = rstr!("{minutes}:{:02}", seconds.get() % 60);
let node = text!("{seconds} s elapsed");
```

Reads of a signal by name (`{seconds}`) and by expression
(`seconds.get()`) are both tracked. Formatting a signal outside a reactive
closure reads its current value once.

## State styles

`style!` takes blocks that apply while the node is in a state, after its
plain declarations:

```rust
use mue::prelude::*;

let card = flexbox().focusable(true).style(style! {
    padding: 12px;
    border-radius: 8px;
    background: #ffffff;
    transition: 150ms ease-out;
    hover { background: #f1f5f9; }
    pressed { background: #e2e8f0; }
    focus-visible { outline-width: 2px; outline-color: #3b82f6; outline-offset: 2px; }
});
```

| Block | Applies while |
| --- | --- |
| `hover { .. }` | The pointer is over the node (never after a touch). |
| `pressed { .. }` | A pointer is down on the node. |
| `focus { .. }` | The node has focus. |
| `focus-visible { .. }` | The node has keyboard focus (Tab), for focus rings. |
| `when {signal} { .. }` | The `bool` signal or prop is true. |

Each property in a block switches between the block's value and the plain
one, so a `transition` on the node animates hover and press changes:

```rust
use mue::{core::Size, prelude::*};

let wide = signal(false);
let panel = style! { width: 120px; when {wide} { width: 240px; } };
let width = panel.declared_width().unwrap();
assert_eq!(width.get(), Size::Px(120.));
wide.set(true);
assert_eq!(width.get(), Size::Px(240.));
```
 The
builder methods `hover_style`, `pressed_style`, `focus_style`,
`focus_visible_style`, and `style_when` take a `Style` for the same effect.

## Markup files

`view_file!("path")` compiles `view!` markup kept in its own file. The path
is relative to the calling crate's manifest directory; the file is checked
as if it were written inline, so it reads the caller's names and any Rust
expression works in it. Editing the file rebuilds the crate.

```rust,ignore
// views/profile.view
hstack(gap = 12.) {
    text!("{name}")
    button("Follow", primary = true, on_activate = move || following.set(true))
}

// Rust
let name = "Ada";
let following = signal(false);
let row = view_file!("views/profile.view");
```

## Markup at runtime

`mue_components::markup::Markup` reads the same grammar from text at
runtime, so a page can change without a rebuild, or be edited live. A source
only arranges registered pieces: elements name registered components,
arguments are literals, `{name}` reads a value the application exposes, an
`on_*` argument names a registered action, and `if` and `for` read exposed
flags and lists. Logic stays in Rust.

```rust
use mue_components::markup::Markup;
use mue_core::prelude::*;

let count = signal(0);
let mut ui = Markup::new();
ui.display("count", count);
ui.action("add", move || count.update(|n| *n += 1));
let page = ui.build(r#"
    vstack(gap = 8, style = { padding: 16px; align-items: center; }) {
        "Clicked {count} times"
        button("Add", primary = true, on_activate = "add")
    }
"#);
assert!(page.is_ok());
```

| Markup | Means |
| --- | --- |
| `name(args) { children }` | A registered component; arguments and braces are optional. |
| `"Text {value}"`, `{value}` | Text following exposed values. |
| `gap = 8`, `primary = true`, `checked = {flag}` | A literal or exposed argument. |
| `on_activate = "save"` | A registered action. |
| `style = { padding: 12px; }` | Common style declarations (sizes, gaps, padding, margin, borders, radius, colors, font size and weight, flex). |
| `if flag { .. } else { .. }`, `if !flag { .. }` | Shown while an exposed flag (or toggle) holds. |
| `for item in list { "{item.title}" }` | One copy per record of an exposed list. |

Expose values with `text`, `display` (any `Display`), `flag`, `toggle` (a
`Signal<bool>` markup may change), `number`, and `list` (records of named
text fields), and actions with `action`. Built-in components are `stack`,
`vstack`, `hstack`, `wrap`, `center`, `box`, `text`, `heading`, `button`,
`badge`, `switch`, `checkbox`, `progress`, and `spinner`; register more with
`component`, reading arguments through `Args`. `build` resolves every name
at once, so an unknown component, value, attribute, or action is an error
with its line and column; `parse` and `instantiate` split the two steps.
The playground's View markup page edits markup live.

[guide-reference]: index.md
