//! Brief notifications: [`toast`] and its host, [`toaster`], modeled on
//! Chakra UI's `useToast`.
//!
//! Mount one [`toaster`] in the app's root; then `toast(title)…show()` from
//! anywhere queues a notification. A toast is an [`alert`] card in the
//! toast layer, stacked with the others at one of six window positions. It
//! slides in from its edge, closes by itself after its duration (5 s by
//! default) or with its close button, and fades out while the stack closes
//! the gap. Colors follow the color mode; sizes are in `rem`.
//!
//! (`no_run`: closing a toast after its duration needs the app's clock.)
//!
//! ```no_run
//! use mue_components::prelude::*;
//!
//! # let owner = mue_core::scope::OwnedScope::new();
//! # owner.run(|| {
//! // Once, next to the app's content:
//! let _root = stack().children((text("App"), toaster()));
//!
//! // Anywhere, for example in a button's action:
//! let id = toast("Profile saved")
//!     .description("Your changes are live.")
//!     .status(AlertStatus::Success)
//!     .show();
//! close_toast(id);
//! # });
//! ```

use std::{cell::Cell, rc::Rc};

use mue_core::prelude::*;
use mue_macroquad::{
    app::runtime::set_timeout,
    motion::transition::Transition,
    input::hit_test::{hit_test_into, set_hit_test_fn},
    node::{BuildNode, IntoChildren, IntoNode, Node, NodeContext, flexbox, flexbox::use_container},
    overlay::layer::{Layer, teleport},
    style::{BoxShadows, Size, Style, Styleable, StyleableExt, root_font_size},
};

use crate::{
    controls::{AlertStatus, AlertVariant, alert, alert_description, alert_title},
    motion::{presence::PresenceAnimation, transition_group::transition_group},
};

/// Where toasts stack in the window.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum ToastPosition {
    Top,
    TopLeft,
    TopRight,
    #[default]
    Bottom,
    BottomLeft,
    BottomRight,
}

impl ToastPosition {
    const ALL: [Self; 6] = [
        Self::Top,
        Self::TopLeft,
        Self::TopRight,
        Self::Bottom,
        Self::BottomLeft,
        Self::BottomRight,
    ];

    fn is_top(self) -> bool {
        matches!(self, Self::Top | Self::TopLeft | Self::TopRight)
    }
}

/// Identifies a shown toast, for [`close_toast`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct ToastId(u64);

struct Entry {
    id: ToastId,
    title: Rc<str>,
    description: Option<Rc<str>>,
    status: AlertStatus,
    variant: AlertVariant,
    closable: bool,
    position: ToastPosition,
}

impl PartialEq for Entry {
    fn eq(&self, other: &Self) -> bool {
        self.id == other.id
    }
}

thread_local! {
    static TOASTS: Signal<Rc<[Rc<Entry>]>> = Scope::null().run(|| signal(Rc::from([])));
    static NEXT_ID: Cell<u64> = const { Cell::new(0) };
}

/// Builder returned by [`toast`]; call [`show`](ToastBuilder::show).
pub struct ToastBuilder {
    title: Rc<str>,
    description: Option<Rc<str>>,
    status: AlertStatus,
    variant: AlertVariant,
    duration: Option<f32>,
    closable: bool,
    position: ToastPosition,
}

/// A notification titled `title`: an info toast at the bottom, solid,
/// closing after 5 seconds, with a close button.
pub fn toast(title: impl Into<Rc<str>>) -> ToastBuilder {
    ToastBuilder {
        title: title.into(),
        description: None,
        status: AlertStatus::Info,
        variant: AlertVariant::Solid,
        duration: Some(5.),
        closable: true,
        position: ToastPosition::Bottom,
    }
}

impl ToastBuilder {
    /// A second line under the title.
    pub fn description(mut self, description: impl Into<Rc<str>>) -> Self {
        self.description = Some(description.into());
        self
    }

    /// Color and icon (info by default).
    pub fn status(mut self, status: AlertStatus) -> Self {
        self.status = status;
        self
    }

    /// The card's alert variant (solid by default).
    pub fn variant(mut self, variant: AlertVariant) -> Self {
        self.variant = variant;
        self
    }

    /// Seconds before it closes by itself; `None` keeps it until closed.
    pub fn duration(mut self, seconds: Option<f32>) -> Self {
        self.duration = seconds;
        self
    }

    /// Show a close button (default on).
    pub fn closable(mut self, closable: bool) -> Self {
        self.closable = closable;
        self
    }

    /// Where it stacks (bottom center by default).
    pub fn position(mut self, position: ToastPosition) -> Self {
        self.position = position;
        self
    }

    /// Queue the toast. It appears in the mounted [`toaster`]; without one
    /// it is kept until closed but not drawn.
    pub fn show(self) -> ToastId {
        let id = ToastId(NEXT_ID.with(|next| {
            let id = next.get();
            next.set(id + 1);
            id
        }));
        let entry = Rc::new(Entry {
            id,
            title: self.title,
            description: self.description,
            status: self.status,
            variant: self.variant,
            closable: self.closable,
            position: self.position,
        });
        TOASTS.with(|toasts| {
            toasts.update(|toasts| {
                *toasts = toasts.iter().cloned().chain([entry]).collect();
            });
        });
        if let Some(seconds) = self.duration {
            set_timeout(seconds.max(0.), move || close_toast(id));
        }
        id
    }
}

