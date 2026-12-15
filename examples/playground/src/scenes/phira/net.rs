//! The Phira API, read from worker threads.
//!
//! Requests go to a few worker threads and their replies come back through
//! a channel that [`pump`] drains once a frame on the main thread, where the
//! callbacks run and set signals. Images are decoded (and shrunk) on the
//! workers; the main thread only uploads them.
//!
//! The demo only reads: it can sign in (a session token lives in memory
//! until the scene closes) and fetch charts, players, and records, but it
//! never uploads records, follows, or reports. On the web, where there are
//! no threads, every request fails and the screens fall back to the demo
//! charts.
use mue_core::prelude::*;
use mue_macroquad::paint::shader::SharedTexture;
use std::{cell::RefCell, collections::HashMap, rc::Rc};

pub const API: &str = "https://phira.5wyxi.com";

/// What a worker sends back.
#[cfg_attr(target_arch = "wasm32", allow(dead_code))]
enum Reply {
    Text(Result<String, String>),
    Image(Result<(u16, u16, Vec<u8>), String>),
}

type Callback = Box<dyn FnOnce(Reply)>;

mue::core::local! {
    /// Callbacks by request, with the scope that asked: a reply for a
    /// screen that has closed since is dropped instead of setting its
    /// disposed signals.
    static WAITING: RefCell<HashMap<u64, (Scope, Callback)>> = RefCell::default();
    /// The scope requests are made for, when not the current one.
    static OWNER: std::cell::Cell<Option<Scope>> = const { std::cell::Cell::new(None) };
    static NEXT: std::cell::Cell<u64> = const { std::cell::Cell::new(1) };
    static IMAGES: RefCell<HashMap<Rc<str>, Signal<Option<SharedTexture>>>> = RefCell::default();
    /// Owns what the scene caches for one visit (images and their textures,
    /// players, collections, stats) and their requests, until it opens again.
    static CACHE_OWNER: RefCell<Option<OwnedScope>> = const { RefCell::new(None) };
    static TOKEN: RefCell<Option<Rc<str>>> = const { RefCell::new(None) };
}

/// The session token, set by signing in.
pub fn set_token(token: Option<Rc<str>>) {
    TOKEN.with_borrow_mut(|slot| *slot = token);
}

pub fn token() -> Option<Rc<str>> {
    TOKEN.with_borrow(Clone::clone)
}

#[cfg(not(target_arch = "wasm32"))]
mod worker {
    use super::Reply;
    use std::collections::VecDeque;
    use std::sync::{Condvar, Mutex, OnceLock, mpsc};

    pub enum Kind {
        Get,
        Post(String),
        /// Decode, shrinking to at most this width.
        Image(u32),
        /// Decode, shrink to this width, and blur.
        Blurred(u32),
    }

    pub struct Job {
        pub id: u64,
        pub url: String,
        pub token: Option<String>,
        pub kind: Kind,
    }

    struct Pool {
        queue: Mutex<Queue>,
        ready: Condvar,
        replies: Mutex<mpsc::Receiver<(u64, SendReply)>>,
    }

    /// Jobs waiting for a worker. Requests for data go before images: a page
    /// full of covers would otherwise hold back the text the next page needs.
    #[derive(Default)]
    struct Queue {
        data: VecDeque<Job>,
        images: VecDeque<Job>,
    }

    impl Queue {
        fn take(&mut self, images_too: bool) -> Option<Job> {
            self.data.pop_front().or_else(|| if images_too { self.images.pop_front() } else { None })
        }
    }

    const WORKERS: usize = 6;
    /// Workers that never download images, so a request for data waits at
    /// most for another one.
    const DATA_ONLY: usize = 2;

    /// `Reply` without the main-thread parts.
    pub enum SendReply {
        Text(Result<String, String>),
        Image(Result<(u16, u16, Vec<u8>), String>),
    }

