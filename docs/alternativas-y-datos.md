# Alternativas a TradingView y mapa de datos / Alternatives and data map

OpenDesk Terminal es personal y local, solo para su propietario, sin
distribución. Prioridad: **research, datos e información**; noticias,
mensajería entre profesionales y ejecución quedan fuera por decisión
del propietario. Este documento audita las alternativas open source
que se barajaron y deja el mapa de proveedores que alimenta cada
bloque. La vista viva del catálogo, con el estado de conexión en
este ordenador, está en la app: **Ajustes → Proveedores de datos →
Fuentes de datos**.

## Auditoría de alternativas (diciembre de 2026)

Regla de licencias: este fork es MIT y público en GitHub, así que
copiar código GPL/AGPL sería distribución y obligaría a relicenciar
el conjunto. De esos proyectos solo se toman **ideas, UX y hechos**
(qué fuentes existen, qué funciones), con implementación propia.

| Proyecto | Qué es | Licencia | Datos que aporta | Veredicto |
|---|---|---|---|---|
| DegenView | App de escritorio nativa en Rust: 18 tipos de gráfico, 80+ dibujos, Pine Script v6 local, replay, paper trading | GPL-3.0 | Exchanges cripto/DEX sin clave, CoinGecko, acciones EE. UU. vía Yahoo, forex vía Oanda | La referencia de producto más cercana; merece probarse en paralelo para comparar UX. Sin reutilizar código. No trae research/macro/fundamentales |
| TradeX | App autoalojada en navegador, 3 motores de gráficos, order flow | AGPL-3.0 | Deriv (sin volumen, índices sintéticos propios), Bybit, Binance sin cuenta | Idea aprovechable: plugins de feed con contrato único y etiquetado de calidad («sin volumen») en la UI. Cautela con su instalador |
| TickView | App local en Python sobre Lightweight Charts; scanner, alertas, replay | Apache-2.0 | Binance sin clave, Yahoo con retraso, COT de la CFTC semanal sin clave | Ideas: scanner multi-símbolo, COT como fuente macro gratuita. Python no encaja en egui |
| OpenCharts | Terminal web sin backend; por defecto reproduce histórico empaquetado de Binance, no un feed en vivo | MIT (procedencia a verificar antes de copiar nada) | Ninguno en vivo por defecto | Su tabla «qué es real y qué es simulado» es el criterio de etiquetado honesto que ya aplicamos |
| Lightweight Charts | Librería JS de renderizado de TradingView, no una app | Apache-2.0 con atribución visible | Ninguno: hay que alimentarla | Solo si algún día hubiera modo gráfico en webview; en egui nativo no encaja |
| Advanced Charts (Charting Library) | La librería completa de TradingView, cerrada, tras solicitud y aprobación | Propietaria; gratuita solo con atribución y entorno público, **no para uso privado** ni en repos públicos | Ninguno: se implementa su Datafeed API con datos propios | **Descartada**: choca con el uso personal/local y con el fork público. Su contrato Datafeed sí sirve de modelo para el trait interno de proveedores |
| Webhook alerts | Función de alertas de TradingView (POST a tu URL), plan de pago | Términos de TradingView; no puede llamar a localhost | Solo notifica | No como dependencia. La idea inversa (webhook saliente desde alertas locales) queda como posible función futura, desactivada por defecto |

Conclusión: ninguna sustituye a OpenDesk, porque ninguna es
research + datos + gráficos; son gráficos con feeds cripto. Lo que
sí confirman es el diagnóstico de fondo: **de TradingView no se
pueden extraer datos**; cada alternativa necesita su propio
proveedor, que es justo la capa que este corte amplía.

## Mapa de proveedores por bloque

Estado en este ordenador: Ajustes → Proveedores de datos. «Conectada»
se deriva de la realidad local (última sincronización correcta con
su fecha; una clave guardada, aunque supere la comprobación, es solo
«primera sincronización pendiente»), nunca de una marca manual.

