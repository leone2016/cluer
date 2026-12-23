# Cluer: arquitectura

## Principio

**Arquitectura limpia (puertos y adaptadores).** Las dependencias apuntan siempre hacia dentro:

```
                 ┌───────────────────────────────┐
                 │        apps/cluer (main)       │  ← composition root: único sitio
                 │  elige adaptadores por SO y    │    que conoce implementaciones
                 │  los inyecta en la UI          │
                 └──────┬───────────────┬─────────┘
                        │               │
        ┌───────────────▼───┐   ┌───────▼─────────────────────────────────┐
        │  cluer-ui (Relm4) │   │  ADAPTADORES (uno por pieza, por SO)    │
        │  presentación     │   │  cluer-cloak   cluer-audio  cluer-screen│
        └─────────┬─────────┘   │  cluer-stt     cluer-llm    cluer-storage│
                  │             └───────┬─────────────────────────────────┘
                  │                     │ implementan
        ┌─────────▼─────────────────────▼───┐
        │   cluer-application (casos de uso) │  SessionController, AskAssistant,
        │                                    │  prompt builder, detector de preguntas
        └─────────────────┬──────────────────┘
                          │ usa
        ┌─────────────────▼──────────────────┐
        │   cluer-domain (entidades + puertos)│  Session, Transcript, Mode, AudioFrame,
        │   SIN dependencias de SO / GTK      │  Screenshot + traits AudioSource,
        └─────────────────────────────────────┘  ScreenCapturer, WindowCloak, SpeechToText,
                                                 LlmClient, SessionRepository, ModeRepository
```

### Reglas
1. `cluer-domain` no depende de nada de plataforma (ni GTK, ni tokio, ni APIs del SO).
2. `cluer-application` sólo depende de `cluer-domain`. Se prueba con *fakes* (ver tests).
3. Cada adaptador depende sólo de `cluer-domain` y se puede compilar y probar aislado:
   `cargo test -p cluer-audio`.
4. `cluer-ui` no sabe qué adaptador hay detrás: recibe `AppDeps` con `Box/Arc<dyn Puerto>`.
5. El código específico de cada plataforma vive en **archivos separados** con `#[cfg(...)]`, y sus dependencias en `[target.'cfg(...)'.dependencies]`. Compilar en un SO no arrastra nada de los demás.

## Mapa de crates

| Crate | Puerto(s) | Archivos por plataforma | Estado |
|---|---|---|---|
| `cluer-domain` | define todos | — | ✅ |
| `cluer-application` | consume | — | ✅ (sesión + ask + prompt + catálogo STT + transcripción) |
| `cluer-cloak` | `WindowCloak` | `macos.rs`, `windows.rs`, `linux/x11.rs`, `linux/wayland.rs`, `noop.rs` | macOS ✅ compila · Win/Linux escritos, sin compilar |
| `cluer-audio` | `AudioSource` | `macos.rs`, `windows.rs`, `linux.rs`, `pcm_process.rs` (común) | macOS/Linux v0 (sidecar) · Win pendiente |
| `cluer-screen` | `ScreenCapturer` | `macos.rs`, `windows.rs`, `linux.rs` | macOS v0 · resto pendiente |
| `cluer-stt` | `SttProvider` (factory) + `SpeechToText` (strategy) | por proveedor: `soniox/`, `local.rs` | Soniox ✅ (probado contra servidor falso) · local pendiente. Ver `docs/TRANSCRIPCION.md` |
| `cluer-secrets` | `SecretStore` | `macos.rs` (Keychain), `windows.rs` (Credential Manager), `linux.rs` (Secret Service) | macOS ✅ · Win/Linux escritos, sin compilar |
| `cluer-llm` | `LlmClient` | (por backend) | stub |
| `cluer-storage` | `SessionRepository`, `ModeRepository` | — | en memoria |
| `cluer-ui` | — | `native_handle/{macos,windows,linux}.rs` | escrito, falta GTK para compilar |
| `apps/cluer` | — | — | escrito |
| `apps/cluer-cli` | — | — | ✅ claves + prueba de transcripción por terminal |

## Matriz de ocultación ("undetectable") por plataforma

| Función | macOS | Windows 10 2004+ | Linux X11 | Linux Wayland |
|---|---|---|---|---|
| Excluir de captura | `NSWindow.sharingType = .none` ◐ | `SetWindowDisplayAffinity(WDA_EXCLUDEFROMCAPTURE)` ✔ | ✘ no existe API | ✘ sin protocolo estándar |
| Siempre encima | `level = 1000` + `collectionBehavior` ✔ | `HWND_TOPMOST` ✔ | `_NET_WM_STATE_ABOVE` ◐ (según el WM) | `gtk4-layer-shell` ◐ (no en GNOME) |
| Sin icono en barra/Dock | `ActivationPolicy::Accessory` ✔ | `WS_EX_TOOLWINDOW` ✔ | `_NET_WM_STATE_SKIP_TASKBAR` ◐ | layer-shell ◐ |
| Click-through | `ignoresMouseEvents` ✔ | `WS_EX_TRANSPARENT \| WS_EX_LAYERED` ✔ | SHAPE input vacío ✔ | región de input vacía (UI) ◐ |
| Sin animaciones | `animationBehavior = .none` ✔ | `DWMWA_TRANSITIONS_FORCEDISABLED` (pendiente) | ✘ | ✘ |

◐ = parcial / depende de la versión o del entorno. **Linux nunca podrá garantizar la exclusión de captura.** Conviene decírselo al usuario en el onboarding.

## Flujo de una sesión

```
UI ─ToggleSession─► SessionController.start(mode)
                      ├─ mic.start(16k)    → AudioStream(Me)
                      └─ system.start(16k) → AudioStream(Them)
UI ◄─take_frame_receivers()─ [Receiver<AudioFrame>] × 2
      etapa 2: medidor de nivel (ya implementado)
      etapa 4: → SpeechToText.open(ch) → TranscriptEvent → Transcript
      etapa 5: question::looks_like_question(Them) && mode.auto_suggest → AskAssistant
UI ─Ask─► AskAssistant.execute(mode, transcript) → ScreenCapturer + LlmClient → TokenStream
```

## Ampliación prevista: Cluer Live

Añade los puertos `ScreenStream`, `VisualAgent`, `UiTree`, `SpeechOutput`, `InputController` y `UserActivity`, y los crates `cluer-operator`, `cluer-ui-tree`, `cluer-tts` y `cluer-input`. Las reglas de capas no cambian. Aún no hay código: ver [`LIVE.md`](LIVE.md).
