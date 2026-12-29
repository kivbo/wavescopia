# Arquitectura

- `core/`: biblioteca, reproducción, cola y carátulas. No depende de GTK.
- `app/`: interfaz GTK4 y Libadwaita.
- `assets/`: archivos para la integración con el escritorio.

Dentro de `core/` y `app/`, las carpetas se nombran por lo que hacen (`library`, `playback`).
La app nunca modifica los archivos de música.