/// Close a toast (it fades out); nothing happens if it is already closed.
pub fn close_toast(id: ToastId) {
    let _ = TOASTS.try_with(|toasts| {
        if toasts.get_clone_untracked().iter().any(|entry| entry.id == id) {
            toasts.update(|toasts| {
                *toasts = toasts.iter().filter(|entry| entry.id != id).cloned().collect();
            });
        }
    });
}

/// Close every toast.
pub fn close_all_toasts() {
    let _ = TOASTS.try_with(|toasts| toasts.set(Rc::from([])));
}

/// A flex container that pointers pass through: only its children can be
/// hit. The toast areas span the window edges but must not block the page.
struct PassThrough {
    style: Style,
}

impl Styleable for PassThrough {
    fn style_mut(&mut self) -> &mut Style {
        &mut self.style
    }
}

impl BuildNode for PassThrough {
    fn build(self, mut ctx: NodeContext) -> Node {
        ctx.push_style(self.style);
        ctx.finish(Style::new(), |style| {
            use_container(style);
            set_hit_test_fn(Rc::new(|node, pos, result| {
                let children = node.children().try_get_rc_untracked().unwrap_or_default();
                for &child in children.iter().rev() {
                    if hit_test_into(child, pos, result) {
                        return;
                    }
                }
            }));
        })
    }
}

fn pass_through() -> PassThrough {
    PassThrough { style: Style::new() }
}

/// Builder returned by [`toaster`].
pub struct ToasterBuilder;

/// The host that draws toasts: mount exactly one, anywhere in the app (it
/// draws in [`Layer::Toast`] and takes no space).
pub fn toaster() -> ToasterBuilder {
    ToasterBuilder
}

/// One stack of toasts at `position`.
fn region(position: ToastPosition) -> Node {
    let toasts = TOASTS.with(|toasts| **toasts);
    let shown = computed(move |_| {
        let all = toasts.get_clone();
        let mut here: Vec<Rc<Entry>> =
            all.iter().filter(|entry| entry.position == position).cloned().collect();
        // The newest toast sits nearest the window's edge.
        if position.is_top() {
            here.reverse();
        }
        Rc::<[Rc<Entry>]>::from(here)
    });
    let rise = if position.is_top() { -16. } else { 16. };
    // 22 rem wide, narrower on small windows.
    let rem = root_font_size();
    let viewport = mue_macroquad::app::viewport::use_viewport();
    let width = computed(move |_| {
        let rem = rem.get();
        Size::Px((22. * rem).min(viewport.get().width - 2. * rem).max(0.))
    });
    let stack = transition_group(
        shown,
        |entry: &Rc<Entry>| entry.id,
        move |entry: &Rc<Entry>| {
            let id = entry.id;
            let mut card = alert(entry.status).variant(entry.variant);
            if entry.closable {
                card = card.on_close(move || close_toast(id));
            }
            // Builders, built inside the alert so they take its text color.
            let title = alert_title(entry.title.clone());
            let text = match &entry.description {
                Some(description) => {
                    (title, alert_description(description.clone())).into_children_plan()
                }
                None => title.into_children_plan(),
            };
            flexbox()
                .width(width)
                .radius(crate::system::radius::MD)
                .box_shadow(BoxShadows::elevation(12.))
                .children(card.children(text))
        },
    )
    .animation(PresenceAnimation::fade().slide(0., rise).scale(0.96))
    .transition(Transition::ease_out(0.2))
    // Nothing follows a toast stack, and the height animation's clip would
    // cut a leaving toast off (the last one at once): the others glide into
    // place by themselves.
    .animate_height(false)
    .gap(Size::Rem(0.5));
    let edge = Size::Rem(1.);
    // The stack shrinks to its cards; this full-width area aligns it and
    // lets pointers through beside it.
    let mut place = pass_through()
        .absolute()
        .inset_left(edge)
        .inset_right(edge)
        .flex_column();
    place = match position {
        ToastPosition::Top | ToastPosition::Bottom => place.items_center(),
        ToastPosition::TopLeft | ToastPosition::BottomLeft => place.items_start(),
        ToastPosition::TopRight | ToastPosition::BottomRight => place.items_end(),
    };
    place = if position.is_top() {
        place.inset_top(edge)
    } else {
        place.inset_bottom(edge)
    };
    place.children(stack).into_node()
}

impl BuildNode for ToasterBuilder {
    fn build(self, ctx: NodeContext) -> Node {
        teleport(Layer::Toast, move || {
            pass_through()
                .absolute()
                .inset((Size::Px(0.),))
                .children(
                    ToastPosition::ALL
                        .into_iter()
                        .map(region)
                        .collect::<Vec<_>>(),
                )
        })
        .build(ctx)
    }
}
