//! Valódi beszédfelismerő: Parakeet TDT v3 a whisper.cpp `parakeet` könyvtárán át.
//! A könyvtárat futásidőben töltjük be, így a fordításhoz nem kell C++ eszközlánc.

use crate::audio::{trim_silence, AudioClip};
use crate::model::{ModelStore, LIBRARIES};
use crate::stt::{SttEngine, SttOptions, Word};
use crate::{Error, Result};
use libloading::Library;
use std::ffi::{c_char, c_int, c_void, CStr, CString};
use std::path::{Path, PathBuf};
use std::ptr::NonNull;

/// A `parakeet_full_params` tükre a rögzített (b5907) kiadásból.
#[repr(C)]
#[derive(Clone, Copy)]
struct FullParams {
    strategy: c_int,
    n_threads: c_int,
    offset_ms: c_int,
    duration_ms: c_int,
    no_context: bool,
    audio_ctx: c_int,
    /// Öt visszahívás és a hozzájuk tartozó adat; egyiket sem használjuk.
    callbacks: [*mut c_void; 10],
}

#[repr(C)]
#[derive(Clone, Copy)]
struct ContextParams {
    use_gpu: bool,
    gpu_device: c_int,
}

type LogFn = unsafe extern "C" fn(c_int, *const c_char, *mut c_void);

struct Api {
    init: unsafe extern "C" fn(*const c_char, ContextParams) -> *mut c_void,
    free: unsafe extern "C" fn(*mut c_void),
    default_params: unsafe extern "C" fn(c_int) -> *mut FullParams,
    free_params: unsafe extern "C" fn(*mut FullParams),
    full: unsafe extern "C" fn(*mut c_void, FullParams, *const f32, c_int) -> c_int,
    segments: unsafe extern "C" fn(*mut c_void) -> c_int,
    tokens: unsafe extern "C" fn(*mut c_void, c_int) -> c_int,
    token_id: unsafe extern "C" fn(*mut c_void, c_int, c_int) -> c_int,
    token_p: unsafe extern "C" fn(*mut c_void, c_int, c_int) -> f32,
    token_str: unsafe extern "C" fn(*mut c_void, c_int) -> *const c_char,
    /// A függvénymutatók addig élnek, amíg a könyvtárak.
    _libraries: [Library; 2],
}

unsafe extern "C" fn silent(_: c_int, _: *const c_char, _: *mut c_void) {}

fn stt(e: impl std::fmt::Display) -> Error {
    Error::Stt(e.to_string())
}

fn c_path(path: &Path) -> Result<CString> {
    CString::new(path.to_str().ok_or_else(|| stt("nem kezelhető elérési út"))?).map_err(stt)
}

/// A telepített program a Visual C++ futtatókönyvtárát maga mellett hozza. Ha ott van, előre
/// betöltjük, mert a motor a saját mappájában és a rendszerben keresné.
#[cfg(windows)]
unsafe fn load_bundled_runtime() {
    let Some(dir) = std::env::current_exe().ok().and_then(|exe| exe.parent().map(Path::to_owned)) else { return };
    for name in ["vcruntime140.dll", "vcruntime140_1.dll", "msvcp140.dll", "vcomp140.dll"] {
        let path = dir.join(name);
        if path.is_file() {
            if let Ok(library) = open(&path) {
                std::mem::forget(library);
            }
        }
    }
}

unsafe fn open(path: &Path) -> std::result::Result<Library, libloading::Error> {
    #[cfg(windows)]
    {
        // A függőségeket a DLL saját mappájában keresse, ne a programéban.
        use libloading::os::windows::{Library as Win, LOAD_WITH_ALTERED_SEARCH_PATH};
        Win::load_with_flags(path, LOAD_WITH_ALTERED_SEARCH_PATH).map(Into::into)
    }
    #[cfg(not(windows))]
    Library::new(path)
}

impl Api {
    fn load(dir: &Path) -> Result<Self> {
        // SAFETY: a könyvtárak ellenőrzött SHA-256-os, rögzített verziójú kiadásból
        // származnak, a szignatúrák annak a fejléceit követik.
        unsafe {
            #[cfg(windows)]
            load_bundled_runtime();
            let ggml = open(&dir.join(LIBRARIES[0])).map_err(stt)?;
            let lib = open(&dir.join(LIBRARIES[1])).map_err(stt)?;
            let set_log = *lib
                .get::<unsafe extern "C" fn(LogFn, *mut c_void)>(b"parakeet_log_set")
                .map_err(stt)?;
            set_log(silent, std::ptr::null_mut());
            // A processzorhoz illő ggml-cpu változat kiválasztása.
            let load_backends = *ggml
                .get::<unsafe extern "C" fn(*const c_char)>(b"ggml_backend_load_all_from_path")
                .map_err(stt)?;
            load_backends(c_path(dir)?.as_ptr());
            Ok(Self {
                init: *lib.get(b"parakeet_init_from_file_with_params").map_err(stt)?,
                free: *lib.get(b"parakeet_free").map_err(stt)?,
                default_params: *lib.get(b"parakeet_full_default_params_by_ref").map_err(stt)?,
                free_params: *lib.get(b"parakeet_free_params").map_err(stt)?,
                full: *lib.get(b"parakeet_full").map_err(stt)?,
                segments: *lib.get(b"parakeet_full_n_segments").map_err(stt)?,
                tokens: *lib.get(b"parakeet_full_n_tokens").map_err(stt)?,
                token_id: *lib.get(b"parakeet_full_get_token_id").map_err(stt)?,
                token_p: *lib.get(b"parakeet_full_get_token_p").map_err(stt)?,
                token_str: *lib.get(b"parakeet_token_to_str").map_err(stt)?,
                _libraries: [lib, ggml],
            })
        }
    }
}

