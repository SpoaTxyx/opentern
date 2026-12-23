# Vigilante externo de OpenDesk Terminal

Este Worker de Cloudflare vigila tus alertas móviles cuando el ordenador
está apagado o dormido y envía el aviso por ntfy. Es personal, de un solo
usuario y está pensado para el plan gratuito de Cloudflare.

OpenDesk manda una señal de vida cada minuto mientras está abierto (o
mientras su proceso de fondo sigue vigilando alertas). Mientras esa señal
llega, manda el ordenador y el vigilante se calla. Si pasan unos tres
minutos sin señal, el vigilante revisa las reglas sincronizadas una vez
por minuto. Cuando el ordenador vuelve, recoge qué alertas saltaron fuera
para no repetirlas.

## Qué sale del ordenador

Solo la regla mínima de cada alerta móvil que una fuente pública puede
vigilar sin tus claves:

- activo o serie, condición y nivel;
- intervalo, frecuencia, caducidad, prioridad, tiempo de silencio y
  desplazamiento del aviso;
- el canal de ntfy, porque el vigilante tiene que enviar ahí;
- en series, el último valor público conocido como punto de partida;
- en eventos macro programados, el título público del evento, su
  fuente, los próximos instantes ya conocidos, el desplazamiento del
  aviso, tu zona horaria y los textos de «en X min» / «ahora» /
  «hace X min» en tu idioma.

Nunca salen cartera, saldos, direcciones, claves de proveedores —la
clave de FRED tampoco, ni siquiera para sus eventos—, tamaño
de posición, mensajes personales de alerta, listas completas ni estudios.
Cloudflare sí sabrá qué activos y niveles vigilas y conocerá el canal de
ntfy. El secreto que autentica la sincronización se genera en tu
ordenador, se guarda en su llavero y se copia una vez a Cloudflare como
secreto del Worker; no va en este repositorio ni debe pegarse en un chat.

## Qué puede vigilar con el ordenador apagado

- Precio y cambio en % de pares spot de Binance y Coinbase.
- Series públicas del BCE y Eurostat incluidas en la terminal.
- Series diarias públicas de Coin Metrics Community de BTC y ETH,
  incluidas precio realizado y NUPL derivados de sus datos públicos.
- Eventos macro programados —decisiones de la Reserva Federal y del
  BCE, IPC y empleo de EE. UU., publicaciones de FRED y demás fechas
  del calendario— con aviso antes, en el momento o después, según el
  desplazamiento que elijas en la alerta.

Quedan solo con el ordenador encendido, y la terminal lo etiqueta así:
las series de FRED y BGeometrics (necesitan tu clave), DeFiLlama,
acciones e índices sin una fuente pública gratuita adecuada para este
uso, perpetuos, líneas dibujadas, indicadores, scripts y cualquier
cálculo local.

Las series lentas se comprueban como máximo cada media hora; los precios
y los eventos programados, cada minuto. Un aviso con desplazamiento
positivo se guarda y se envía cuando llega su hora; en un evento
programado, un desplazamiento negativo avisa antes, cero en el momento
y uno positivo después. Si el vigilante estuvo caído, el aviso de un
evento puede salir hasta 12 horas tarde; si creaste la alerta después
de la hora de aviso de una ocurrencia, esa ocurrencia se salta.

Los eventos se vigilan con los instantes que el ordenador ya había
sincronizado. Las publicaciones de FRED solo traen fecha, sin hora, y
así se anuncian: fecha y «solo fecha, sin hora», sin inventar una. Si
un evento se reprograma o se cancela mientras el ordenador está
apagado, el vigilante no lo ve hasta que el ordenador vuelve y
sincroniza las fechas nuevas.

## Coste y límites gratuitos

Comprobado en la documentación oficial de Cloudflare el 22-12-2026:
Workers Free permite 100.000 peticiones al día, 10 ms de CPU por
invocación y 50 subpeticiones; D1 Free permite 5 millones de filas leídas
y 100.000 escritas al día. El cron de cada minuto son 1.440 invocaciones
diarias. Se usa D1 y no KV porque KV Free solo permite 1.000 escrituras
diarias, insuficientes para señal de vida y estado cada minuto.

