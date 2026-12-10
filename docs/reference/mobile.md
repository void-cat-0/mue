# Touch and mobile

[Reference contents][guide-reference] · [Related reference][text-input-reference]

- [Touch targets](#touch-targets)
- [Hover on touch screens](#hover-on-touch-screens)
- [Back navigation](#back-navigation)
- [Scrolling patterns](#scrolling-patterns)
- [Swipe actions](#swipe-actions)
- [Soft keyboard](#soft-keyboard)
- [Haptics and sounds](#haptics-and-sounds)
- [Limitations](#limitations)

## Touch targets

`hit-slop` and `min-hit-size` grow a node's pointer hit area without changing
its layout or paint ([style reference][style-reference]). `button` uses
`min-hit-size: 44px`, so compact buttons stay easy to touch. Nodes hidden with
`display: none` are neither drawn nor hit-tested.

## Hover on touch screens

A finger has no hover. After a touch, mouse events that the platform
emulates from it are ignored for a short grace period, so a tapped control
does not stay in its hover style. `mue_macroquad::input::hover::hover_capable()`
is a signal that is true while the most recent pointer can hover (a mouse or
pen); `use_media_query("(hover: none)")` reads the same value.

## Back navigation

`mue_macroquad::input::back` routes back presses to a stack of handlers, like
Android's `OnBackPressedDispatcher`. A back press comes from the Android back
button or back gesture, from Escape or the Back key when no focused control
handles it, or from `dispatch_back()`.

```rust
use mue::prelude::*;
use mue::renderer::input::back::use_back_handler;

let owner = OwnedScope::new();
owner.run(|| {
    let editing = signal(true);
    // While editing, back leaves edit mode instead of the page.
    use_back_handler(editing, move || editing.set(false));
});
```

`use_back_handler(enabled, handler)` registers a handler for the lifetime
of the current scope. The handler enabled most recently wins, so an overlay
that opened last closes first; `overlay_host` registers one while it is
open. With no enabled handler, the fallback runs: it closes the app on
Android and does nothing elsewhere. Replace it with `set_back_fallback`, and
check `can_go_back()` to show a back button only when one would act.

`back_swipe()` turns a rightward swipe from the left edge into a back press,
as on iOS. Wrap a page in it; `.edge(px)` (default 24) and `.distance(px)`
(default 80) tune the gesture. It claims the touch only once the motion is
clearly a back swipe, so taps and vertical scrolling near the edge still
work.

## Scrolling patterns

`scroll_area` supports:

- `.on_refresh(refreshing, action)`: pull to refresh. Pulling past the
  threshold runs `action` and sets `refreshing`; the indicator stays until the
  application sets `refreshing` back to false.
- `.on_reach_end(threshold, action)`: runs `action` once when the end comes
  within `threshold` pixels, then again after the content grows (load more).
- `.handle(ScrollAreaHandle)`: scroll from code with `scroll_to`,
  `scroll_by`, `scroll_to_top`, `scroll_to_end`, and `scroll_into_view`,
  each optionally animated.
- `ScrollOptions { fade_edges: 32., .. }`: fade the content out over 32
  pixels at each edge with more content beyond it, growing in as it
  scrolls away from that end (a tab strip whose labels would otherwise
  end mid-letter). It is a mask, so text, images, and shapes all fade.
- `.scrollbar_insets(Edges)`: keep the overlay scrollbars inside the
  viewport's edges, as iOS's scroll indicator insets; inset the top by the
  height of a translucent header that the content scrolls under.
- Focus reveal: when focus moves to a node inside the area (by Tab or a
  tapped field), the innermost scroll area scrolls it into view, above the
  soft keyboard.

A one-axis scroll area is a relayout boundary, as scroll containers are in
browsers: its content is laid out on its own against the viewport, so a
change outside it never lays the content out again, and a change inside it
stops at the area. Without a fixed size along the scroll axis the area still
grows with its content, up to its max size. While scrolling, content far out
of view (beyond the viewport by the drawing margin) is not published: its
rects stay where they were until it comes back into view or changes, like
`content-visibility: auto`. A long list in order down the axis is drawn and
published by binary search over its rows, so a list of 20,000 rows scrolls
as cheaply as one of 20.

`transition_group(list, key, view)` (Vue's `<TransitionGroup>`) animates
keyed list changes: added items enter and removed items leave with a
`PresenceAnimation`, and the remaining items slide to their new positions.

## Swipe actions

`swipe_actions(content)` reveals actions behind a list row, as in mail apps:

```rust
use mue::components::{swipe_actions, text};
use mue::prelude::*;

let row = swipe_actions(text("Message from Ada"))
    .leading(button("Archive").style(style! { height: 100%; }))
    .trailing(button("Delete").style(style! { height: 100%; }))
    .on_full_swipe_trailing(|| println!("deleted"));
```

The actions sit in a row as tall as the item; a button has its own height,
so `height: 100%` makes it fill the row. Releasing past half the actions'
width keeps them open; swiping past 60%
of the row runs the full-swipe action. Tapping the row or opening another
row closes it.

## Soft keyboard

On Android, iOS, and the web the platform reports the soft keyboard's
frame. The window does not shrink when the keyboard opens, so layouts and
anything sized from the window stay put; the keyboard covers the bottom of
the window. `use_keyboard()` returns its `visible`, `inset`, and `frame`
signals, and scroll areas keep the focused field visible above it. `use_safe_area()`
returns the insets for notches and system bars. See [text input and
IME][text-input-reference] for input methods.

## Haptics and sounds

`mue_macroquad::input::feedback` plays interaction feedback:

- `haptic(HapticStyle)` uses the platform by default: Android
  `performHapticFeedback`, iOS feedback generators, and `navigator.vibrate`
  on the web. It does nothing on desktop.
- `sound(SoundCue)` plays a short built-in sample with the `sound` feature
  (of `mue` or `mue-macroquad`), through [sasa](https://github.com/Mivik/sasa):
  cpal on Windows, macOS, Linux, and iOS, oboe on Android, the system audio
  on OpenHarmony. The output opens on the first sound and closes when the
  `App` is dropped. `set_sound_sample(cue, bytes)` replaces a sample with
  the application's own file (WAV, OGG, FLAC, MP3, AAC) until then, and
  `set_sound_volume` scales them all. On Android, oboe needs the shared C++
  runtime: package `libc++_shared.so` from the NDK with the app. The web
  and builds without the feature stay silent unless the application
  installs a handler with `set_sound_handler`; a handler can still call
  `play_sound` for the built-in sample.
- `set_haptic_handler` replaces haptics, for example to honor a settings
  switch.

The `Haptic` and `Sound` directives play feedback when a node is pressed,
tapped, or long-pressed ([directives][conventions-reference]).

## Thread-locals on Android

Rust on Android stores every `std::thread_local!` static in its own POSIX
key, and Android allows a process about 128 keys, some taken by the system.
An app that passes the limit crashes the first time it touches one more.
mue declares its own thread-locals with `mue::core::local!`, which takes the
same syntax and puts all of them behind one key on Android (elsewhere it is
`std::thread_local!`). Declare an app's thread-locals with it too:

```
use std::cell::Cell;

mue::core::local! {
    static TAPS: Cell<u32> = const { Cell::new(0) };
}

TAPS.set(TAPS.get() + 1);
```

## Limitations

- Only Windows has been tested interactively. The other platform bridges
  compile for their targets but have not run on devices.
- An edge swipe that starts over an open overlay goes to the overlay, not to
  the `back_swipe` beneath it, because overlays are teleported above the
  page. Back presses from the system or Escape still reach the overlay's
  handler.
- OpenHarmony is not supported.

[guide-reference]: index.md
[style-reference]: style.md
[text-input-reference]: text-input.md
[conventions-reference]: component-conventions.md#composables-and-directives