| Bloque | Fuente | Datos | Coste / clave | Límites | Estado |
|---|---|---|---|---|---|
| Cripto | Binance, Bybit, OKX, Coinbase, Kraken, Bitfinex, Gemini, Hyperliquid | Precios spot/perpetuos, histórico, libro, open interest; precio propio de cada exchange, no consolidado | Gratis, sin cuenta | Límites públicos por IP | Implementado, tiempo real |
| Cripto agregado | CoinGecko Demo | Capitalización, dominancia, rankings (amplitud) | Clave gratuita | 100 llamadas/min, 10.000/mes, histórico 365 días, atribución obligatoria | Adaptador preparado y desactivado: la clave se valida y se guarda, aún no se descarga |
| Acciones/forex | Yahoo (no oficial) | Acciones/ETF/forex/índices con retraso, etiquetado no oficial | Gratis, sin cuenta | Límites no documentados; puede bloquear | Implementado |
| Acciones EE. UU. | Alpaca | Tiempo real IEX gratis; SIP con plan de pago | Cuenta gratuita + claves | 200 peticiones/min plan gratis | Implementado con clave |
| Forex/CFD | OANDA | Precios de la cuenta del propietario | Cuenta practice gratuita | 120 peticiones/s | Implementado con clave |
| India | Upstox | NSE/BSE tiempo real | Cuenta Upstox | Token diario | Implementado con clave |
| Mundial | Interactive Brokers | Precios de los mercados suscritos, **solo lectura/research; sin ejecución** | Cuenta IBKR + suscripciones de datos; gateway local | Gateway Client Portal en marcha y con sesión | Implementado vía gateway; «no conectada» hasta que el propietario lo active |
| Acciones/ETF EE. UU. | Twelve Data Basic | Velas diarias `TD:<ticker>` de acciones y ETF de EE. UU. (ajuste por splits; semanal/mensual derivados en local); SPY/QQQ/DIA/IWM etiquetados ETF, no índices oficiales | Clave gratuita | 8 créditos/min, 800/día UTC; 1 crédito por búsqueda o símbolo, contados en local; uso interno/personal, sin exportar ni redistribuir | Implementado con clave; primera búsqueda/gráfico = primera sincronización |
| Macro EE. UU. | FRED | 99 series de ciclo con vintages en `history.db` local | Clave gratuita | 120 peticiones/min | Implementado con clave |
| Tipos EE. UU. | New York Fed | Tipo efectivo de fondos federales | Gratis, sin clave | Publicación diaria | Implementado |
| Europa | BCE Data Portal | Tipos oficiales, €STR, curva AAA, tipos de cambio de referencia | Gratis, sin clave | Sin límite publicado; peticiones espaciadas y caché local | Implementado en este corte |
| Europa | Eurostat | Inflación HICP, PIB, desempleo (eurozona y España) | Gratis, sin clave | Datasets actualizados dos veces al día | Implementado en este corte |
| Fundamentales | SEC EDGAR | Cifras anuales presentadas: ingresos, beneficio, caja, deuda, BPA, márgenes | Gratis, sin clave | Máx. 10 peticiones/s, app identificada | Implementado |
| Calendario | FRED releases/dates | Próximas fechas de publicación EE. UU. (solo fecha, sin hora) | Misma clave FRED | Compartido con FRED | Implementado en este corte |
| Amplitud | Cálculo local | % sobre su media, nuevos máximos/mínimos desde el universo del heatmap | Gratis, en este ordenador | Tan fresco como los precios ya pedidos | Planificado |

## Privacidad

Cada proveedor recibe la IP y los símbolos o series pedidos; las
claves viajan solo a su propio proveedor y viven en el llavero del
sistema, nunca en el repo ni en el chat. Watchlists, layouts,
alertas, índices propios y la base histórica no salen de este
ordenador. Sin telemetría. Atribuciones: FRED (aviso requerido en la
app), «Source: ECB statistics», «Source: Eurostat (online data
code: …)», SEC EDGAR.
