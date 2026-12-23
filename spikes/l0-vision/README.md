# L0: visión local

Prototipo desechable. Pregunta que responde: ¿un modelo abierto, en este Mac, encuentra dónde hacer clic y cuánto tarda?

No captura la pantalla real ni hace clics: usa una pantalla sintética con 16 objetivos en español.

```bash
brew install llama.cpp          # y Pillow para Python
./run.sh <modelo.gguf> <mmproj.gguf> <etiqueta> 1280 896
```

Modelos: [Holo4-35B-A3B](https://huggingface.co/Hcompany/Holo4-35B-A3B-GGUF) (22 GB) y [Holo-3.1-4B](https://huggingface.co/mradermacher/Holo-3.1-4B-GGUF) (3,7 GB), ambos Apache 2.0.

## Resultados (2026-12-16, M4 Pro, 48 GB, con batería, llama.cpp 1.2.0, Q4_K_M)

| Modelo | Ancho | Fotograma nuevo | Fotograma ya cargado | Aciertos |
|---|---|---|---|---|
| Holo4-35B-A3B | 896 px | 2,6 s | **0,7 s** | 16/16 |
| Holo4-35B-A3B | 1280 px | 5,0 s | 0,7 s | 16/16 |
| Holo-3.1-4B | 896 px | 2,4 s | 0,7 s | 15/16 |
| Holo-3.1-4B | 1280 px | 4,3 s | 0,7 s | 15/16 |

Tiempos p50 de una petición completa.

- **El modelo pequeño apenas es más rápido.** No compensa perder acierto.
- **La imagen debe ir en su propio turno.** Si la instrucción va en el mismo mensaje, llama.cpp reprocesa todo aunque la imagen no haya cambiado.
- **Enviar solo el recorte que cambió: sin conclusión.** Tardó 1,2–1,5 s y acertó entre 8 y 12 de 16, pero varios recortes dejaban fuera la etiqueta del objetivo. Hay que repetirlo con recortes que sigan los límites de la ventana.

## Qué no mide
Planificar tareas de varios pasos, pantallas reales, voz funcionando a la vez ni uso prolongado (temperatura).
