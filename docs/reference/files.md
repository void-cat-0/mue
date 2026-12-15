# Files from the system

[Reference contents][guide-reference] · [Related reference][tasks-reference]

- [Pick files](#pick-files)
- [Read a picked file](#read-a-picked-file)
- [Drop files on a node](#drop-files-on-a-node)
- [Platforms](#platforms)

## Pick files

`mue_macroquad::input::files::pick_files` opens the system's file picker and
returns a future that resolves to the picked files when it closes. Await it in
a task. A `FilePicker` says what to offer: a `FileKind` (`Any`, `Image`,
`Video`, `Audio`, or `Media` for pictures and videos), whether more than one
file can be picked, and optionally the extensions that desktop pickers and the
web offer instead of the kind's own.

```rust,no_run
use mue::core::{prelude::*, task::spawn};
use mue::renderer::input::files::{FileKind, FilePicker, pick_files};

let names = signal(Vec::<String>::new());
let choose = move || {
    spawn(async move {
        let picker = FilePicker::new(FileKind::Image).multiple(true);
        let files = pick_files(picker).await;
        names.set(files.into_iter().map(|file| file.name).collect());
    })
    .detach();
};
# let _ = choose;
```

The result is empty when the person dismisses the picker, and also when it
cannot open: while another picker is open, or on a platform without one
(`has_file_picker()` says which). Browsers open a picker only in answer to a
press or a key, so start it from a tap or key handler. The App hands the
result over at the start of a frame; outside an App, nothing resolves the
future.

To pick files of your own format, narrow the picker to its extensions:

```rust,no_run
use mue::renderer::input::files::{FileKind, FilePicker};

let charts = FilePicker::new(FileKind::Any).extensions(&["zip", "pez"]);
# let _ = charts;
```

Phones have no extension filter: Android maps the extensions it knows to
types and otherwise offers every file; iOS offers the kind.

## Read a picked file

A `PickedFile` has the `name` the person saw and, except on the web, the
`path` where it is. `bytes()` reads its contents: from disk, or on the web
from what the browser handed over. On Android and iOS, `path` is a copy in the
app's cache, kept until the next picker closes; copy the file elsewhere to
keep it longer. Reading a large video is slow, so read it in a blocking task
(see the [task reference][tasks-reference]) rather than on the UI thread.

## Drop files on a node

Files dragged from the desktop and dropped on the window go to the node under
the drop, then bubble to its ancestors until a handler calls
`stop_propagation`. Register a handler with `on_file_drop`:

```rust,no_run
use mue::components::{stack, text};
use mue::core::prelude::*;
use mue::renderer::{input::files::FileDropEvent, style::{Styleable, StyleableExt}};

let count = signal(0usize);
let zone = stack()
    .on_file_drop(move |event: &FileDropEvent| {
        event.stop_propagation();
        count.set(event.files.len());
    })
    .children(text("Drop files here"));
# let _ = zone;
```

Each `DroppedFile` carries its `name`, its `path` (`None` on the web), and its
`bytes`. `event.position` is where the files were dropped, in logical pixels.
A drop reaches the topmost layer whose nodes under it take files; a modal
layer refuses drops meant for the page behind it. Folders and files that
cannot be read are left out.

The App takes the dropped files from macroquad, so
`macroquad::input::get_dropped_files` returns nothing while an App runs.
Platforms report a drop only when it lands: there is no event while files are
dragged over the window.

## Platforms

| Platform | Picker | Drops |
| --- | --- | --- |
| Windows | The shell's file dialog | Yes |
| macOS | `NSOpenPanel` | Yes |
| Linux (X11, Wayland) | zenity or kdialog, whichever is installed | Yes |
| Android | The photo picker for pictures and videos (Android 13 and later), the document picker otherwise | No |
| iOS | The photo picker for pictures and videos, the document picker otherwise | No |
| Web | The browser's file input | Yes |
| OpenHarmony | None | No |

Only Windows has been tested interactively; the other bridges compile for
their targets but have not run on devices. On Linux without zenity or kdialog,
the picker closes at once with no files. On iOS a picked HEIC photo is handed
over as JPEG, since most image decoders cannot read HEIC.

[guide-reference]: index.md
[tasks-reference]: tasks.md