No actives un plan de pago para esto. Si Cloudflare te pide tarjeta o un
plan superior en algún paso, para y revisa qué pantalla es: el despliegue
previsto usa Workers y D1 gratuitos.

## Despliegue guiado

Necesitas Node.js en el ordenador. No hace falta instalar Wrangler de
forma permanente: los comandos usan `npx`.

1. Crea tu cuenta gratuita en Cloudflare si aún no la tienes. Hazlo tú en
   su web; OpenDesk no crea cuentas ni te pide la contraseña.
2. En OpenDesk, ve a **Ajustes → Notificaciones → Móvil (ntfy)** y activa
   primero el canal móvil si aún no lo has hecho.
3. En la misma pantalla, activa **Vigilar también con el ordenador
   apagado**. OpenDesk generará el secreto del vigilante y lo guardará en
   el llavero. Pulsa **Copiar secreto** cuando el paso siguiente te lo
   pida; no lo pegues en chats ni en archivos.
4. Abre una terminal en esta carpeta `watcher` y entra en Cloudflare:

   ```powershell
   npx --yes wrangler@4 login
   ```

   Se abrirá el navegador para que autorices Wrangler en tu cuenta.
5. Guarda el secreto en el Worker. Wrangler pedirá pegarlo en la propia
   terminal:

   ```powershell
   npx --yes wrangler@4 secret put WATCHER_SECRET
   ```

6. Despliega:

   ```powershell
   npx --yes wrangler@4 deploy
   ```

   En el primer despliegue, Wrangler crea la base D1
   `opendesk-watcher`, activa el cron de cada minuto y muestra la URL
   `https://opendesk-watcher.<tu-subdominio>.workers.dev`. Puede escribir
   el identificador de la base en `wrangler.toml`; es un identificador de
   tu cuenta, no un secreto, pero no hace falta compartirlo.
7. Copia esa URL en **Ajustes → Notificaciones → URL del vigilante** y
   pulsa **Guardar y sincronizar**. Debe aparecer la hora de la última
   sincronización y cuántas reglas quedaron vigiladas fuera.
8. Prueba real: crea una alerta móvil de prueba sobre un par de Binance o
   Coinbase con un nivel que se cumpla enseguida, cierra OpenDesk y apaga
   o duerme el ordenador. El vigilante tarda unos tres minutos en tomar el
   relevo y después revisa cada minuto. Al volver a abrir OpenDesk, la
   alerta debe constar como disparada una sola vez.

## Actualizar

Cuando OpenDesk traiga una versión nueva de esta carpeta, repite solo:

```powershell
npx --yes wrangler@4 deploy
```

El secreto y la base D1 se conservan. Si regeneras el secreto en OpenDesk,
tienes que repetir también `secret put WATCHER_SECRET` con el nuevo antes
de que la sincronización vuelva a funcionar. Si regeneras el canal ntfy,
suscríbete al nuevo en el móvil; la siguiente sincronización llevará el
canal nuevo al vigilante.

## Apagar o borrar

- Para pausarlo sin borrar nada: desactiva **Vigilar también con el
  ordenador apagado** en OpenDesk. La siguiente sincronización deja el
  vigilante sin reglas; si el ordenador ya está apagado, seguirá con las
  últimas reglas hasta que vuelva a sincronizar.
- Para borrarlo del todo: elimina el Worker `opendesk-watcher` y la base
  D1 `opendesk-watcher` en el panel de Cloudflare. Después desactiva la
  opción en OpenDesk. Borrar la base elimina reglas, estado y eventos
  pendientes de recoger.

## Desarrollo y pruebas

```powershell
npm test
npx --yes wrangler@4 dev
```

Las pruebas usan una D1 falsa y respuestas simuladas: no tocan tu cuenta,
ntfy ni las fuentes de datos.
