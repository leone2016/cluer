# Transcripción en tiempo real

## Diseño: Strategy + Factory

```
                 SttSettings (proveedor, idiomas)     SecretStore (llavero del SO)
                              │                                │
                              ▼                                ▼
 UI / cluer-cli  ──►  SttCatalog (cluer-application) ── lee la API key ──┐
                              │ build()                                   │
                              ▼                                           │
              SttProvider  (factory, uno por proveedor) ◄─────────────────┘
                              │ create(settings, key)
                              ▼
              SpeechToText (strategy)  ── open(canal, 16 kHz) ──►  SttSession
                                                                  ├─ audio:  AudioSink   (send / finish)
                                                                  └─ events: Stream<TranscriptEvent>
```

- **Strategy (`SpeechToText`)**: el resto de la app no sabe qué proveedor transcribe. Cambiar de Soniox a
  Deepgram o a un modelo local es cambiar un valor de `SttSettings.provider`.
- **Factory (`SttProvider`)**: cada proveedor se describe (`info()`: nombre, nube/local, si necesita clave,
  web para conseguirla) y se construye a sí mismo. La UI lista `SttCatalog::list()` y no tiene casos especiales.
- **`start_transcription`** une cualquier fuente de audio (`Receiver<AudioFrame>`) con cualquier proveedor.

## API keys: cifradas por el sistema operativo

La clave la paga y pone la persona usuaria. Cluer **no** inventa su propio cifrado (habría que guardar la
contraseña de descifrado en algún sitio): usa el llavero del sistema, que cifra con la sesión del usuario.

| SO | Dónde queda | Cómo verla/borrarla a mano |
|---|---|---|
| macOS | Keychain, servicio `app.cluer.Cluer` | Acceso a Llaveros → buscar "cluer" |
| Windows | Credential Manager (DPAPI) | Administrador de credenciales → Credenciales de Windows |
| Linux | Secret Service (GNOME Keyring / KWallet) | Seahorse ("Contraseñas y claves") |

Garantías en el código:
- Tipo `Secret`: su `Debug` imprime `Secret(***)` y el valor se borra de memoria (`zeroize`) al soltarlo.
- Soniox recibe la clave en la cabecera `Authorization` (marcada como sensible), nunca en el JSON de inicio.
- Ningún log ni mensaje de error incluye la clave.

## Uso desde la terminal (mientras no hay UI)

```bash
cargo run -p cluer-cli -- stt proveedores
cargo run -p cluer-cli -- stt guardar-clave soniox        # pide la clave sin mostrarla
cargo run -p cluer-cli -- stt probar                      # micrófono, Ctrl+C para terminar
cargo run -p cluer-cli -- stt probar --wav charla.wav --idiomas es,en
cargo run -p cluer-cli -- stt borrar-clave soniox
```
El micrófono en macOS usa `sox` (`brew install sox`). La primera vez macOS pedirá permiso de micrófono a la terminal.

## Proveedores

| id | Tipo | Estado | Notas |
|---|---|---|---|
| `soniox` | nube | ✅ | `stt-rt-v6`, PCM s16le 16 kHz mono, detección de fin de frase, keepalive cada 15 s |
| `local` | local | pendiente | Se lista como "próximamente" |
| `deepgram` | nube | pendiente | |

### Soniox: cosas a saber
- Se cobra por **duración del stream abierto**, no por voz: cerrar la sesión cuando no se usa.
- Una sesión dura como máximo 300 min (error 413); errores 401/403 → clave inválida o sin permiso, 402 → sin saldo.
- Fin de stream: se envía un mensaje de texto vacío y se leen tokens hasta `{"finished": true}`.

## Añadir un proveedor (p. ej. Deepgram)

1. `crates/cluer-stt/src/deepgram/`:
   - `protocol.rs`: mensajes y conversión a `TranscriptEvent`. **Sin E/S**, con tests (ver `soniox/protocol.rs`).
   - `client.rs`: transporte (WebSocket). Implementa `AudioSink` y devuelve `SttSession`.
   - `mod.rs`: `DeepgramProvider` (`SttProvider`) + el `SpeechToText`.
   - `tests.rs`: contra un servidor falso local (ver `soniox/tests.rs`). Sin red ni clave real.
2. Añadir `Arc::new(DeepgramProvider::default())` en `cluer_stt::providers()`.
3. `cargo xtask ci`. Nada más: dominio, casos de uso, almacén de claves y UI no cambian.

Para el modelo local, igual pero `kind: ProviderKind::Local` y `needs_api_key: false`.
