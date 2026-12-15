//! Files from the system: the file picker for each kind, and a zone that
//! takes files dropped on the window.

use super::controls::*;
use macroquad::texture::{Image, Texture2D};
use mue_components::*;
use mue_core::{prelude::*, task::spawn};
use mue_macroquad::{
    input::files::{FileDropEvent, FileKind, FilePicker, has_file_picker, pick_files},
    node::keyed,
    paint::shader::SharedTexture,
    style::Styleable,
};
use std::rc::Rc;

const PAGE: &str = "Files";

/// A file the page shows: its name, size, where it is, and a preview when
/// it is a picture.
#[derive(Clone)]
struct Shown {
    name: String,
    size: usize,
    path: Option<String>,
    preview: Option<SharedTexture>,
}

/// What a card shows, numbered so a new list replaces the old one even
/// when it looks the same.
#[derive(Clone)]
struct Listing {
    number: u32,
    files: Rc<[Shown]>,
    /// A line under the files.
    caption: Option<Rc<str>>,
}

impl PartialEq for Listing {
    fn eq(&self, other: &Self) -> bool {
        self.number == other.number
    }
}

impl Listing {
    fn empty() -> Self {
        Self { number: 0, files: Rc::from([]), caption: None }
    }
}

fn shown(name: String, bytes: &[u8], path: Option<String>) -> Shown {
    // Decoding a large photo takes a moment; a page of thumbnails is fine.
    let preview = Image::from_file_with_format(bytes, None)
        .ok()
        .map(|image| SharedTexture::from(Texture2D::from_image(&image)));
    Shown { name, size: bytes.len(), path, preview }
}

fn size_text(size: usize) -> String {
    match size {
        0..1024 => format!("{size} B"),
        1024..1_048_576 => format!("{:.1} KB", size as f32 / 1024.),
        _ => format!("{:.1} MB", size as f32 / 1_048_576.),
    }
}

/// One file: a thumbnail when it is a picture, its name, size, and path.
fn file_row(file: &Shown) -> Node {
    let thumbnail: Vec<Node> = file
        .preview
        .clone()
        .map(|texture| {
            image(texture)
                .object_fit(ObjectFit::Cover)
                .style(style! {
                    width: 3rem; height: 3rem; flex: none;
                    border-radius: {system::radius::SM};
                })
                .into_node()
        })
        .into_iter()
        .collect();
    let details = format!(
        "{} · {}",
        size_text(file.size),
        file.path.as_deref().unwrap_or("contents only")
    );
    flexbox()
        .style(style! {
            width: 100%; min-width: 0px;
            gap: 0.75rem;
            align-items: center;
        })
        .children((
            thumbnail,
            stack()
                .style(style! { flex: 1; min-width: 0px; gap: 0.125rem; })
                .children((para(Rc::<str>::from(file.name.as_str())), hint(Rc::<str>::from(details)))),
        ))
        .into_node()
}

/// The files of a listing; before the first, `before`; after an empty
/// one, `none`.
fn file_list(listing: Signal<Listing>, before: &'static str, none: &'static str) -> Node {
    flexbox()
        .style(style! { width: 100%; min-width: 0px; })
        .children(keyed(listing, move |listing| {
            let mut lines: Vec<Node> = listing.files.iter().map(file_row).collect();
            if lines.is_empty() {
                lines.push(hint(if listing.number == 0 { before } else { none }));
            }
            lines.extend(listing.caption.clone().map(hint));
            stack()
                .style(style! { width: 100%; min-width: 0px; gap: 0.5rem; })
                .children(lines)
                .into_node()
        }))
        .into_node()
}

fn picker_card() -> Node {
    let multiple = signal(false);
    let picked = signal(Listing::empty());
    let kinds = [
        ("Any file", FileKind::Any),
        ("Images", FileKind::Image),
        ("Videos", FileKind::Video),
        ("Audio", FileKind::Audio),
        ("Photos and videos", FileKind::Media),
    ];
    let open = move |kind: FileKind| {
        spawn(async move {
            let files = pick_files(FilePicker::new(kind).multiple(multiple.get_untracked())).await;
            let files = files
                .iter()
                .map(|file| {
                    let bytes = file.bytes().unwrap_or_default();
                    let path = file.path.as_ref().map(|path| path.display().to_string());
                    shown(file.name.clone(), &bytes, path)
                })
                .collect();
            picked.update(|listing| *listing = Listing { number: listing.number + 1, files, caption: None });
        })
        .detach();
    };
    let buttons: Vec<Node> = kinds
        .into_iter()
        .map(|(label, kind)| {
            button(label)
                .disabled(!has_file_picker())
                .on_activate(move || open(kind))
                .into_node()
        })
        .collect();
    card(
        "File picker",
        (
            switch().checked(multiple).label("Pick several"),
            row(buttons),
            file_list(
                picked,
                if has_file_picker() { "No files picked yet" } else { "This platform has no file picker" },
                "Nothing picked",
            ),
        ),
    )
}

fn drop_card() -> Node {
    let dropped = signal(Listing::empty());
    let zone = stack()
        .style(style! {
            width: 100%; min-width: 0px;
            min-height: 7rem;
            padding: {(system::space(4.),)};
            gap: 0.75rem;
            justify-content: center;
            border-radius: {system::radius::LG};
            border-width: 1px;
            border-color: {border()};
            background: {raised()};
        })
        .on_file_drop(move |event: &FileDropEvent| {
            event.stop_propagation();
            let caption = format!("Dropped at {:.0}, {:.0}", event.position.x, event.position.y);
            let files = event
                .files
                .iter()
                .map(|file| {
                    let path = file.path.as_ref().map(|path| path.display().to_string());
                    shown(file.name.clone(), &file.bytes, path)
                })
                .collect();
            dropped.update(|listing| {
                *listing = Listing { number: listing.number + 1, files, caption: Some(Rc::from(caption)) }
            });
        })
        .children(file_list(dropped, "Drop files here", "Nothing readable was dropped"));
    card("Drop files", zone)
}

pub fn page() -> Node {
    page_body((
        picker_card(),
        drop_card(),
        checklist(
            PAGE,
            &[
                "Each kind opens the system's picker offering only that kind",
                "Pick several takes more than one file; off, only one",
                "A picked or dropped picture shows its thumbnail and size",
                "Closing the picker without a file shows Nothing picked",
                "Photos and videos opens the photo library on phones",
                "Files dropped on the box list there; dropped elsewhere, nothing",
                "A dropped folder is left out",
            ],
        ),
    ))
}
