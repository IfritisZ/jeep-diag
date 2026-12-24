# openOBD

App de código abierto para diagnosticar autos con un adaptador OBD compatible con ELM327. Funciona en
Mac, Windows y Linux. **Probada solo con un vLinker FS y en dos Jeep Wrangler JK 2012 diésel.** Antes se
llamaba Jeep Diag.

**Lee, puede borrar códigos, guardar una copia del programa de la caja y cambiar algunas
opciones del auto.** Eso es todo lo que hace; las dos últimas, solo en el Wrangler JK. No carga programas ni activa piezas: `src/request.rs`
solo deja pasar su lista de lecturas y tres órdenes fijas para borrar, el respaldo
(`src/backup.rs`) solo abre sesión, desbloquea y lee memoria, y `src/settings.rs` es lo único
que configura. Hay tests que revisan cada mensaje enviado.

## Qué auto es

Al conectar, la app lee el número de chasis. Si es un Wrangler o un Mazda CX-5, lo reconoce sola. En los
demás el chasis dice la marca, pero casi nunca el modelo: se elige una vez de la lista y queda guardado
para ese auto.

| | Wrangler JK | CX-5 y los de la biblioteca | Sin reconocer |
|---|---|---|---|
| Motor y caja según la norma OBD | sí | sí | sí |
| Códigos de los demás computadores | 12 | los que se conocen de la marca | «Buscar otros» |
| Datos propios del modelo | sí, por confirmar | sí, por confirmar | no |
| Borrar códigos | todos menos los airbags | solo motor y caja | solo motor y caja |
| Guías, opciones, ruedas y diferencial, copia del programa de la caja, marcha en vivo | sí | no | no |

- La lista junta los computadores de todos los modelos de la marca. Los que no contestan se esconden: lo
  normal es que ese auto no los traiga.
- Los datos propios salen de una biblioteca pública. Muchos nombres están en inglés. «Leer todo» pide los
  principales; «Leer este» en cada computador, todos.
- Al Wrangler JK la biblioteca le suma datos del motor y la temperatura del aceite de la caja. No reemplazan nada
  de lo ya probado. La biblioteca tiene respuestas de un Wrangler 2012, pero no dice qué motor: el diésel puede negarse a algunas.
- Si nadie contesta a 500 kbit/s con direcciones de 11 bits, prueba con las de 29 bits (Honda y otros) y a 250 kbit/s.
- Ford y Mazda tienen una segunda red en otros pines. «Buscar otros» la revisa si el adaptador sabe cambiarse (vLinker, OBDLink).
- Los autos sin red CAN (casi todos los de antes de 2008) no se pueden leer.

## Adaptadores

- **USB:** aparece solo al enchufarlo. **Bluetooth clásico:** se empareja en el sistema y aparece en la lista.
- **Wi-Fi:** conecta el computador a la red del adaptador y usa «Mi adaptador es Wi-Fi». Casi todos vienen en `192.168.0.10:35000`.
- **Bluetooth LE:** no se puede todavía.
- Solo el vLinker FS está probado de verdad. Lo demás se revisó con un adaptador simulado que no conoce las órdenes nuevas.

## Borrar códigos

En la pestaña Códigos de cada computador. En el motor, además apaga el check engine.

- Con la llave en ON y el motor apagado. Si el motor no lo confirma, no se borra.
- Antes guarda `antes_de_borrar_*.txt` con los códigos, y en el motor también la foto de la falla. Si no puede guardarlo, no borra.
- Borra un computador a la vez y después lo vuelve a leer. Si la falla sigue, el código vuelve y la app lo dice.
- Los airbags no se pueden borrar en ningún auto. Fuera del Wrangler, solo el motor y la caja.
- Al borrar el motor, sus revisiones internas parten de cero y se completan andando.

## Opciones del auto (solo Wrangler JK)

En la pestaña Datos de cada computador (luces en «Fusibles y central», brújula en Tablero, volante en Radio): «Leer opciones» solo lee y guarda; después cada una
tiene su botón para cambiarla, y con el mismo se vuelve atrás. En el JK, las opciones de casi todo el
auto viven en la central, no en cada computador.

| Opción | Estado |
|---|---|
| Luces bajas LED | **Funcionó en un JK 2012 real** (22-12-2026): dejaron de marcar B162C y B1630 |
| Luces altas LED | Se guardó en ese JK, pero B1634 y B1638 volvieron |
| Neblineros con las altas, intermitente de un toque, presión de ruedas, brújula y temperatura, botones del volante | Leídas en un JK real. **Cambiarlas no se ha probado** |