pub struct Parakeet {
    store: ModelStore,
    context: Option<NonNull<c_void>>,
    /// Melyik fájlból töltöttük be.
    loaded: PathBuf,
    api: Option<Api>,
}

// SAFETY: a kontextust egyszerre csak egy szál használja (`&mut self`).
unsafe impl Send for Parakeet {}

impl Parakeet {
    pub fn new(store: ModelStore) -> Self {
        Self { store, context: None, loaded: PathBuf::new(), api: None }
    }

    fn ready(&mut self) -> Result<(&Api, *mut c_void)> {
        if !self.store.installed() {
            return Err(stt("a beszédfelismerő még nincs letöltve"));
        }
        if self.api.is_none() {
            self.api = Some(Api::load(&self.store.engine())?);
        }
        let api = self.api.as_ref().unwrap();
        let model = self.store.model();
        if self.context.is_some() && self.loaded != model {
            if let Some(context) = self.context.take() {
                // SAFETY: a `take` miatt pontosan egyszer szabadítjuk fel.
                unsafe { (api.free)(context.as_ptr()) }
            }
        }
        if self.context.is_none() {
            let path = c_path(&model)?;
            self.loaded = model;
            let params = ContextParams { use_gpu: false, gpu_device: 0 };
            // SAFETY: érvényes, nullával zárt útvonal és a fejléccel egyező struktúra.
            let context = unsafe { (api.init)(path.as_ptr(), params) };
            self.context =
                Some(NonNull::new(context).ok_or_else(|| stt("a modell nem töltődött be (kevés a memória?)"))?);
        }
        Ok((api, self.context.unwrap().as_ptr()))
    }
}

impl SttEngine for Parakeet {
    fn prepare(&mut self) {
        let _ = self.ready();
    }

    fn transcribe(&mut self, clip: &AudioClip, _: &SttOptions) -> Result<Vec<Word>> {
        let (api, context) = self.ready()?;
        // A modell a teljes részlet hangszintjéhez igazodik, ezért a szélső csend rontaná.
        let samples: Vec<f32> =
            trim_silence(&clip.samples).iter().map(|s| *s as f32 / 32768.0).collect();
        let cores = std::thread::available_parallelism().map_or(4, |n| n.get());
        // SAFETY: a kontextus él, a minták a hívás végéig a helyükön maradnak, a
        // szövegmutatókat a következő felismerés előtt lemásoljuk.
        unsafe {
            let defaults = (api.default_params)(0);
            if defaults.is_null() {
                return Err(stt("a motor nem adott alapbeállítást"));
            }
            let mut params = *defaults;
            (api.free_params)(defaults);
            params.n_threads = (cores / 2).max(cores.min(4)).min(8) as c_int;
            params.no_context = true;
            if (api.full)(context, params, samples.as_ptr(), samples.len() as c_int) != 0 {
                return Err(stt("a felismerés nem sikerült"));
            }
            let mut words: Vec<Word> = Vec::new();
            for segment in 0..(api.segments)(context) {
                for i in 0..(api.tokens)(context, segment) {
                    let token = (api.token_str)(context, (api.token_id)(context, segment, i));
                    if token.is_null() {
                        continue;
                    }
                    let token = CStr::from_ptr(token).to_string_lossy();
                    let p = (api.token_p)(context, segment, i);
                    // A „▁” a szókezdet jele a modell szótárában.
                    let text = token.trim_start_matches(['▁', ' ']);
                    match words.last_mut() {
                        Some(word) if text.len() == token.len() && i > 0 => {
                            word.text.push_str(text);
                            // Az írásjel bizonytalansága nem a szóé.
                            if text.contains(char::is_alphanumeric) {
                                word.confidence = word.confidence.min(p);
                            }
                        }
                        _ => words.push(Word { text: text.to_owned(), confidence: p }),
                    }
                }
            }
            words.retain(|w| !w.text.is_empty());
            Ok(words)
        }
    }

    fn unload(&mut self) {
        if let (Some(api), Some(context)) = (&self.api, self.context.take()) {
            // SAFETY: a `take` miatt pontosan egyszer szabadítjuk fel.
            unsafe { (api.free)(context.as_ptr()) }
        }
    }
}

impl Drop for Parakeet {
    fn drop(&mut self) {
        self.unload();
    }
}
