//! Files from the system: the file picker, and files dropped on nodes.
//!
//! [`pick_files`] opens the system's picker and resolves to what was picked
//! once it closes. Await it in a task:
//!
//! ```no_run
//! use mue_core::task::spawn;
//! use mue_macroquad::input::files::{FileKind, FilePicker, pick_files};
//!
//! spawn(async {
//!     for file in pick_files(FilePicker::new(FileKind::Image).multiple(true)).await {
//!         let size = file.bytes().map_or(0, |bytes| bytes.len());
//!         println!("{}: {size} bytes", file.name);
//!     }
//! })
//! .detach();
//! ```
//!
//! On the web, browsers open a picker only in answer to a press or a key:
//! call `pick_files` from a tap handler. On Android and iOS a picked file is
//! a copy in the app's cache, kept until the next picker closes.
//!
//! Files dropped on the window from the system go to the node under the
//! drop, then bubble to its ancestors until a handler calls
//! [`FileDropEvent::stop_propagation`]. Register handlers with
//! `on_file_drop`. Drops behind a modal layer are refused. The
//! [`App`](crate::App) delivers both; it takes macroquad's dropped files, so
//! `macroquad::input::get_dropped_files` is empty while an App runs.

use std::{
    cell::{Cell, RefCell},
    future::Future,
    path::PathBuf,
    pin::Pin,
    rc::Rc,
    task::{Context, Poll, Waker},
};

pub use macroquad::{
    PickedFile,
    input::{FileKind, FilePicker},
};

use crate::{
    app::{
        runtime::Runtime,
        scene::{RootInput, SceneRoot},
    },
    input::hit_test::hit_test,
    math::Vector,
    node::NodeRef,
};

/// A file dropped from the system.
#[derive(Debug, Clone)]
pub struct DroppedFile {
    /// The file's name.
    pub name: String,
    /// Where it is on disk; `None` on the web.
    pub path: Option<PathBuf>,
    /// Its contents.
    pub bytes: Rc<[u8]>,
}

/// Files dropped on a node or one of its descendants.
#[derive(Debug, Clone)]
pub struct FileDropEvent {
    /// Where they were dropped, in logical pixels.
    pub position: Vector,
    pub files: Rc<[DroppedFile]>,
    handled: Cell<bool>,
}

impl FileDropEvent {
    pub fn new(position: Vector, files: Rc<[DroppedFile]>) -> Self {
        Self {
            position,
            files,
            handled: Cell::new(false),
        }
    }

    /// Stop bubbling to ancestors: this node took the files.
    pub fn stop_propagation(&self) {
        self.handled.set(true);
    }

    pub fn is_handled(&self) -> bool {
        self.handled.get()
    }
}

/// Whether this platform has a file picker (all but HarmonyOS).
pub fn has_file_picker() -> bool {
    macroquad::input::has_file_picker()
}

/// The open picker's result, while a [`PickFiles`] waits for it.
#[derive(Default)]
struct Waiting {
    files: Option<Vec<PickedFile>>,
    waker: Option<Waker>,
}

mue_core::local! {
    static WAITING: RefCell<Option<Rc<RefCell<Waiting>>>> = const { RefCell::new(None) };
}

/// Open the system's file picker; resolves to the picked files when it
/// closes. Empty when it is dismissed, or when it cannot open: while
/// another picker is open, or where there is none. The [`App`](crate::App)
/// hands the result over, at the start of a frame.
pub fn pick_files(picker: FilePicker) -> PickFiles {
    let waiting = Rc::new(RefCell::new(Waiting::default()));
    let opened = WAITING.with_borrow(Option::is_none) && {
        // A result no one waited for is not this picker's.
        macroquad::input::take_picked_files();
        macroquad::input::open_file_picker(picker)
    };
    if opened {
        WAITING.set(Some(waiting.clone()));
    } else {
        waiting.borrow_mut().files = Some(Vec::new());
    }
    PickFiles { waiting }
}

/// The future of [`pick_files`].
pub struct PickFiles {
    waiting: Rc<RefCell<Waiting>>,
}

impl Future for PickFiles {
    type Output = Vec<PickedFile>;

    fn poll(self: Pin<&mut Self>, context: &mut Context<'_>) -> Poll<Vec<PickedFile>> {
        let mut waiting = self.waiting.borrow_mut();
        match waiting.files.take() {
            Some(files) => Poll::Ready(files),
            None => {
                waiting.waker = Some(context.waker().clone());
                Poll::Pending
            }
        }
    }
}

/// Hand a closed picker's files to the [`PickFiles`] waiting for them.
pub(crate) fn deliver_picked_files() {
    let Some(files) = macroquad::input::take_picked_files() else {
        return;
    };
    let Some(waiting) = WAITING.take() else {
        return;
    };
    let waker = {
        let mut waiting = waiting.borrow_mut();
        waiting.files = Some(files);
        waiting.waker.take()
    };
    if let Some(waker) = waker {
        waker.wake();
    }
}

fn accepts_drops(node: NodeRef) -> bool {
    Runtime::with(|rt| {
        rt.nodes
            .borrow()
            .get(node.id)
            .is_some_and(|node| !node.hooks.file_drop.is_empty())
    })
}

/// Deliver this frame's dropped files to the displayed roots, topmost
/// first: to the first whose nodes under the drop take files.
pub(crate) fn dispatch_dropped_files(roots: &[SceneRoot]) {
    let dropped = macroquad::input::get_dropped_files();
    if dropped.is_empty() {
        return;
    }
    let (x, y) = macroquad::input::get_dropped_files_position()
        .map_or_else(macroquad::input::mouse_position, |at| (at.x, at.y));
    let position = Vector::new(x, y);
    let files: Rc<[DroppedFile]> = dropped
        .into_iter()
        .filter_map(|file| {
            let name = file
                .path
                .as_ref()
                .and_then(|path| path.file_name())
                .map(|name| name.to_string_lossy().into_owned())
                .unwrap_or_default();
            // The web names a file in place of a path.
            let path = file.path.filter(|_| !cfg!(target_arch = "wasm32"));
            Some(DroppedFile {
                name,
                path,
                bytes: file.bytes?.into(),
            })
        })
        .collect();
    if files.is_empty() {
        return;
    }
    let event = FileDropEvent::new(position, files);
    for root in roots.iter().rev() {
        if root.input == RootInput::None || !root.bounds.contains(&position) {
            continue;
        }
        let path = hit_test(root.node, position);
        if path.iter().any(|node| accepts_drops(*node)) {
            mue_core::batch(|| {
                Runtime::with(|rt| {
                    for node in &path {
                        if event.is_handled() {
                            break;
                        }
                        rt.invoke_hook(node.id, |hooks| &mut hooks.file_drop, &event);
                    }
                })
            });
            return;
        }
        if root.input == RootInput::Modal {
            return;
        }
    }
}
