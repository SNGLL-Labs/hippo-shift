# Screenshots

Hippo Shift captures with `xcap`:

- **Full screen** captures the selected monitor.
- **Window** lists capturable, non-minimized windows and captures the chosen one.
- **Region** captures the monitor and crops the rectangle you drag.

Images are downscaled to 1920 px wide for the editor. The editor supports arrow,
box, text and blur annotations, plus undo and clear. The original screen is not
uploaded anywhere.

The draft exists only in memory until you send. On send the PNG (maximum 8 MiB)
is written under `%APPDATA%\HippoShift\chat-attachments\<conversation>\` and
linked to the user message. Deleting the conversation removes those files.

The current provider adapters accept text only, so the chat warns that the model
cannot see the image. Agents receive the saved path and can read it. There is no
OCR.

macOS requires Screen Recording permission. Linux Wayland capture depends on
the portal/compositor; X11 uses the normal screen capture path.

---

# Capturas

Hippo Shift captura con `xcap`:

- **Pantalla completa** captura el monitor seleccionado.
- **Ventana** lista ventanas capturables no minimizadas y captura la elegida.
- **Región** captura el monitor y recorta el rectángulo que arrastras.

Las imágenes se reducen a 1920 px de ancho para el editor. El editor admite
flecha, caja, texto y desenfoque, además de deshacer y limpiar. La pantalla
original no se sube a ningún sitio.

El borrador solo existe en memoria hasta enviar. Al enviar, el PNG (máximo
8 MiB) se guarda en `%APPDATA%\HippoShift\chat-attachments\<conversación>\` y se
vincula al mensaje del usuario. Borrar la conversación elimina esos archivos.

Los adaptadores de proveedor actuales aceptan solo texto, así que el chat avisa
de que el modelo no puede ver la imagen. Los agentes reciben la ruta guardada y
pueden leerla. No hay OCR.

macOS requiere permiso de Grabación de pantalla. En Linux Wayland la captura
depende del portal/compositor; X11 usa la captura normal.