    fn pool() -> &'static Pool {
        static POOL: OnceLock<Pool> = OnceLock::new();
        POOL.get_or_init(|| {
            let (done, replies) = mpsc::channel();
            let agent = ureq::AgentBuilder::new()
                .timeout(std::time::Duration::from_secs(20))
                .user_agent("mue-playground")
                .build();
            for worker in 0..WORKERS {
                let (done, agent) = (done.clone(), agent.clone());
                std::thread::spawn(move || {
                    let images_too = worker >= DATA_ONLY;
                    loop {
                        let job = next(images_too);
                        let reply = run(&agent, &job);
                        if done.send((job.id, reply)).is_err() {
                            break;
                        }
                    }
                });
            }
            Pool { queue: Mutex::default(), ready: Condvar::new(), replies: Mutex::new(replies) }
        })
    }

    /// Wait for the next job this worker takes.
    fn next(images_too: bool) -> Job {
        let pool = pool();
        let mut queue = pool.queue.lock().unwrap();
        loop {
            if let Some(job) = queue.take(images_too) {
                return job;
            }
            queue = pool.ready.wait(queue).unwrap();
        }
    }

    fn error(error: ureq::Error) -> String {
        match error {
            ureq::Error::Status(status, response) => {
                let text = response.into_string().unwrap_or_default();
                // The API explains itself as {"error": ".."}.
                let detail = serde_json::from_str::<serde_json::Value>(&text)
                    .ok()
                    .and_then(|v| v.get("error").and_then(|e| e.as_str()).map(str::to_owned))
                    .unwrap_or(text);
                format!("HTTP {status}: {detail}")
            }
            other => other.to_string(),
        }
    }

    fn run(agent: &ureq::Agent, job: &Job) -> SendReply {
        let request = match &job.kind {
            Kind::Post(_) => agent.post(&job.url),
            _ => agent.get(&job.url),
        };
        let request = match &job.token {
            Some(token) => request.set("Authorization", &format!("Bearer {token}")),
            None => request,
        };
        match &job.kind {
            Kind::Get => SendReply::Text(request.call().map_err(error).and_then(|r| r.into_string().map_err(|e| e.to_string()))),
            Kind::Post(body) => SendReply::Text(
                request
                    .set("Content-Type", "application/json")
                    .send_string(body)
                    .map_err(error)
                    .and_then(|r| r.into_string().map_err(|e| e.to_string())),
            ),
            Kind::Image(width) | Kind::Blurred(width) => SendReply::Image((|| {
                // Downloaded files are kept in a cache folder, so the next
                // launch shows them without waiting for the network.
                let cached = cache_path(&job.url);
                let bytes = match std::fs::read(&cached) {
                    Ok(bytes) => bytes,
                    Err(_) => {
                        let response = request.call().map_err(error)?;
                        let mut bytes = Vec::new();
                        std::io::Read::read_to_end(&mut response.into_reader(), &mut bytes).map_err(|e| e.to_string())?;
                        if let Some(folder) = cached.parent() {
                            let _ = std::fs::create_dir_all(folder);
                            let _ = std::fs::write(&cached, &bytes);
                        }
                        bytes
                    }
                };
                let image = image::load_from_memory(&bytes).map_err(|e| e.to_string())?;
                let image = if image.width() > *width {
                    image.resize(*width, u32::MAX, image::imageops::FilterType::Triangle)
                } else {
                    image
                };
                let mut rgba = image.to_rgba8();
                if matches!(job.kind, Kind::Blurred(_)) {
                    // As Phira's ending screen: a Gaussian of radius 50 on
                    // a full-size illustration, here scaled to this copy.
                    let radius = (rgba.width() as f32 * 50. / 2048.).round().max(2.) as usize;
                    super::blur(&mut rgba, radius);
                }
                Ok((rgba.width() as u16, rgba.height() as u16, rgba.into_raw()))
            })()),
        }
    }

    /// Where the image at `url` is cached: the system's temporary folder,
    /// named by a hash of the URL.
    fn cache_path(url: &str) -> std::path::PathBuf {
        use std::hash::{Hash, Hasher};
        let mut hasher = std::collections::hash_map::DefaultHasher::new();
        url.hash(&mut hasher);
        std::env::temp_dir().join("mue-phira-images").join(format!("{:016x}", hasher.finish()))
    }

    pub fn send(job: Job) {
        let pool = pool();
        let mut queue = pool.queue.lock().unwrap();
        match job.kind {
            Kind::Image(_) | Kind::Blurred(_) => queue.images.push_back(job),
            Kind::Get | Kind::Post(_) => queue.data.push_back(job),
        }
        // Wake every worker: one that only takes data may not take this job.
        pool.ready.notify_all();
    }

    pub fn drain() -> Vec<(u64, Reply)> {
        let Ok(replies) = pool().replies.try_lock() else { return Vec::new() };
        replies
            .try_iter()
            .map(|(id, reply)| {
                (
                    id,
                    match reply {
                        SendReply::Text(text) => Reply::Text(text),
                        SendReply::Image(image) => Reply::Image(image),
                    },
                )
            })
            .collect()
    }
}

