//! Control de la ventana de proyección. La ventana existe desde el arranque
//! (oculta) y nunca se destruye: cerrar solo la oculta. Así "Negro" y
//! "Reabrir proyección" nunca dependen de reconstruir un WebView.

use super::monitors::{match_monitor, MonitorInfo};
use crate::error::{AppError, AppResult};
use crate::events;
use crate::state::AppState;
use serde::Serialize;
use std::{thread, time::Duration};
use tauri::{AppHandle, Emitter, LogicalSize, Manager, PhysicalPosition, PhysicalSize, Webview, WebviewWindow};

pub const PROJECTION: &str = "projection";
pub const OPERATOR: &str = "operator";

#[derive(Clone, Debug, Default)]
pub struct ProjectionState {
    pub presenting: bool,
    pub monitor_id: Option<String>,
    /// El programa minimizó al operador porque comparte pantalla con la
    /// proyección: al cerrarla hay que devolverlo.
    pub operator_minimized: bool,
    /// Tras proyectar, la ventana oculta conserva el tamaño del monitor (así
    /// vuelve a aparecer ya completa); «Mostrar ventana» la reduce primero.
    pub sized_to_monitor: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProjectionStatus {
    pub visible: bool,
    pub presenting: bool,
    pub monitor: Option<MonitorInfo>,
    /// Tamaño lógico del área de proyección (para la vista previa).
    pub width: f64,
    pub height: f64,
    /// La proyección está en el mismo monitor que el operador.
    pub shares_operator_monitor: bool,
}

fn window(app: &AppHandle, label: &str) -> AppResult<WebviewWindow> {
    app.get_webview_window(label)
        .ok_or_else(|| AppError::window(format!("No se encontró la ventana {label}")))
}

pub fn list_monitors(app: &AppHandle) -> Vec<MonitorInfo> {
    let primary = app.primary_monitor().ok().flatten();
    let primary_key = primary
        .as_ref()
        .map(|monitor| (monitor.position().x, monitor.position().y));
    match app.available_monitors() {
        Ok(monitors) => monitors
            .iter()
            .map(|monitor| {
                let position = monitor.position();
                let size = monitor.size();
                MonitorInfo::new(
                    monitor.name(),
                    position.x,
                    position.y,
                    size.width,
                    size.height,
                    monitor.scale_factor(),
                    primary_key == Some((position.x, position.y)),
                )
            })
            .collect(),
        Err(error) => {
            log::error!("No se pudieron consultar los monitores: {error}");
            Vec::new()
        }
    }
}

fn monitor_of(window: &WebviewWindow, monitors: &[MonitorInfo]) -> Option<MonitorInfo> {
    let position = window.outer_position().ok()?;
    let size = window.outer_size().ok()?;
    let center_x = position.x + (size.width / 2) as i32;
    let center_y = position.y + (size.height / 2) as i32;
    monitors
        .iter()
        .find(|monitor| monitor.contains_point(center_x, center_y))
        .cloned()
}

/// ¿La proyección en `target` taparía (o quedaría tapada por) el operador?
/// Si no se sabe dónde está el operador, solo es seguro con una pantalla.
fn shares_monitor(target: &str, operator: Option<&MonitorInfo>, monitor_count: usize) -> bool {
    match operator {
        Some(monitor) => monitor.id == target,
        None => monitor_count == 1,
    }
}

pub fn status(app: &AppHandle) -> ProjectionStatus {
    let state = app.state::<AppState>();
    let projection_state = state.projection.lock().map(|value| value.clone()).unwrap_or_default();
    let monitors = list_monitors(app);
    let Ok(projection) = window(app, PROJECTION) else {
        return ProjectionStatus {
            visible: false,
            presenting: false,
            monitor: None,
            width: 1920.0,
            height: 1080.0,
            shares_operator_monitor: false,
        };
    };
    let visible = projection.is_visible().unwrap_or(false);
    let monitor = if projection_state.presenting {
        projection_state
            .monitor_id
            .as_ref()
            .and_then(|id| monitors.iter().find(|monitor| &monitor.id == id).cloned())
    } else {
        monitor_of(&projection, &monitors)
    };
    let (width, height) = match (&monitor, projection_state.presenting) {
        (Some(monitor), true) => (
            monitor.width as f64 / monitor.scale_factor.max(0.1),
            monitor.height as f64 / monitor.scale_factor.max(0.1),
        ),
        _ => {
            let scale = projection.scale_factor().unwrap_or(1.0).max(0.1);
            projection
                .inner_size()
                .map(|size| (size.width as f64 / scale, size.height as f64 / scale))
                .unwrap_or((1920.0, 1080.0))
        }
    };
    let operator_monitor = window(app, OPERATOR)
        .ok()
        .and_then(|operator| monitor_of(&operator, &monitors));
    ProjectionStatus {
        visible,
        presenting: projection_state.presenting,
        shares_operator_monitor: visible
            && monitor.is_some()
            // Minimizado, Windows informa una posición fuera de toda pantalla.
            && (projection_state.operator_minimized
                || operator_monitor.as_ref().map(|m| &m.id) == monitor.as_ref().map(|m| &m.id)),
        monitor,
        width: width.max(1.0),
        height: height.max(1.0),
    }
}

pub fn emit_status(app: &AppHandle) {
    let _ = app.emit(events::PROJECTION, status(app));
}

fn set_presenting(app: &AppHandle, presenting: bool, monitor_id: Option<String>) {
    let state = app.state::<AppState>();
    if let Ok(mut projection) = state.projection.lock() {
        projection.presenting = presenting;
        projection.monitor_id = monitor_id;
    };
}

/// Con una sola pantalla el operador taparía la letra: el teclado pasa a la
/// proyección y el operador se minimiza. El foco va primero para que el
/// sistema no tenga que elegir otra ventana al minimizar la activa.
///
/// En macOS basta con que quede detrás: minimizar lo manda al Dock con una
/// animación que se vería sobre la letra.
fn yield_to_projection(app: &AppHandle, projection: &WebviewWindow) {
    let _ = projection.set_focus();
    if !cfg!(target_os = "macos") {
        if let Ok(operator) = window(app, OPERATOR) {
            set_transitions(&operator, false);
            match operator.minimize() {
                Ok(()) => {
                    set_operator_minimized(app, true);
                    log::info!("La proyección usa la pantalla del operador: se minimiza hasta cerrarla");
                }
                Err(error) => log::warn!("No se pudo minimizar el operador: {error}"),
            }
        }
        let _ = projection.set_focus();
    }
    let _ = AsRef::<Webview>::as_ref(projection).set_focus();
}

/// Efectos de Windows al abrir, minimizar y restaurar una ventana.
#[cfg(windows)]
fn set_transitions(window: &WebviewWindow, enabled: bool) {
    use windows::core::BOOL;
    use windows::Win32::Graphics::Dwm::{DwmSetWindowAttribute, DWMWA_TRANSITIONS_FORCEDISABLED};
    let Ok(hwnd) = window.hwnd() else { return };
    let disabled = BOOL::from(!enabled);
    // SAFETY: `disabled` vive durante la llamada y el tamaño es el suyo.
    let result = unsafe {
        DwmSetWindowAttribute(
            hwnd,
            DWMWA_TRANSITIONS_FORCEDISABLED,
            std::ptr::from_ref(&disabled).cast(),
            std::mem::size_of::<BOOL>() as u32,
        )
    };
    if let Err(error) = result {
        log::warn!("No se pudieron cambiar los efectos de la ventana: {error}");
    }
}

#[cfg(not(windows))]
fn set_transitions(_window: &WebviewWindow, _enabled: bool) {}

fn set_operator_minimized(app: &AppHandle, minimized: bool) -> bool {
    app.state::<AppState>()
        .projection
        .lock()
        .map(|mut projection| std::mem::replace(&mut projection.operator_minimized, minimized))
        .unwrap_or(false)
}

/// Devuelve al operador solo si lo minimizó el programa (nunca si lo hizo el
/// usuario). Conserva su tamaño, posición y si estaba maximizado.
fn restore_operator(app: &AppHandle) -> bool {
    if !set_operator_minimized(app, false) {
        return false;
    }
    if let Ok(operator) = window(app, OPERATOR) {
        let _ = operator.unminimize();
        let _ = operator.set_focus();
        // Sus efectos normales vuelven cuando ya terminó de aparecer.
        thread::spawn(move || {
            thread::sleep(Duration::from_millis(600));
            set_transitions(&operator, true);
        });
    }
    true
}

fn leave_fullscreen(projection: &WebviewWindow) {
    // `set_simple_fullscreen` evita crear un Space nuevo en macOS; en el resto
    // de plataformas equivale a `set_fullscreen`.
    let _ = projection.set_simple_fullscreen(false);
    let _ = projection.set_fullscreen(false);
    let _ = projection.set_always_on_top(false);
}

/// Cubre el monitor sin entrar todavía en pantalla completa.
fn cover(projection: &WebviewWindow, monitor: &MonitorInfo) -> AppResult<()> {
    projection.set_position(PhysicalPosition::new(monitor.x, monitor.y))?;
    if cfg!(target_os = "macos") {
        // La ventana aún puede tener la escala del monitor anterior.
        let scale = monitor.scale_factor.max(0.1);
        projection.set_size(LogicalSize::new(monitor.width as f64 / scale, monitor.height as f64 / scale))?;
    } else {
        projection.set_size(PhysicalSize::new(monitor.width, monitor.height))?;
    }
    Ok(())
}

fn set_sized_to_monitor(app: &AppHandle, value: bool) -> bool {
    app.state::<AppState>()
        .projection
        .lock()
        .map(|mut projection| std::mem::replace(&mut projection.sized_to_monitor, value))
        .unwrap_or(false)
}

/// Deja la proyección como ventana de la mitad del monitor en que está.
fn make_windowed(app: &AppHandle, projection: &WebviewWindow) {
    set_sized_to_monitor(app, false);
    let monitor = monitor_of(projection, &list_monitors(app));
    leave_fullscreen(projection);
    if let Some(monitor) = monitor {
        let _ = projection.set_size(PhysicalSize::new((monitor.width / 2).max(320), (monitor.height / 2).max(180)));
        let _ = projection.set_position(PhysicalPosition::new(monitor.x + 40, monitor.y + 40));
    }
}

/// Pantalla completa sin bordes en el monitor indicado. Si es el mismo del
/// operador, este se minimiza hasta que se cierre la proyección.
pub fn present(app: &AppHandle, monitor_id: &str) -> AppResult<ProjectionStatus> {
    present_on(app, monitor_id, true)
}

fn present_on(app: &AppHandle, monitor_id: &str, may_minimize: bool) -> AppResult<ProjectionStatus> {
    let monitors = list_monitors(app);
    let monitor = monitors
        .iter()
        .find(|monitor| monitor.id == monitor_id)
        .cloned()
        .ok_or_else(|| AppError::window("Ese monitor ya no está conectado"))?;
    let projection = window(app, PROJECTION)?;
    let operator_monitor = window(app, OPERATOR)
        .ok()
        .and_then(|operator| monitor_of(&operator, &monitors));
    let shared = shares_monitor(&monitor.id, operator_monitor.as_ref(), monitors.len());
    set_transitions(&projection, false);
    // Todo se prepara oculto: la proyección aparece ya en pantalla completa,
    // nunca se ve crecer. En Windows sigue lista desde la vez anterior.
    let ready = cfg!(windows)
        && projection.is_fullscreen().unwrap_or(false)
        && !projection.is_minimized().unwrap_or(false)
        && projection.outer_size().is_ok_and(|size| (size.width, size.height) == (monitor.width, monitor.height))
        && monitor_of(&projection, &monitors).is_some_and(|current| current.id == monitor.id);
    if !ready {
        projection.hide()?;
        leave_fullscreen(&projection);
        let _ = projection.unminimize();
        cover(&projection, &monitor)?;
        // En Linux hace falta la ventana visible. En macOS basta con que el
        // sistema sepa en qué monitor está; ahí oculta ya el Dock y el menú.
        let hidden_fullscreen = cfg!(target_os = "macos") && matches!(projection.current_monitor(), Ok(Some(_)));
        if hidden_fullscreen {
            projection.set_simple_fullscreen(true)?;
        }
        // Algunos gestores de ventanas (Linux/Windows) aplican el movimiento de
        // forma asíncrona; la espera también da tiempo a que se vaya el Dock.
        thread::sleep(Duration::from_millis(150));
    }
    if cfg!(windows) {
        projection.set_simple_fullscreen(true)?;
    }
    projection.show()?;
    if !cfg!(windows) {
        // Sin efecto si ya estaba en pantalla completa.
        projection.set_simple_fullscreen(true)?;
    }
    set_sized_to_monitor(app, true);
    set_presenting(app, true, Some(monitor.id.clone()));
    log::info!("Proyección en pantalla completa: {} ({}×{})", monitor.name, monitor.width, monitor.height);
    if shared && may_minimize {
        yield_to_projection(app, &projection);
    } else if !restore_operator(app) {
        focus_operator(app);
    }
    let current = status(app);
    let _ = app.emit(events::PROJECTION, current.clone());
    Ok(current)
}

/// Sale de pantalla completa dejando la ventana visible.
pub fn exit_presentation(app: &AppHandle) -> AppResult<ProjectionStatus> {
    let projection = window(app, PROJECTION)?;
    make_windowed(app, &projection);
    set_presenting(app, false, None);
    if !restore_operator(app) {
        focus_operator(app);
    }
    log::info!("Proyección en modo ventana");
    let current = status(app);
    let _ = app.emit(events::PROJECTION, current.clone());
    Ok(current)
}

pub fn show(app: &AppHandle) -> AppResult<ProjectionStatus> {
    let projection = window(app, PROJECTION)?;
    let _ = projection.unminimize();
    let (presenting, sized) = app
        .state::<AppState>()
        .projection
        .lock()
        .map(|state| (state.presenting, state.sized_to_monitor))
        .unwrap_or_default();
    if sized && !presenting {
        make_windowed(app, &projection);
    }
    projection.show()?;
    focus_operator(app);
    let current = status(app);
    let _ = app.emit(events::PROJECTION, current.clone());
    Ok(current)
}

pub fn hide(app: &AppHandle) -> AppResult<ProjectionStatus> {
    let projection = window(app, PROJECTION)?;
    let presenting = app
        .state::<AppState>()
        .projection
        .lock()
        .is_ok_and(|state| state.presenting);
    // Antes de ocultar: aunque algo falle, el usuario recupera los controles.
    let restored = restore_operator(app);
    set_presenting(app, false, None);
    projection.hide()?;
    // Sale de pantalla completa ya oculta, para que no se vea achicarse. En
    // Windows eso volvería a mostrarla: se deja así hasta el próximo uso.
    if !cfg!(windows) {
        leave_fullscreen(&projection);
    }
    if presenting || restored {
        focus_operator(app);
    }
    let current = status(app);
    let _ = app.emit(events::PROJECTION, current.clone());
    Ok(current)
}

/// Recuperación garantizada: sale de pantalla completa, lleva la proyección
/// como ventana al monitor principal (o al del operador) y la muestra.
pub fn recover(app: &AppHandle) -> AppResult<ProjectionStatus> {
    let projection = window(app, PROJECTION)?;
    restore_operator(app);
    leave_fullscreen(&projection);
    set_sized_to_monitor(app, false);
    set_presenting(app, false, None);
    let monitors = list_monitors(app);
    let target = monitors
        .iter()
        .find(|monitor| monitor.primary)
        .or_else(|| monitors.first())
        .cloned();
    let _ = projection.unminimize();
    if let Some(monitor) = target {
        let width = (monitor.width / 2).max(320);
        let height = (width as f64 * 9.0 / 16.0) as u32;
        let _ = projection.set_size(PhysicalSize::new(width, height));
        let _ = projection.set_position(PhysicalPosition::new(
            monitor.x + (monitor.width.saturating_sub(width) / 2) as i32,
            monitor.y + (monitor.height.saturating_sub(height) / 2) as i32,
        ));
    }
    projection.show()?;
    log::warn!("Ventana de proyección recuperada al monitor principal");
    let current = status(app);
    let _ = app.emit(events::PROJECTION, current.clone());
    Ok(current)
}

fn focus_operator(app: &AppHandle) {
    if let Ok(operator) = window(app, OPERATOR) {
        let _ = operator.set_focus();
    }
}

/// Vigila conexiones y desconexiones de monitores. Si desaparece el monitor
/// donde se proyectaba, recupera la ventana para que nunca quede inaccesible.
pub fn spawn_monitor_watcher(app: AppHandle) {
    let spawned = thread::Builder::new()
        .name("monitor-watcher".into())
        .spawn(move || {
            let mut previous = list_monitors(&app);
            loop {
                thread::sleep(Duration::from_secs(2));
                let current = list_monitors(&app);
                if current == previous {
                    continue;
                }
                log::info!(
                    "Cambio de monitores: {} → {} conectados",
                    previous.len(),
                    current.len()
                );
                let _ = app.emit(events::MONITORS, current.clone());
                let presenting = app
                    .state::<AppState>()
                    .projection
                    .lock()
                    .map(|state| state.clone())
                    .unwrap_or_default();
                if presenting.presenting {
                    let still_there = presenting
                        .monitor_id
                        .as_ref()
                        .is_some_and(|id| current.iter().any(|monitor| &monitor.id == id));
                    if !still_there {
                        log::warn!("Se desconectó el monitor de proyección");
                        let _ = recover(&app);
                        let _ = app.emit(
                            events::NOTICE,
                            "Se desconectó el monitor de proyección. La ventana se trajo a la pantalla principal.",
                        );
                    }
                }
                emit_status(&app);
                previous = current;
            }
        });
    if let Err(error) = spawned {
        log::error!("No se pudo iniciar la vigilancia de monitores: {error}");
    }
}

/// Presentación automática al iniciar en el monitor guardado, solo si está
/// conectado y hay más de una pantalla (nunca tapa al operador).
pub fn auto_present(app: &AppHandle) {
    let settings = app.state::<AppState>().settings_snapshot();
    if !settings.projection.present_on_start {
        return;
    }
    let Some(saved) = settings.projection.monitor.as_ref() else {
        return;
    };
    let monitors = list_monitors(app);
    if monitors.len() < 2 {
        log::info!("Presentación automática omitida: solo hay una pantalla");
        return;
    }
    match match_monitor(saved, &monitors) {
        Some(monitor) => {
            // Al iniciar nunca se esconde el operador.
            if let Err(error) = present_on(app, &monitor.id, false) {
                log::error!("No se pudo presentar automáticamente: {error}");
            }
        }
        None => log::info!("El monitor guardado ({}) no está conectado", saved.name),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn monitor(name: &str, x: i32, primary: bool) -> MonitorInfo {
        MonitorInfo::new(Some(&name.to_string()), x, 0, 1920, 1080, 1.0, primary)
    }

    #[test]
    fn only_the_operator_monitor_is_shared() {
        let laptop = monitor("Laptop", 0, true);
        let projector = monitor("Proyector", 1920, false);
        assert!(shares_monitor(&laptop.id, Some(&laptop), 1));
        assert!(shares_monitor(&laptop.id, Some(&laptop), 2));
        assert!(!shares_monitor(&projector.id, Some(&laptop), 2));
    }

    #[test]
    fn unknown_operator_position_is_shared_only_with_one_screen() {
        let laptop = monitor("Laptop", 0, true);
        assert!(shares_monitor(&laptop.id, None, 1));
        assert!(!shares_monitor(&laptop.id, None, 2));
    }
}
