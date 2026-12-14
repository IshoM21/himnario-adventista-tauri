//! Prueba de humo de extremo a extremo, solo en builds de desarrollo:
//! `HIMNARIO_SMOKE=1 npm run tauri:dev`. Ejecuta sobre el motor real (audio,
//! eventos y ambas ventanas) la secuencia típica de un culto y registra cada
//! paso en el log con el prefijo `SMOKE`. Nunca se compila en release.
//!
//! `HIMNARIO_SMOKE=windows` prueba solo las ventanas: proyectar en la pantalla
//! del operador (se minimiza y vuelve igual) y en otra, si hay (no se toca).

use crate::content::TrackKind;
use crate::playback::publisher::publish;
use crate::playback::session::Status;
use crate::presentation::window;
use crate::state::AppState;
use std::{thread, time::Duration};
use tauri::{AppHandle, Manager};

fn step(app: &AppHandle, name: &str, action: impl FnOnce(&AppState) -> Result<(), String>) {
    let state = app.state::<AppState>();
    let result = action(&state);
    let snapshot = state.session().snapshot();
    publish(app, &snapshot);
    state.wake_ticker();
    log::info!(
        "SMOKE {name}: {} · hymn={:?} track={:?} status={:?} pos={:.2}/{:.2} slide={:?} next={:?} mode={:?} cue={:?}",
        if result.is_ok() { "OK" } else { "ERROR" },
        snapshot.hymn.as_ref().map(|hymn| &hymn.id),
        snapshot.track,
        snapshot.status,
        snapshot.position,
        snapshot.duration,
        snapshot.current_slide,
        snapshot.next_slide,
        snapshot.presentation,
        snapshot.cue.as_ref().map(|hymn| &hymn.id),
    );
    if let Err(error) = result {
        log::error!("SMOKE {name}: {error}");
    }
}

fn set_theme(app: &AppHandle, theme: crate::settings::Theme) {
    use tauri::Emitter;
    let state = app.state::<AppState>();
    match state.update_settings(|settings| settings.theme = theme) {
        Ok(saved) => {
            let _ = app.emit(crate::events::SETTINGS, &saved);
            log::info!("SMOKE tema: {theme:?}");
        }
        Err(error) => log::error!("SMOKE tema: {error}"),
    }
}

fn select(state: &AppState, id: &str) -> Result<(), String> {
    let hymn = state
        .content()
        .ok_or("sin contenido")?
        .load(id)
        .map_err(|error| error.message)?;
    state
        .session()
        .select(hymn, TrackKind::Vocal)
        .map(|_| ())
        .map_err(|error| error.message)
}

fn wait(seconds: f64) {
    thread::sleep(Duration::from_secs_f64(seconds));
}

fn window_state(app: &AppHandle, moment: &str) {
    let get = |label| app.get_webview_window(label);
    let (Some(operator), Some(projection)) = (get(window::OPERATOR), get(window::PROJECTION)) else {
        return;
    };
    let snapshot = app.state::<AppState>().session().snapshot();
    log::info!(
        "SMOKE ventanas {moment}: operador[min={:?} foco={:?} pos={:?} tam={:?}] proyección[visible={:?} foco={:?} tam={:?}] comparte={} audio={:?} pos={:.1} slide={:?}",
        operator.is_minimized().ok(),
        operator.is_focused().ok(),
        operator.outer_position().ok().map(|p| (p.x, p.y)),
        operator.inner_size().ok().map(|s| (s.width, s.height)),
        projection.is_visible().ok(),
        projection.is_focused().ok(),
        projection.inner_size().ok().map(|s| (s.width, s.height)),
        window::status(app).shares_operator_monitor,
        snapshot.status,
        snapshot.position,
        snapshot.current_slide,
    );
}

