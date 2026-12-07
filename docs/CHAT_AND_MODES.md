# Chat, modes and attachments

## Chat rail

The right rail is shared by every page. It keeps conversations per project or
General, can be resized from 320 to 640 px and collapsed. The header shows the
Hippo Shift logo and **Laravel Rust Studio**.

## Engines

- **Provider** uses the model assigned to the **Chat** purpose in AI Providers.
  Streaming is shown while the answer arrives.
- **Agent** runs OpenCode, Kilo, Claude Code or Codex through ACP. The agent must be installed, able to complete the ACP handshake and authenticated in its own CLI. Claude/Codex require their ACP bridge.
- Agent turns are read-only: permission requests are denied. Session ids are persisted, resumed with `session/load`/`session/resume`, and fall back to a new session.

## Modes

- **Ask** answers questions. Provider adapters are text-only; screenshots are
  stored locally and the model is told it cannot see them.
- **Plan** sends the instruction to the existing Planner. It requires a
  generated plan and a model assigned to the **Planning** purpose. The answer
  includes the new plan version and a phase/task summary. A missing plan or
  model is persisted as a failed assistant message.
- **Orchestrate** reads the current plan and tasks and returns a read-only
  execution brief: progress, pending tasks by phase and blockers. It does not
  start, change or execute a task.
- **Build** runs `cargo check` in the latest generated target for the project.
  It first shows the target and asks for confirmation, records the approval and
  appends the command result to the conversation. If there is no generated
  target, it fails with a real reason.

## Screenshots

The camera button opens the capture editor:

1. Choose Region, Window or Full screen and a monitor.
2. Drag a region or pick a window, then annotate with arrow, box, text or blur.
3. Attach. Nothing is written until Send.
4. On Send the PNG is stored under the app data directory and linked to the user message. Deleting the conversation removes it.

## Files

The paperclip button accepts local images and documents (PDF, text, Markdown, CSV, JSON, YAML, ZIP, Office files and logs) up to 8 MiB, five pending files at a time. Images preview; documents show their name and reveal in the file manager. Files are copied into app data and never executed.

## Keyboard and history

- Enter sends, Shift+Enter adds a line.
- History supports new, rename and delete.
- MCP uses separate approvals in Settings; see `SKILLS_AND_MCP.md`.

---

# Chat, modos y adjuntos

## Rail de chat

El rail derecho es global. Guarda conversaciones por proyecto o General, se
redimensiona entre 320 y 640 px y se colapsa. La cabecera muestra el logo de
Hippo Shift y **Laravel Rust Studio**.

## Motores

- **Proveedor** usa el modelo asignado al propósito **Chat**. La respuesta se
  muestra en streaming.
- **Agente** ejecuta OpenCode o Kilo por ACP. El agente debe estar instalado,
  completar el handshake ACP y estar autenticado en su propia CLI. Si no, el
  mensaje queda como fallido con el motivo real.
- Cada turno de agente es un proceso por mensaje y es de solo lectura: las
  solicitudes de permiso se deniegan. No hay resume de sesión.

## Modos

- **Ask** responde preguntas. Los proveedores reciben solo texto; las capturas
  se guardan localmente y se avisa al modelo de que no puede verlas.
- **Plan** envía la instrucción al Planner existente. Requiere un plan generado
  y un modelo para el propósito **Planning**. La respuesta incluye la nueva
  versión y un resumen de fases/tareas. Si falta el plan o el modelo, queda como
  mensaje fallido.
- **Orchestrate** lee el plan y las tareas actuales y devuelve un informe de
  ejecución de solo lectura: progreso, tareas pendientes por fase y bloqueos. No
  inicia, cambia ni ejecuta ninguna tarea.
- **Build** ejecuta `cargo check` en el último target Rust generado del
  proyecto. Primero muestra el target y pide confirmación, registra la
  aprobación y añade el resultado del comando a la conversación. Si no hay
  target generado, falla con el motivo real.

## Capturas

El botón de cámara abre el editor:

1. Elige Región, Ventana o Pantalla completa y un monitor.
2. Arrastra una región o elige una ventana y anota con flecha, caja, texto o
   desenfoque.
3. Adjunta. No se guarda nada hasta Enviar.
4. Al enviar, el PNG se guarda en los datos de la app y se vincula al mensaje.
   Borrar la conversación lo elimina.

## Teclado e historial

- Enter envía; Shift+Enter añade una línea.
- El historial permite crear, renombrar y borrar.
- MCP usa aprobaciones separadas en Ajustes; ver `SKILLS_AND_MCP.md`.