fn enqueue(url: String, kind: Kind, callback: Callback) {
    let id = NEXT.with(|next| {
        let id = next.get();
        next.set(id + 1);
        id
    });
    let owner = OWNER.get().unwrap_or_else(current_scope);
    WAITING.with_borrow_mut(|waiting| waiting.insert(id, (owner, callback)));
    #[cfg(not(target_arch = "wasm32"))]
    worker::send(worker::Job {
        id,
        url,
        token: token().map(|t| t.to_string()),
        kind: match kind {
            Kind::Get => worker::Kind::Get,
            Kind::Post(body) => worker::Kind::Post(body),
            Kind::Image(width) => worker::Kind::Image(width),
            Kind::Blurred(width) => worker::Kind::Blurred(width),
        },
    });
    #[cfg(target_arch = "wasm32")]
    {
        let _ = (url, kind);
        if let Some((_, callback)) = WAITING.with_borrow_mut(|waiting| waiting.remove(&id)) {
            callback(Reply::Text(Err("No network on the web build".into())));
        }
    }
}

// The web build has no workers to read these.
#[cfg_attr(target_arch = "wasm32", allow(dead_code))]
enum Kind {
    Get,
    Post(String),
    Image(u32),
    Blurred(u32),
}

/// Run the callbacks of finished requests. Call once a frame.
pub fn pump() {
    #[cfg(not(target_arch = "wasm32"))]
    for (id, reply) in worker::drain() {
        let Some((owner, callback)) = WAITING.with_borrow_mut(|waiting| waiting.remove(&id)) else {
            continue;
        };
        if owner.is_null() || owner.is_alive() {
            // Requests a reply makes belong to the same owner.
            for_scope(owner, || callback(reply));
        }
    }
}

/// Make the requests in `f` for `owner`: their replies are dropped once
/// `owner` is disposed. Requests made while building a screen belong to
/// the scope being built already; a watch that asks later (the next page
/// of a list) runs in no particular scope and names its screen's here.
pub fn for_scope<R>(owner: Scope, f: impl FnOnce() -> R) -> R {
    let previous = OWNER.replace(Some(owner));
    let result = f();
    OWNER.set(previous);
    result
}

/// Forget pending callbacks (their signals are going away) and free what the
/// last visit cached. Each cache's own `reset` empties its map.
pub fn reset() {
    WAITING.with_borrow_mut(HashMap::clear);
    IMAGES.with_borrow_mut(HashMap::clear);
    CACHE_OWNER.with_borrow_mut(Option::take);
}

/// The scope for values kept for the rest of the visit, whoever asked first.
pub fn cache_scope() -> Scope {
    CACHE_OWNER.with_borrow_mut(|owner| owner.get_or_insert_with(OwnedScope::new).scope())
}

fn parse<T: serde::de::DeserializeOwned>(reply: Reply) -> Result<T, String> {
    match reply {
        Reply::Text(Ok(text)) => serde_json::from_str(&text).map_err(|e| format!("Unexpected reply: {e}")),
        Reply::Text(Err(error)) => Err(error),
        Reply::Image(_) => Err("Unexpected image".into()),
    }
}

/// GET `path` (from the API root) and parse it as JSON.
pub fn get<T: serde::de::DeserializeOwned + 'static>(path: &str, done: impl FnOnce(Result<T, String>) + 'static) {
    enqueue(format!("{API}{path}"), Kind::Get, Box::new(move |reply| done(parse(reply))));
}

/// GET `path` (from the API root) as text.
pub fn get_text(path: &str, done: impl FnOnce(Result<String, String>) + 'static) {
    enqueue(
        format!("{API}{path}"),
        Kind::Get,
        Box::new(move |reply| {
            done(match reply {
                Reply::Text(text) => text,
                Reply::Image(_) => Err("Unexpected image".into()),
            })
        }),
    );
}

/// POST JSON to `path` and parse the reply.
pub fn post<T: serde::de::DeserializeOwned + 'static>(
    path: &str,
    body: &serde_json::Value,
    done: impl FnOnce(Result<T, String>) + 'static,
) {
    enqueue(format!("{API}{path}"), Kind::Post(body.to_string()), Box::new(move |reply| done(parse(reply))));
}

