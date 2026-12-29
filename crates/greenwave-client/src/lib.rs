//! Green Wave's client, native and in the browser.
//!
//! `game` is the game as the player holds it, `hud` its panels, `view` its picture; `app` joins
//! them to a window and `stage` to image files.
mod camera;
mod controls;
mod game;
mod gpu;
mod hud;
mod kit;
mod sound;
mod store;
mod ui;
mod view;
mod words;

mod app;
#[cfg(not(target_arch = "wasm32"))]
mod stage;

fn log(message: &str) {
    #[cfg(not(target_arch = "wasm32"))]
    eprintln!("{message}");
    #[cfg(target_arch = "wasm32")]
    web_sys::console::warn_1(&message.into());
}

/// Tells the player why the game cannot run.
fn fail(message: &str) {
    log(message);
    #[cfg(target_arch = "wasm32")]
    web::show_failure(message);
}

#[cfg(not(target_arch = "wasm32"))]
const USAGE: &str = "greenwave-client [FILE.osm|FILE.osm.pbf|FILE.osm.gz]
greenwave-client --screenshot DIRECTORY [--size WIDTHxHEIGHT] [--only NAME,…]
greenwave-client --frames N [--size WIDTHxHEIGHT]

Without a window, WGPU_FORCE_FALLBACK_ADAPTER=1 draws on the CPU.";

/// Runs the native client.
#[cfg(not(target_arch = "wasm32"))]
pub fn run() {
    let mut args = std::env::args().skip(1);
    let mut size = (1280, 720);
    let mut file = None;
    let mut pictures = None;
    let mut only = None;
    let mut frames = None;
    while let Some(arg) = args.next() {
        if !arg.starts_with('-') {
            file = Some(std::path::PathBuf::from(arg));
            continue;
        }
        let value = args.next();
        let understood = match arg.as_str() {
            "--frames" => {
                frames = value.as_deref().and_then(|value| value.parse().ok());
                frames.is_some()
            }
            "--size" => {
                let parsed = value.as_deref().and_then(|value| {
                    let (width, height) = value.split_once('x')?;
                    Some((width.parse().ok()?, height.parse().ok()?))
                });
                size = parsed.unwrap_or(size);
                parsed.is_some()
            }
            "--screenshot" => {
                pictures = value.map(std::path::PathBuf::from);
                pictures.is_some()
            }
            "--only" => {
                only = value;
                only.is_some()
            }
            _ => false,
        };
        if !understood {
            eprintln!("{USAGE}");
            std::process::exit(2);
        }
    }
    let done = match (pictures, frames) {
        (Some(directory), _) => stage::pictures(&directory, size, only.as_deref()),
        (None, Some(frames)) => stage::frames(frames, size),
        (None, None) => app::run(file),
    };
    if let Err(error) = done {
        fail(&error);
        std::process::exit(1);
    }
}

#[cfg(target_arch = "wasm32")]
mod web {
    use std::cell::RefCell;
    use std::collections::BTreeMap;

    use wasm_bindgen::prelude::*;
    use wasm_bindgen_futures::JsFuture;

    thread_local! {
        /// A file the page has read and the game has not taken yet, or why there is none.
        static INBOX: RefCell<Option<(String, Result<Vec<u8>, String>)>> = const { RefCell::new(None) };
        /// What the page was told last.
        static TOLD: RefCell<BTreeMap<&'static str, String>> = const { RefCell::new(BTreeMap::new()) };
    }

    #[wasm_bindgen(start)]
    pub fn start() {
        std::panic::set_hook(Box::new(|info| {
            console_error_panic_hook::hook(info);
            show_failure(&info.to_string());
        }));
        if let Err(error) = super::app::run() {
            super::fail(&error);
        }
    }

    /// The value of `name` in the page's address.
    pub fn query(name: &str) -> Option<String> {
        let search = web_sys::window()?.location().search().ok()?;
        web_sys::UrlSearchParams::new_with_str(&search)
            .ok()?
            .get(name)
    }

    /// The largest file the game reads, in bytes: the page asks before it loads one.
    #[wasm_bindgen]
    #[must_use]
    pub fn largest_file() -> f64 {
        greenwave_sim::import::LARGEST_FILE as f64
    }

    /// The page hands over a file the player chose.
    #[wasm_bindgen]
    pub fn open_file(name: String, bytes: Vec<u8>) {
        INBOX.with_borrow_mut(|inbox| *inbox = Some((name, Ok(bytes))));
    }

    /// The file chosen is larger than that, so the page has not loaded it.
    #[wasm_bindgen]
    pub fn refuse_file(bytes: f64) {
        let why = greenwave_sim::import::too_large(bytes as u64);
        INBOX.with_borrow_mut(|inbox| *inbox = Some((String::new(), Err(why))));
    }

    pub fn arrived() -> Option<(String, Result<Vec<u8>, String>)> {
        INBOX.with_borrow_mut(Option::take)
    }

    fn document() -> Option<web_sys::Document> {
        web_sys::window()?.document()
    }

    /// Opens the browser's own dialog for a file. The page's script reads what is chosen.
    pub fn ask_for_file() {
        let input = document().and_then(|document| document.get_element_by_id("file"));
        if let Some(input) = input.and_then(|input| input.dyn_into::<web_sys::HtmlElement>().ok()) {
            input.click();
        }
    }

    /// The archives of the models, which the page has beside the program.
    pub async fn fetch_kits() -> Result<crate::kit::Archives, String> {
        let fetch = |name: &str| {
            let answer = web_sys::window().map(|window| window.fetch_with_str(name));
            async move {
                let failed = |error: JsValue| format!("the models did not arrive: {error:?}");
                let answer = JsFuture::from(answer.ok_or("no window")?).await;
                let answer: web_sys::Response = answer.map_err(failed)?.unchecked_into();
                if !answer.ok() {
                    return Err(format!("the models did not arrive: {}", answer.status()));
                }
                let bytes = JsFuture::from(answer.array_buffer().map_err(failed)?);
                Ok(js_sys::Uint8Array::new(&bytes.await.map_err(failed)?).to_vec())
            }
        };
        // Both at once.
        let (vehicles, street) = (fetch(crate::kit::VEHICLES), fetch(crate::kit::STREET));
        let (vehicles, street) = (vehicles.await?, street.await?);
        Ok(crate::kit::Archives { vehicles, street })
    }

    /// Writes into the page's `#failure`.
    pub fn show_failure(message: &str) {
        if let Some(place) = document().and_then(|document| document.get_element_by_id("failure")) {
            place.set_text_content(Some(message));
        }
    }

    /// Notes something about the game on the page's body, where a check can read it.
    pub fn tell(name: &'static str, value: String) {
        TOLD.with_borrow_mut(|told| {
            if told.get(name) == Some(&value) {
                return;
            }
            if let Some(body) = document().and_then(|document| document.body()) {
                let _ = body.set_attribute(name, &value);
            }
            told.insert(name, value);
        });
    }
}
