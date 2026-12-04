//! Media Foundation chargé à l'exécution (`mfplat.dll`).
//!
//! Les éditions N de Windows n'ont pas Media Foundation sans le « Media
//! Feature Pack ». Une importation statique (celle des fonctions `MF*` du
//! crate `windows`) empêcherait alors tout le client de se lancer. Les six
//! fonctions utilisées sont donc résolues ici par `LoadLibraryExW` (dossier
//! système seulement) et `GetProcAddress` ; sans la bibliothèque, le partage
//! est indisponible. Les méthodes des interfaces COM, appelées par leur
//! table virtuelle, n'ajoutent aucune importation.

use std::ffi::c_void;
use std::marker::PhantomData;

use disvoice_client_core::media::MediaError;
use windows::Win32::Foundation::{E_POINTER, FreeLibrary, HMODULE};
use windows::Win32::Media::MediaFoundation::{
    IMFActivate, IMFMediaBuffer, IMFMediaType, IMFSample, MF_VERSION, MFSTARTUP_LITE,
    MFT_ENUM_FLAG, MFT_REGISTER_TYPE_INFO,
};
use windows::Win32::System::LibraryLoader::{
    GetProcAddress, LOAD_LIBRARY_SEARCH_SYSTEM32, LoadLibraryExW,
};
use windows::core::{GUID, HRESULT, Interface, PCSTR, s, w};

use super::com::failed;

type StartupFn = unsafe extern "system" fn(u32, u32) -> HRESULT;
type ShutdownFn = unsafe extern "system" fn() -> HRESULT;
type CreateFn = unsafe extern "system" fn(*mut *mut c_void) -> HRESULT;
type CreateBufferFn = unsafe extern "system" fn(u32, *mut *mut c_void) -> HRESULT;
type EnumExFn = unsafe extern "system" fn(
    GUID,
    u32,
    *const MFT_REGISTER_TYPE_INFO,
    *const MFT_REGISTER_TYPE_INFO,
    *mut *mut *mut c_void,
    *mut u32,
) -> HRESULT;

/// `mfplat.dll` chargée et Media Foundation démarré ; au `Drop`,
/// `MFShutdown` puis libération de la bibliothèque. Pas `Send` : elle vit
/// dans le fil qui s'en sert.
pub(super) struct MediaFoundation {
    module: HMODULE,
    api: Mfplat,
    _not_send: PhantomData<*const ()>,
}

/// Fonctions de `mfplat.dll`. Copiable pour être rangée dans l'état d'un
/// fil ; valable tant que le [`MediaFoundation`] qui l'a rendue vit (l'état
/// d'un fil est toujours libéré avant lui, voir `com::run`).
#[derive(Clone, Copy)]
pub(super) struct Mfplat {
    startup: StartupFn,
    shutdown: ShutdownFn,
    create_media_type: CreateFn,
    create_sample: CreateFn,
    create_memory_buffer: CreateBufferFn,
    enum_ex: EnumExFn,
}

/// Composant manquant, tel que l'interface l'affiche.
pub(super) const COMPONENT: &str =
    "Media Foundation (édition N de Windows : installer le Media Feature Pack)";

/// `mfplat.dll` est-elle présente ? (chargée puis libérée aussitôt)
pub(super) fn is_present() -> bool {
    load_module().is_ok_and(|module| {
        // SAFETY: équilibre le chargement réussi juste au-dessus.
        let _ = unsafe { FreeLibrary(module) };
        true
    })
}

fn load_module() -> Result<HMODULE, MediaError> {
    // SAFETY: bibliothèque système chargée par son nom, dans le dossier
    // système seulement (pas de détournement par le dossier courant).
    unsafe { LoadLibraryExW(w!("mfplat.dll"), None, LOAD_LIBRARY_SEARCH_SYSTEM32) }
        .map_err(|_| MediaError::Unavailable(format!("{COMPONENT} absent")))
}

/// Résout `name` dans `module`, au type `F` (pointeur de fonction).
///
/// # Safety
///
/// `F` est un pointeur de fonction de la signature exacte de l'export
/// `name`.
unsafe fn symbol<F: Copy>(module: HMODULE, name: PCSTR) -> Result<F, MediaError> {
    // SAFETY: module chargé, nom terminé par un zéro (`s!`).
    let Some(address) = (unsafe { GetProcAddress(module, name) }) else {
        return Err(MediaError::Unavailable(
            "mfplat.dll incomplète (fonction absente)".into(),
        ));
    };
    if size_of::<F>() != size_of_val(&address) {
        return Err(MediaError::Unavailable(
            "pointeur de fonction inattendu".into(),
        ));
    }
    // SAFETY: deux pointeurs de fonction de même taille (vérifié) ; la
    // signature est garantie par l'appelant.
    Ok(unsafe { std::mem::transmute_copy::<_, F>(&address) })
}