/// A request's state, for a screen to show.
#[derive(Clone, Debug, PartialEq)]
pub enum Load<T> {
    Loading,
    Ready(T),
    Failed(Rc<str>),
}

impl<T> Load<T> {
    pub fn ready(&self) -> Option<&T> {
        match self {
            Self::Ready(value) => Some(value),
            _ => None,
        }
    }
}

/// GET `path` into a signal that starts as `Loading`.
pub fn fetch<T: serde::de::DeserializeOwned + Clone + PartialEq + 'static>(path: &str) -> Signal<Load<T>> {
    let state = signal(Load::Loading);
    get(path, move |result: Result<T, String>| {
        let _ = state.try_set(match result {
            Ok(value) => Load::Ready(value),
            Err(error) => Load::Failed(error.into()),
        });
    });
    state
}

/// An image from `url`, shrunk to at most `width` pixels wide, once it has
/// loaded. Loaded once per URL and kept for the scene.
pub fn image(url: &str, width: u32) -> ReadSignal<Option<SharedTexture>> {
    load_image(url, Kind::Image(width))
}

/// An image from `url` shrunk to `width` pixels and blurred on a worker
/// (a Gaussian, as Phira's ending screen), so drawing it costs one quad.
pub fn blurred(url: &str, width: u32) -> ReadSignal<Option<SharedTexture>> {
    load_image(url, Kind::Blurred(width))
}

/// Three box blurs of `radius` across and down, close to a Gaussian.
pub fn blur(image: &mut image::RgbaImage, radius: usize) {
    let (w, h) = (image.width() as usize, image.height() as usize);
    let mut pixels: Vec<[f32; 3]> = image.pixels().map(|p| [p[0] as f32, p[1] as f32, p[2] as f32]).collect();
    let mut line: Vec<[f32; 3]> = Vec::new();
    // One pass of a running sum over a line of `n` pixels `step` apart,
    // starting at `first`, with the edges extended.
    let mut pass = |pixels: &mut Vec<[f32; 3]>, first: usize, step: usize, n: usize| {
        line.clear();
        line.extend((0..n).map(|i| pixels[first + i * step]));
        let at = |i: isize| line[i.clamp(0, n as isize - 1) as usize];
        let r = radius as isize;
        let scale = 1. / (2 * r + 1) as f32;
        let mut sum = [0_f32; 3];
        for i in -r..=r {
            let p = at(i);
            for c in 0..3 {
                sum[c] += p[c];
            }
        }
        for i in 0..n as isize {
            pixels[first + i as usize * step] = [sum[0] * scale, sum[1] * scale, sum[2] * scale];
            let (add, sub) = (at(i + r + 1), at(i - r));
            for c in 0..3 {
                sum[c] += add[c] - sub[c];
            }
        }
    };
    for _ in 0..3 {
        for y in 0..h {
            pass(&mut pixels, y * w, 1, w);
        }
        for x in 0..w {
            pass(&mut pixels, x, w, h);
        }
    }
    for (p, value) in image.pixels_mut().zip(pixels) {
        *p = image::Rgba([value[0] as u8, value[1] as u8, value[2] as u8, 255]);
    }
}

fn load_image(url: &str, kind: Kind) -> ReadSignal<Option<SharedTexture>> {
    let key: Rc<str> = match kind {
        Kind::Blurred(width) => Rc::from(format!("{url}#blur{width}")),
        Kind::Image(width) => Rc::from(format!("{url}#{width}")),
        _ => Rc::from(url),
    };
    if let Some(found) = IMAGES.with_borrow(|images| images.get(&key).copied()) {
        return *found;
    }
    let owner = cache_scope();
    let slot = owner.run(|| signal(None));
    IMAGES.with_borrow_mut(|images| images.insert(key, slot));
    // Images are kept for the scene, whoever asked first.
    for_scope(owner, || enqueue(
        url.to_string(),
        kind,
        Box::new(move |reply| {
            if let Reply::Image(Ok((w, h, bytes))) = reply {
                let texture = macroquad::texture::Texture2D::from_rgba8(w, h, &bytes);
                texture.set_filter(macroquad::texture::FilterMode::Linear);
                let _ = slot.try_set(Some(texture.into()));
            }
        }),
    ));
    *slot
}

/// A chart illustration's small version (as the website shows on cards).
pub fn thumbnail(url: &str) -> ReadSignal<Option<SharedTexture>> {
    image(&format!("{url}.thumbnail"), 640)
}
