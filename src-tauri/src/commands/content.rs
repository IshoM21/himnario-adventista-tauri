use crate::content::repository::{resolve_chosen, CatalogSummary};
use crate::content::Hymn;
use crate::error::{AppError, AppResult};
use crate::events;
use crate::playback::publisher::publish;
use crate::state::AppState;
use tauri::{AppHandle, Emitter, Manager, State};
use tauri_plugin_dialog::DialogExt;

/// Índice compacto para listar y buscar (solo la ventana del operador).
#[tauri::command]
pub fn get_catalog(state: State<'_, AppState>) -> AppResult<CatalogSummary> {
    state
        .content()
        .map(|content| content.summary())
        .ok_or_else(|| AppError::content(state.content_error().unwrap_or_else(|| "El contenido no está disponible".into())))
}

/// Documento completo de cualquier himno (p. ej. el que está en espera).
#[tauri::command]
pub fn get_hymn(id: String, state: State<'_, AppState>) -> AppResult<Hymn> {
    let content = state
        .content()
        .ok_or_else(|| AppError::content("El contenido no está disponible"))?;
    Ok(content.load(&id)?.as_ref().clone())
}

/// Documento del himno al aire, o `null` si no hay ninguno.
#[tauri::command]
pub fn get_current_hymn(state: State<'_, AppState>) -> Option<Hymn> {
    state.session().current_hymn().map(|hymn| hymn.as_ref().clone())
}

/// Secciones del himnario y fondos de imagen (con rutas para el protocolo de
/// archivos). Lo usan ambas ventanas.
#[tauri::command]
pub fn get_visuals(state: State<'_, AppState>) -> crate::content::visuals::Visuals {
    state.visuals()
}

/// «Elegir carpeta de contenido…»: el operador indica dónde está `content`
/// (o la carpeta que la contiene). Se recuerda y se carga sin reiniciar; las
/// ventanas se recargan con el contenido nuevo. `None` si canceló.
#[tauri::command]
pub async fn choose_content_folder(app: AppHandle) -> AppResult<Option<String>> {
    let Some(picked) = app
        .dialog()
        .file()
        .set_title("Carpeta de contenido del Himnario")
        .blocking_pick_folder()
    else {
        return Ok(None);
    };
    let picked = picked
        .into_path()
        .map_err(|_| AppError::content("No se pudo usar la carpeta elegida"))?;
    let root = resolve_chosen(&picked).ok_or_else(|| {
        AppError::content(format!(
            "«{}» no contiene los himnos. Elija la carpeta «content» (la que tiene adentro la carpeta «hymns») o la carpeta que la contiene.",
            picked.display()
        ))
    })?;
    let root_text = root.display().to_string();
    let library = crate::load_library(&app, Some(&root_text));
    let Some(content) = library.content.clone() else {
        return Err(AppError::content(library.error.unwrap_or_else(|| "No se pudo abrir el contenido".into())));
    };
    // Si se encontró otra carpeta con más prioridad (HIMNARIO_CONTENT_DIR),
    // se avisa en el log; se usa la que resulte.
    if content.root() != root {
        log::warn!("Se eligió {root_text}, pero se usa {}", content.root().display());
    }
    let state = app.state::<AppState>();
    let settings = state.update_settings(|settings| settings.content_dir = Some(root_text.clone()))?;
    let snapshot = {
        let mut session = state.session();
        session.replace_content_root(content.root().to_path_buf());
        session.snapshot()
    };
    state.replace_library(library);
    log::info!("Carpeta de contenido elegida: {root_text} ({} himnos)", content.summary().total);
    let _ = app.emit(events::SETTINGS, &settings);
    publish(&app, &snapshot);
    for window in app.webview_windows().values() {
        if let Err(error) = window.reload() {
            log::warn!("No se pudo recargar la ventana {}: {error}", window.label());
        }
    }
    Ok(Some(root_text))
}