/// En cada presentación espera 12 s por si se cierra con el teclado (P).
fn windows(app: &AppHandle) {
    log::info!("SMOKE ventanas inicio");
    // Algunas salidas tardan en responder la primera vez.
    for _ in 0..45 {
        let snapshot = app.state::<AppState>().session().snapshot();
        if snapshot.audio_output && !snapshot.audio_opening {
            break;
        }
        wait(1.0);
    }
    step(app, "volumen", |s| {
        s.session().set_volume(0.05);
        Ok(())
    });
    step(app, "seleccionar", |s| select(s, "001"));
    step(app, "play", |s| s.session().play().map_err(|e| e.message));
    step(app, "seek-20", |s| s.session().seek(20.0).map_err(|e| e.message));
    let monitors = window::list_monitors(app);
    let own = app
        .get_webview_window(window::OPERATOR)
        .and_then(|operator| operator.current_monitor().ok().flatten())
        .map(|monitor| (monitor.position().x, monitor.position().y));
    let (shared, other): (Vec<_>, Vec<_>) = monitors.into_iter().partition(|m| Some((m.x, m.y)) == own);
    for (name, monitor) in [("misma", shared.first()), ("maximizada", shared.first()), ("otra", other.first())] {
        let Some(monitor) = monitor else { continue };
        let Some(operator) = app.get_webview_window(window::OPERATOR) else { return };
        let _ = if name == "maximizada" { operator.maximize() } else { operator.unmaximize() };
        wait(1.0);
        window_state(app, &format!("{name}: antes"));
        step(app, "presentar", |_| window::present(app, &monitor.id).map(|_| ()).map_err(|e| e.message));
        wait(3.0);
        window_state(app, &format!("{name}: presentando"));
        wait(9.0);
        window_state(app, &format!("{name}: tras 12 s"));
        if window::status(app).presenting {
            log::info!("SMOKE ventanas {name}: no hubo tecla; se cierra por comando");
            step(app, "cerrar", |_| window::hide(app).map(|_| ()).map_err(|e| e.message));
        } else {
            log::info!("SMOKE ventanas {name}: cerrada con el teclado");
        }
        wait(2.0);
        window_state(app, &format!("{name}: cerrada"));
    }
    step(app, "mostrar-ventana", |_| window::show(app).map(|_| ()).map_err(|e| e.message));
    wait(1.5);
    window_state(app, "modo ventana");
    step(app, "ocultar-ventana", |_| window::hide(app).map(|_| ()).map_err(|e| e.message));
    step(app, "detener", |s| s.session().stop().map_err(|e| e.message));
    log::info!("SMOKE ventanas fin");
}

pub fn spawn(app: AppHandle) {
    if std::env::var("HIMNARIO_SMOKE").ok().as_deref() == Some("windows") {
        let _ = thread::Builder::new().name("smoke".into()).spawn(move || {
            wait(4.0);
            windows(&app);
        });
        return;
    }
    if std::env::var("HIMNARIO_SMOKE").ok().as_deref() != Some("1") {
        return;
    }
    let _ = thread::Builder::new().name("smoke".into()).spawn(move || {
        wait(3.0);
        log::info!("SMOKE inicio");
        let map = |result: crate::error::AppResult<()>| result.map_err(|error| error.message);
        step(&app, "volumen", |s| {
            s.session().set_volume(0.15);
            Ok(())
        });
        step(&app, "mostrar-proyeccion", |_| window::show(&app).map(|_| ()).map_err(|e| e.message));
        let first = std::env::var("HIMNARIO_SMOKE_HYMN").unwrap_or_else(|_| "001".into());
        step(&app, "seleccionar-primero", |s| select(s, &first));
        wait(2.0);
        step(&app, "play", |s| map(s.session().play()));
        wait(10.0);
        step(&app, "tras-10s", |_| Ok(()));
        step(&app, "seek-25", |s| map(s.session().seek(25.0)));
        wait(2.0);
        set_theme(&app, crate::settings::Theme::Light);
        wait(2.0);
        step(&app, "pista-instrumental", |s| map(s.session().set_track(TrackKind::Instrumental)));
        wait(2.0);
        step(&app, "negro", |s| {
            s.session().set_black(true);
            Ok(())
        });
        wait(2.0);
        step(&app, "quitar-negro", |s| {
            s.session().set_black(false);
            Ok(())
        });
        step(&app, "ocultar-letra", |s| {
            s.session().set_lyrics_hidden(true);
            Ok(())
        });
        wait(2.0);
        step(&app, "mostrar-letra", |s| {
            s.session().set_lyrics_hidden(false);
            Ok(())
        });
        step(&app, "siguiente-pantalla", |s| map(s.session().next_slide()));
        wait(2.0);
        step(&app, "seleccionar-384-en-curso", |s| select(s, "384"));
        wait(3.0);
        step(&app, "cambiar-ahora", |s| map(s.session().take_cue(TrackKind::Vocal)));
        step(&app, "play-384", |s| map(s.session().play()));
        wait(4.0);
        step(&app, "pausa", |s| {
            s.session().pause();
            Ok(())
        });
        wait(3.0);
        step(&app, "pausa-prolongada", |s| {
            let status = s.session().snapshot().status;
            if status == Status::Paused { Ok(()) } else { Err(format!("estado {status:?}")) }
        });
        step(&app, "reanudar", |s| map(s.session().play()));
        wait(2.0);
        step(&app, "detener", |s| map(s.session().stop()));
        set_theme(&app, crate::settings::Theme::Dark);
        step(&app, "ocultar-proyeccion", |_| window::hide(&app).map(|_| ()).map_err(|e| e.message));
        log::info!("SMOKE fin");
    });
}
