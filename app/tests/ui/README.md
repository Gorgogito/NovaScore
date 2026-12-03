# Pruebas de la interfaz

Manejan la aplicación real (WebView2) por el protocolo de depuración. Solo Windows; no añaden dependencias.

```
cd app
npx tauri build --debug --no-bundle   # la interfaz va dentro del exe: recompilar tras cualquier cambio
npm run test:ui
```

- Cada prueba usa una carpeta temporal para la copia de recuperación y las preferencias (`NOVASCORE_DATA_DIR`,
  `WEBVIEW2_USER_DATA_FOLDER`): no tocan tus datos. Abren ventanas; no uses la aplicación bajo prueba mientras corren.
- `NOVA_UI_NATIVE=1` añade las comprobaciones que abren diálogos de Windows (teclean en ellos: no toques el equipo).
- `NOVASCORE_EXE` prueba otro ejecutable.
- No sustituyen a probar a mano: las teclas se envían como eventos a la página, no desde el teclado.
- `scripts/ui-test/` sigue sirviendo para explorar la aplicación a mano.
