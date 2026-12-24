# openOBD

App de código abierto para diagnosticar el auto con un adaptador OBD. Para Mac, Windows y Linux, en
español. Lee los códigos de falla de cada computador, los sensores y los datos propios de cada modelo.

**[Descargar la última versión](https://github.com/IfritisZ/openOBD/releases/latest)** · [Manual completo](LEEME.md) · [Créditos y licencias](CREDITOS.md)

- **Mac:** abre `jeep-diag-mac.tar.gz` y mueve la app a Aplicaciones. La primera vez, macOS avisa que no
  conoce al desarrollador: se permite en Ajustes del Sistema → Privacidad y seguridad.
- **Windows:** `jeep-diag-windows.exe`, sin instalar nada.
- **Linux:** `jeep-diag-linux`; hay que darle permiso de ejecución.

Los archivos conservan el nombre antiguo del proyecto (Jeep Diag) para que las apps ya instaladas se
sigan actualizando.

## Con qué adaptador

**Probada solo con un vLinker FS por USB.** Está hecha para cualquier adaptador compatible con ELM327:

| Adaptador | Estado |
|---|---|
| vLinker FS (USB) | Probado en autos reales |
| OBDLink y otros vLinker por USB | Usan las mismas órdenes. Sin probar |
| ELM327 por USB | Lee; no puede cambiar opciones del Wrangler ni ver la segunda red de Ford y Mazda. Probado solo con un adaptador simulado |
| Bluetooth clásico | Emparéjalo en el sistema y aparece en la lista. Sin probar |
| Wi-Fi | Botón «Mi adaptador es Wi-Fi». Sin probar con uno real |
| Bluetooth LE (los que piden una app de celular) | No sirve todavía |

## Con qué autos

| Auto | Qué hace | Estado |
|---|---|---|
| Jeep Wrangler JK (2007 a 2018) | Todo: 12 computadores, borrar códigos, guías, opciones, copia del programa de la caja | Probado en dos JK 2012 diésel |
| Mazda CX-5 (2017 en adelante) | Códigos de hasta 14 computadores, datos propios, presión de ruedas, odómetro | Lectura probada en un CX-5 2022. Borrar códigos, sin probar |
| Hyundai Accent sedán (2018 a 2022) | Códigos de hasta 10 computadores, datos propios y odómetro, según OBDb | **Sin probar** |
| Otros 570 modelos de 52 marcas | Códigos y datos propios de cada modelo, según una biblioteca pública | **Sin probar** |
| Cualquier otro con red CAN (casi todos desde 2008) | Motor y caja: códigos, sensores, revisiones y pruebas | Norma OBD |
| Autos más antiguos, sin red CAN | Nada | No se puede todavía |

¿La probaste en otro auto u otro adaptador? Cuéntalo en un *issue*. No subas la carpeta de registros tal
cual: incluye el número de chasis.

Es un proyecto personal, sin relación con ninguna marca de autos ni de adaptadores. Puede borrar códigos y,
en el Wrangler JK, cambiar opciones del auto: úsala bajo tu responsabilidad.