- El protocolo está [publicado para las van Chrysler](https://www.chryslerminivan.net/threads/what-you-never-thought-possible.168845/page-4).
  El bit de cada una sale del orden de su lista, que calza con un ejemplo resuelto ahí mismo.
- Cambia un bit del bloque recién leído de ese mismo auto, relee, y si quedó distinto de lo pedido repone el anterior.
- Con la llave en ON y el motor apagado. Sin número de chasis o sin respaldo en el disco, no escribe.
- La primera configuración leída queda en `autos/CHASIS.txt` y no se pisa. Cada lectura deja `configuracion_TIPM_N.txt` con lo que cambió.
- La llave y el inmovilizador no se ofrecen, a propósito. Tampoco lo que no está ubicado con certeza.
- «Ruedas y diferencial», en Fusibles y central y en la Caja: qué altura de rueda y qué diferencial cree tener el auto. También van acotados en el plano; sin conexión, los del último auto leído. Escribiendo la medida del costado dice si calzan; si no, la caja puede marcar P0731 o P0732 sin patinar. Solo se muestran: la caja guarda otra copia y falta saber cambiar las dos.
- Necesita un adaptador con órdenes ST (vLinker FS, OBDLink). No está en el Wrangler JL.

### Enseñarle una opción nueva

Para lo que la app no trae, en Tablero, Radio y la central: «Tomar la foto», cambiar **una sola cosa**
(en el menú del tablero o con otro programa) y «Comparar». Si cambió un solo dato, se le pone nombre y
desde ahí se cambia y se deshace en la app. Queda guardada en el archivo de ese auto.

- La app solo pone uno de los dos valores que ese auto ya tuvo. Si encuentra un tercero, no escribe.
- Hay que ubicar antes el odómetro: los datos que lo contienen no se tocan nunca.
- No se aprende nada de airbags, llave, motor, caja, palanca ni frenos.
- **Sin probar en un auto real.** Escribir así funcionó en la central; el tablero y la radio podrían rechazarlo.

## Copia del programa de la caja (solo Wrangler JK)

En la pestaña Ficha de la caja automática, "Guardar una copia del programa". Es el seguro de
vida antes de que algún día se cargue otro programa: con esta copia se puede volver atrás.

- **Solo lee.** Abre una sesión de diagnóstico, desbloquea la caja con la llave de la EGS53 y
  copia su memoria de a bloques. No envía nada que escriba. El test lo comprueba mensaje por
  mensaje.
- La llave de la EGS53 (`key = M · (X ^ semilla)`) es pública: jglim/UnlockECU y
  VladLupashevskyi/egs52-seed-key.
- Guarda `copia_TCM_N.bin` y una nota `copia_TCM_N.txt`.
- **Por confirmar en el auto real:** el nivel de desbloqueo, la sesión, y desde qué dirección y
  cuánto se lee. Están puestos según lo público de la EGS53, no medidos en este Jeep. Si la
  caja no acepta la llave o no abre la sesión, la app lo dice y no copia nada.
- Cargar un programa nuevo **no** está hecho: eso necesita el archivo de Chrysler y se probaría
  primero en una caja de repuesto, nunca en la única.

## Qué está confirmado y qué no

**Mazda CX-5:** leído de verdad el 24-12-2026, un CX-5 2022 bencinero 4x4 con un vLinker FS. Contestaron 11 de los 14 computadores de la lista y otros 8 al buscar. No contestaron el radar delantero, la cámara ni el portalón: no se sabe si no los trae o si están en otra dirección. El odómetro coincidió entre el motor y el tablero. Borrar códigos no se ha probado. El contacto tiene que estar completo (botón dos veces sin pisar el freno, o motor andando); a medio encender el motor no contesta. La tabla que sigue es del Wrangler.

**Hyundai Accent (2018 a 2022):** sin probar en un auto real. Hay que elegirlo en la lista, porque el chasis dice la marca pero no el modelo. Las direcciones y los datos salen de OBDb y de la tabla de CarCoding. Seis consultas están confirmadas ahí por otros dueños; las demás aparecen como «sin confirmar» y pueden no contestar o dar un valor equivocado. En algunos Accent reales solo contestaron el motor y la caja.

| Dato | Estado |
|---|---|
| Sensores del motor, RPM, velocidad, VIN | Norma OBD. **Probado en el JK 2012 real** (21-12-2026): contesta |
| Dirección de motor y caja (`7E0`, `7E1`) | Norma OBD. **Confirmadas en el JK 2012 real**: contestan |
| Dirección de `TIPM` (`620`/`504`) | **Confirmada en el JK 2012 real**: entrega su identificación. Rechazó la lectura de códigos `18 02` |
| Direcciones de los demás 9 módulos | **Ocho confirmadas en un JK 2012 real** (22-12-2026): ABS, ESM, CCN, ORC, HVAC, RADIO, WCM y SAS. El SAS se identifica pero no entrega códigos: los guarda el ABS. El TPM no contestó, y la configuración de ese auto dice que no lo trae. Salen de una [tabla pública de Chrysler](https://carcoding.app/en/ecu/brand/fca/), de una sola fuente. A favor: el motor, la caja y el TIPM calzan con lo medido, y un [JK 2010](https://github.com/biggranger/canbus-vehicle-reverse-engineering) mostró una respuesta en `7B8`, que la tabla da a la barra estabilizadora. Las anteriores eran del Wrangler JL (2018) y no contestó ninguna |
| Direcciones según el auto | El chasis dice si es un JK (2007–2018) o un JL (2018 en adelante), y cada uno tiene su juego. En un JK, si un computador no contesta, se prueba también la del JL. No encontramos nada publicado que muestre diferencias entre años del JK. La parte JK funcionó en un auto real; la del JL, solo en el simulador |
| «Buscar otros» | Prueba 8 computadores más de esa tabla, `7E2`–`7E7` y `740`–`7BF`. Entre `600` y `6FF` solo usa direcciones de la tabla: ahí también van mensajes normales del auto |
| Revisiones y mediciones internas del motor (servicios 01 y 06) | Norma OBD. Los nombres que no están en la norma salen como «del fabricante» |
| Nombres de los códigos propios del Jeep | Índice del manual de taller 2012, traducido. En otros años alguno puede cambiar |
| Orden de borrado del motor | Norma OBD. Las de los demás computadores son las habituales (KWP y UDS), y alguno podría rechazarlas |
| Lectura de códigos KWP2000 | Norma de DaimlerChrysler: `18 00` para los de Chrysler y `18 02` para los de Mercedes. La caja real contestó `18 02`. El TIPM real aceptó `18 00`. Nunca se usan `18 01` ni `18 03`: entregan todos los códigos posibles, no los que fallaron |
| Fechas y números del programa de la caja | Formato de Mercedes, tomado de un proyecto público, y norma UDS. **Sin confirmar en este auto**; si el largo no calza, se muestra en bruto |
| Boletines del programa de la caja (2012 a 2015) | Publicados por la NHTSA, revisados en diciembre de 2026: 21-033-14, 21-035-15 y 21-026-15 |
| Modelo, año y puertas según el chasis | Tablas de Chrysler |
| Motor según el chasis | Decodificador público de la NHTSA, año por año. Si no concuerda, dice «sin reconocer» |
| Security Gateway | Llegó en 2018 con el Wrangler JL. No se mide: sale del año |
| Odómetro | Norma OBD solo en autos recientes. En los demás se ubica con lo que marca el tablero. **Sin confirmar en este auto** |
| Datos en vivo de la caja (marcha, N2, N3, emergencia) | Orden de los bytes tomado de la caja Mercedes original. **Sin confirmar** |

Las pruebas usan un auto simulado que parte de estas mismas suposiciones. Que pasen
demuestra que el programa funciona, no que un auto real conteste así.

## Qué muestra y qué no

- **El auto:** en el recuadro del plano, apenas se conecta: modelo, año, motor, chasis, odómetro, adaptador, si tiene Security Gateway y cuántos datos suyos conoce ya la app.
- **Odómetro:** si el motor no lo entrega, «Buscarlo» pide lo que marca el tablero y revisa los datos de cada computador hasta dar con ese número. Se hace una vez por auto.
- **Códigos** de cada computador, activos, pendientes y permanentes, con la foto del momento de la falla. Los que apuntan a lo mismo van juntos, y los más comunes dicen qué significan y qué revisar primero.
- **Luces:** sus fallas vienen de la caja de fusibles (TIPM). La que falla se ve en rojo en el dibujo, en su lugar.
- **Motor:** cada sensor que informe, sus revisiones internas y sus mediciones contra el límite del fabricante.
- **Ficha:** números de parte, programa y calibración de cada computador que los entregue.
- **Programa de la caja:** su número, su versión, de cuándo es y cuándo lo cargaron. Compara esas fechas con el último boletín de Chrysler para ese año y dice si hay uno más nuevo. Si la caja no entrega fechas, dice que no se sabe.
- **En vivo:** RPM, velocidad y su relación, con los posibles patinajes marcados solos.
- **Pruebas guiadas:** patinaje, batería y alternador, ralentí y pedal. No mueven nada: la persona actúa y la app mide.
- **2 o 4 puertas:** lo dice el número de chasis, que se lee al conectar. Mientras no hay conexión se dibuja el último auto.
- **Explorar:** busca qué datos entrega un computador y muestra cuáles cambian. Solo con el auto detenido, y nunca en los airbags.
- **Ponerle nombre a un dato:** toca el byte que cambió y dale nombre, unidad y escala. Desde ahí se ve con su nombre y se guarda en cada grabación.
- **Otros computadores:** pregunta en las direcciones que la app no conoce, por si el auto tiene más.

No hace: activar solenoides u otras piezas, configurar algo fuera de esas opciones, ni actualizar programas.
Tampoco traduce los datos propios de cada computador, porque el fabricante no los publica.

## De dónde saca lo que sabe

Del auto no baja ni sube nada a internet: solo se conecta para ver si hay una versión nueva de la app. Lo general está dentro del programa: la norma OBD, los códigos
de `recursos/codigos.txt` los propios del Wrangler JK de `recursos/codigos_jk.txt`, y la biblioteca de autos y marcas de `recursos/autos.txt` y `recursos/codigos_marcas.txt` (de dónde vienen: `CREDITOS.md`). Lo propio de cada auto lo aprende leyéndolo y lo guarda en
`JeepDiag/autos/CHASIS.txt`: qué datos entrega cada computador, los nombres que les
pusiste y qué otros computadores tiene. Hay un archivo por chasis, así que dos autos no se
mezclan, y se puede copiar a otro computador. Aunque alguien lo edite, el programa solo
acepta de ahí preguntas de lectura.

## Actualizaciones

Al abrir, la app mira en GitHub si hay una versión más nueva y ofrece «Actualizar». Nunca instala
sola, ni con el auto conectado. No envía ningún dato del auto ni de la persona.

- Comprueba la firma y la huella de lo descargado; si no calzan, no instala.
- La versión reemplazada queda al lado, como «(anterior)».
- Usa el `curl` del sistema.

Para publicar: subir el número en `Cargo.toml`, guardar en git, subir a `main` y correr
`./publicar.sh "Qué cambió"`. GitHub prueba y compila; el Mac firma con la llave
«Jeep Diag firma» de su llavero. **Esa llave no está en GitHub: si se pierde, las apps ya
instaladas no aceptarán versiones nuevas** y habrá que reinstalarlas a mano.

Para rehacer la biblioteca: descargar los archivos de OBDb, opendbc y dtc-database y correr
`python3 -I herramientas/biblioteca.py OBDB OPENDBC DTC`. Solo pasan preguntas de lectura.

## Uso

    cargo run --release                          abre la ventana
    cargo run --release -- --simulador           con un Wrangler inventado
    cargo run --release -- --simulador-cx5       con un Mazda CX-5 inventado
    cargo run --release -- --simulador-accent    con un Hyundai Accent inventado
    cargo run --release -- --puerto 192.168.0.10:35000    por Wi-Fi
    cargo run --release -- --consola             lee todo sin ventana
    cargo run --release -- --consola --segundos 30    y graba 30 segundos

Todo queda en la carpeta `JeepDiag` del usuario, una subcarpeta por conexión:
`informe_N.txt` (códigos y sensores), `antes_de_borrar_*.txt`, `datos_N.csv` (grabaciones), `explorar_*.txt`
(datos en bruto y sus cambios) y `trafico.txt` (cada mensaje). Incluyen el número de chasis: ojo al compartirlos.

## Compilar

- **Mac:** `./empaquetar-mac.sh` deja `Jeep Diag.app` en `dist/`.
- **Windows:** `cargo build --release` en Windows, o `cargo xwin build --release --target x86_64-pc-windows-msvc` desde el Mac.
- **Linux:** `cargo build --release`. El usuario debe poder abrir el puerto serie (en Debian y Ubuntu, grupo `dialout`).

## Partes

`link` cable · `elm` adaptador · `request` lo que se puede enviar · `clear` borrar códigos · `backup` copia del programa de la caja · `settings` opciones del auto · `learn` opciones aprendidas · `software` programa de la caja y boletines · `vehicle` módulos ·
`dtc` códigos · `guide` qué significan y qué revisar ·
`pids` sensores del motor · `live` grabación · `checks` pruebas guiadas ·
`explore` explorador · `car` qué auto es · `odometer` odómetro · `knowledge` lo aprendido de cada auto · `sim` auto simulado · `worker` hilo que habla con
el auto · `library` biblioteca de autos · `mazda` direcciones del CX-5 · `shape` dibujo del auto, con `jeep` y `suv` · `raster` su volumen · `update` versiones nuevas · `ui` ventana

## Créditos y licencias

El código es MIT; la biblioteca de autos, CC BY-SA 4.0. Detalle en `CREDITOS.md`.