/// Résout les six fonctions.
///
/// # Safety
///
/// `module` est `mfplat.dll`, chargée.
unsafe fn resolve(module: HMODULE) -> Result<Mfplat, MediaError> {
    // SAFETY: signatures recopiées des macros `link!` de `windows` 0.62.2
    // (`Win32/Media/MediaFoundation/mod.rs`).
    unsafe {
        Ok(Mfplat {
            startup: symbol(module, s!("MFStartup"))?,
            shutdown: symbol(module, s!("MFShutdown"))?,
            create_media_type: symbol(module, s!("MFCreateMediaType"))?,
            create_sample: symbol(module, s!("MFCreateSample"))?,
            create_memory_buffer: symbol(module, s!("MFCreateMemoryBuffer"))?,
            enum_ex: symbol(module, s!("MFTEnumEx"))?,
        })
    }
}

impl MediaFoundation {
    /// Charge `mfplat.dll` et appelle `MFStartup` (sans les sources
    /// réseau) ; `Unavailable` si la bibliothèque manque.
    pub(super) fn start() -> Result<Self, MediaError> {
        let module = load_module()?;
        // SAFETY: `module` est `mfplat.dll`, chargée juste au-dessus.
        let resolved = unsafe { resolve(module) }.and_then(|api| {
            // SAFETY: fonction résolue, bibliothèque chargée ; équilibrée
            // par `MFShutdown` au `Drop`, seulement si elle a réussi.
            unsafe { (api.startup)(MF_VERSION, MFSTARTUP_LITE) }
                .ok()
                .map_err(failed("MFStartup"))?;
            Ok(api)
        });
        match resolved {
            Ok(api) => Ok(Self {
                module,
                api,
                _not_send: PhantomData,
            }),
            Err(error) => {
                // SAFETY: équilibre le chargement réussi.
                let _ = unsafe { FreeLibrary(module) };
                Err(error)
            }
        }
    }

    pub(super) fn api(&self) -> Mfplat {
        self.api
    }
}

impl Drop for MediaFoundation {
    fn drop(&mut self) {
        // SAFETY: équilibre le `MFStartup` réussi, puis le chargement ;
        // plus aucun pointeur de cette bibliothèque n'est appelé ensuite.
        unsafe {
            let _ = (self.api.shutdown)();
            let _ = FreeLibrary(self.module);
        }
    }
}

/// Interface rendue dans `raw` par une fonction de création réussie.
///
/// # Safety
///
/// Si `result` est un succès, `raw` est nul ou porte une référence
/// possédée à une interface `T`.
unsafe fn owned<T: Interface>(result: HRESULT, raw: *mut c_void) -> windows::core::Result<T> {
    result.ok()?;
    if raw.is_null() {
        return Err(E_POINTER.into());
    }
    // SAFETY: référence possédée (garantie de l'appelant), reprise une fois.
    Ok(unsafe { T::from_raw(raw) })
}

impl Mfplat {
    pub(super) fn create_media_type(self) -> Result<IMFMediaType, MediaError> {
        let mut raw = std::ptr::null_mut();
        // SAFETY: bibliothèque chargée (voir le type) ; sortie locale qui
        // reçoit une référence possédée.
        unsafe { owned((self.create_media_type)(&mut raw), raw) }
            .map_err(failed("MFCreateMediaType"))
    }

    pub(super) fn create_sample(self) -> Result<IMFSample, MediaError> {
        let mut raw = std::ptr::null_mut();
        // SAFETY: idem.
        unsafe { owned((self.create_sample)(&mut raw), raw) }.map_err(failed("MFCreateSample"))
    }

    pub(super) fn create_memory_buffer(self, length: u32) -> Result<IMFMediaBuffer, MediaError> {
        let mut raw = std::ptr::null_mut();
        // SAFETY: idem.
        unsafe { owned((self.create_memory_buffer)(length, &mut raw), raw) }
            .map_err(failed("MFCreateMemoryBuffer"))
    }

    /// `MFTEnumEx` : objets d'activation des MFT de `category` qui
    /// transforment `input` en `output`. Le tableau rendu par le système est
    /// libéré ici (`CoTaskMemFree`), les objets repris un à un.
    pub(super) fn enum_ex(
        self,
        category: GUID,
        flags: MFT_ENUM_FLAG,
        input: &MFT_REGISTER_TYPE_INFO,
        output: &MFT_REGISTER_TYPE_INFO,
    ) -> Result<Vec<IMFActivate>, MediaError> {
        let mut array: *mut *mut c_void = std::ptr::null_mut();
        let mut count = 0u32;
        // SAFETY: bibliothèque chargée ; filtres lus pendant l'appel ; les
        // sorties sont locales.
        unsafe {
            (self.enum_ex)(
                category,
                flags.0 as u32,
                input,
                output,
                &mut array,
                &mut count,
            )
        }
        .ok()
        .map_err(failed("MFTEnumEx"))?;
        if array.is_null() {
            return Ok(Vec::new());
        }
        // SAFETY: `count` pointeurs possédés (éventuellement nuls), chacun
        // repris une fois ; le tableau, alloué par `CoTaskMemAlloc`, est
        // libéré une fois après.
        unsafe {
            let raws = std::slice::from_raw_parts(array, count as usize);
            let activates = raws
                .iter()
                .filter(|raw| !raw.is_null())
                .map(|&raw| IMFActivate::from_raw(raw))
                .collect();
            windows::Win32::System::Com::CoTaskMemFree(Some(array.cast_const().cast()));
            Ok(activates)
        }
    }
}
