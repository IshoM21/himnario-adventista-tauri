# Pruebas

## Automáticas

```sh
npm run test:all
```

| Conjunto | Qué cubre |
|---|---|
| `cargo test` (32) | Cálculo de pantalla (límites exactos, retorno a portada, próximo cambio); sesión con backend simulado (seleccionar sin reproducir, play/pausa/seek, fin de pista, cambio de pista conservando posición, pista ausente, himno sin audio, archivo dañado, espera sin interrumpir, negro/letra sin tocar el audio, navegación manual sincronizada, reinicio/detener, volumen); carga de contenido (índice reconstruido, duplicados, JSON dañado, rutas peligrosas); configuración (valores por defecto, archivo parcial, archivo dañado con respaldo, saneamiento); emparejamiento de monitores. |
| `cargo test` con `content/` | Decodifica con el mismo motor de la app **las 1226 pistas reales**, compara su duración con el documento (±1 s) y hace seek a la mitad. |
| Vitest (30) | Búsqueda (número con/sin ceros, prefijos, tildes, letra, orden), modelo de proyección (normal/negro/solo fondo/idle, portada, mayúsculas), fondos, ajuste de texto, emparejamiento de monitores, validador de contenido (tiempos, huecos, rutas, MKV). |
| `HIMNARIO_SMOKE=1 npm run tauri:dev` | Extremo a extremo con audio real y ambas ventanas: seleccionar, play, 10 s, seek, cambio a instrumental, negro, solo fondo, siguiente pantalla, seleccionar otro himno mientras suena (espera), cambiar ahora, pausa prolongada, reanudar, detener. Resultado en el log (`SMOKE …`). |

## Plataformas probadas

| Plataforma | Resultado |
|---|---|
| macOS 27, Apple Silicon (desarrollo) | Pruebas automáticas, prueba de humo con audio real, `.app` y `.dmg` release con los 613 himnos (arranque < 1 s), distribución portátil, cierre ordenado con guardado de configuración. Pantalla completa en un proyector real: pendiente (lista manual). |
| Windows 10/11, Linux | Preparado y cubierto por CI (`verify.yml`); **pendiente de prueba en equipos reales** (audio, monitores, pantalla completa). |

## Lista de verificación manual

Marcar en cada sistema operativo y con el proyector real:

- [ ] Instalar/copiar y abrir: audio detenido, proyección limpia, ningún himno sonando.
- [ ] Portátil de Mac (`.app` + `content/` al lado): abre con el contenido. Descomprimido de un zip descargado y sin mover: si no lo encuentra, **Elegir carpeta de contenido…** lo resuelve.
- [ ] Sin contenido: aparece la pantalla con **Elegir carpeta de contenido…**; una carpeta sin himnos muestra el error; la carpeta correcta (o la que la contiene) carga sin reiniciar y se recuerda.
- [ ] Configuración → Información → **Cambiar carpeta…** a una USB: carga sin reiniciar. Desconectar la USB y reabrir: usa la que encuentre junto al programa.
- [ ] Recién encendida la computadora, abrir con un solo Enter: la ventana aparece en pocos segundos. En el log, `Arranque: ventana visible a los … ms` y luego `[AUDIO] Salida lista a los … ms`.
- [ ] Con el programa abierto, abrirlo otra vez: no se abre otra copia; la ventana existente pasa al frente (también si estaba minimizada).
- [ ] P y F6 presentan en el monitor elegido y, presentando, cierran la proyección. F6 funciona con el cursor en el buscador; P no (escribe la letra).
- [ ] P, F6 y Esc cierran la proyección también tras hacer clic en ella (con uno y con dos monitores).
- [ ] Un solo monitor (o proyector en «duplicar»): al presentar se ve solo la letra, sin hacer clic funcionan ← → y Espacio, y P devuelve el operador con el mismo tamaño (probar también maximizado y en vista compacta).
- [ ] Un solo monitor, presentando: Alt+Tab muestra el operador encima de la letra; Alt+F4 en la proyección devuelve el operador; la letra sigue avanzando con el operador minimizado.
- [ ] Dos monitores: al presentar en el proyector el operador no se minimiza y conserva el teclado.
- [ ] Buscar `001`, Enter: queda "Listo", no suena. Espacio: suena.
- [ ] Buscar por título sin tildes (`jardin oracion`) y por letra (`sublime gracia`).
- [ ] Play / Pausa varias veces.
- [ ] Seek varias veces con la barra, ±10 s y pantallas ← →: la letra siempre coincide.
- [ ] Cantado → Instrumental y regreso durante la reproducción (conserva posición).
- [ ] Himno con duraciones distintas (384): aviso visible; al terminar la pista vuelve a la portada.
- [ ] Pausa prolongada (5+ min) y reanudar: posición y letra correctas.
- [ ] Negro (B) durante la reproducción: inmediato; el audio sigue. Quitar: vuelve la pantalla correcta.
- [ ] Ocultar letra (L): queda el fondo; el audio sigue.
- [ ] Elegir otro himno mientras suena: aparece "Preparado"; el actual no se corta. "Cambiar ahora".
- [ ] Presentar en el proyector: pantalla completa, sin bordes ni puntero, sin controles.
- [ ] La proyección aparece ya en pantalla completa y desaparece de golpe: no se ve crecer ni achicarse (varias veces seguidas, también tras usar **Mostrar ventana**).
- [ ] Cambiar de monitor de presentación.
- [ ] Desconectar el proyector presentando: la proyección vuelve a la pantalla principal, aviso visible, sin crash, audio continúa.
- [ ] Reconectar y volver a presentar.
- [ ] Cerrar la ventana de proyección (Alt+F4 / Cmd+W): la música sigue; "Mostrar ventana" la reabre al instante.
- [ ] "Recuperar ventana" desde cualquier estado.
- [ ] Cambiar resolución del proyector: la letra se reacomoda sin cortarse.
- [ ] Ajustes de texto y fondo: se ven en vivo en la vista previa y en la proyección.
- [ ] Primera apertura en una laptop de 1366×768 (Windows 10 y 11): la ventana (1280×680; compacta 430×680) se ve completa, sin quedar bajo la barra de tareas. Con escala 125 %: la vista completa abre maximizada.
- [ ] Tamaño guardado en un monitor grande y abrir en la laptop: la ventana se reduce al área útil.
- [ ] Reiniciar la app: volumen, pista predeterminada, monitor (presenta solo), fondo y tamaño/posición de ventana restaurados; ningún himno suena.
- [ ] Dañar `settings.json` a mano: la app abre con valores predeterminados y avisa.
- [ ] Renombrar un audio de un himno: el himno abre, la pista aparece deshabilitada.
- [ ] Desconectar los altavoces/USB durante la reproducción: aviso y recuperación automática.

### Salida de audio (Windows, con mezcladora USB y proyector HDMI)

Durante todas estas pruebas, revisar las líneas `[AUDIO]` del log: deben
decir qué se intentó abrir y por qué.

- [ ] Configuración → Audio lista las salidas con el nombre completo de Windows (p. ej. "Altavoces (Realtek High Definition Audio)", no solo "Altavoces") y la predeterminada del sistema.
- [ ] Con una salida fija elegida en la versión anterior (nombre corto): sigue sonando por ella y el log dice "Nombre actualizado".
- [ ] Elegir la mezcladora con Windows en Realtek: suena por la mezcladora; aparece "Sonando por: …".
- [ ] "Probar salida" con el himno detenido: suena el tono por la mezcladora. Con un himno sonando, el botón está deshabilitado.
- [ ] Con la mezcladora fija, cambiar la predeterminada de Windows: el Himnario sigue en la mezcladora.
- [ ] Con la mezcladora fija, conectar y desconectar el proyector HDMI (y cambiar duplicar/extender): sigue en la mezcladora.
- [ ] Desconectar la mezcladora USB sonando: silencio y aviso "Sin audio: la salida «…» no está disponible". **No** debe sonar por la laptop ni el proyector.
- [ ] Reconectarla: en 2–3 s vuelve a sonar por la mezcladora, en el mismo tiempo del himno.
- [ ] Reconectarla en **otro puerto USB**: la reencuentra por nombre; el log dice "cambió de identificador".
- [ ] Abrir la app con la mezcladora desconectada: aviso con su nombre y botón "Elegir salida"; al conectarla, se usa sola.
- [ ] Modo "Predeterminada del sistema": cambiar la predeterminada de Windows con un himno sonando; en ~2 s pasa a la nueva salida conservando el tiempo.
- [ ] Revisar en Configuración → Sistema → Sonido → Mezclador de volumen que el Himnario no tenga una salida asignada por Windows.
- [ ] Sin Internet: todo lo anterior funciona.
